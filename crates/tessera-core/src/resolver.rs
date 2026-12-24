//! Resolves LDraw sub-file names (`3001.dat`, `s\3001s01.dat`, `48\1-4cyli.dat`) to parsed files.
//!
//! - Sections of the model itself ([`FileResolver::register_local`]) win over the library.
//! - The library is probed folder by folder; only "not found" moves on to the next folder.
//! - Results are cached per normalised name, including misses; real I/O errors are not cached.
//!
//! The library is behind the [`Source`] trait, so the same resolver serves a folder, a zip or
//! (later) HTTP from WASM.

use crate::parse::{normalize_file_name, parse_ldraw};
use crate::types::LDrawFile;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// An image a `!TEXMAP` can name: the file as it is (PNG).
#[derive(Debug, PartialEq, Eq)]
pub struct Texture {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Official LDraw search order.
pub const DEFAULT_SEARCH_PATHS: [&str; 3] = ["parts", "p", "models"];

/// Where library files come from. `rel` is lower-case with forward slashes, e.g. `parts/s/x.dat`.
pub trait Source {
    /// `Ok(None)` means "not there" (the only case that falls through to the next folder).
    fn read(&self, rel: &str) -> Result<Option<String>, String>;

    /// A binary file (the image of a texture). A source that only holds text has none.
    fn read_bytes(&self, _rel: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

/// Where a part file comes from (see [`FileResolver::origin`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartOrigin {
    /// A section of the model itself.
    Model,
    Official,
    Unofficial,
    Missing,
}

/// A `0 !LDRAW_ORG Unofficial_…` line.
fn says_unofficial(line: &str) -> bool {
    let mut w = line.split_whitespace();
    w.next() == Some("0") && w.next() == Some("!LDRAW_ORG") && w.next().is_some_and(|k| k.to_lowercase().starts_with("unofficial"))
}

/// A library folder on disk (the one containing `parts/` and `p/`).
pub struct DirSource {
    pub root: PathBuf,
}

impl DirSource {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        DirSource { root: root.into() }
    }
}

impl Source for DirSource {
    fn read(&self, rel: &str) -> Result<Option<String>, String> {
        // LDraw files are mostly UTF-8 but old ones are Latin-1: never fail on encoding.
        Ok(self.read_bytes(rel)?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn read_bytes(&self, rel: &str) -> Result<Option<Vec<u8>>, String> {
        // names come from the files being read: none of them may lead out of the library
        if rel.split(['/', '\\']).any(|c| c == "..") {
            return Ok(None);
        }
        if let Some(bytes) = read_file(&self.root.join(rel))? {
            return Ok(Some(bytes));
        }
        // the parts not yet published: an official file of the same name always comes first
        if rel.starts_with("parts/") || rel.starts_with("p/") {
            for dir in UNOFFICIAL_DIRS {
                if let Some(bytes) = read_file(&self.root.join(dir).join(rel))? {
                    return Ok(Some(bytes));
                }
            }
        }
        Ok(None)
    }
}

/// Where the unofficial library sits inside the official one (both spellings are in use, and some
/// file systems tell them apart).
const UNOFFICIAL_DIRS: [&str; 2] = ["Unofficial", "UnOfficial"];

fn read_file(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(format!("LDraw library: {e} for {}", path.display())),
    }
}

pub struct FileResolver<S: Source> {
    source: S,
    search_paths: Vec<String>,
    local: HashMap<String, Arc<LDrawFile>>,
    cache: HashMap<String, Option<Arc<LDrawFile>>>,
    primitives: HashMap<String, bool>,
    /// Library files already asked whether they are unofficial.
    unofficial: HashMap<String, bool>,
    /// Sections of the model that say they are unofficial parts.
    unofficial_local: std::collections::HashSet<String>,
    /// Images embedded in the model (`0 !DATA`), by normalised name.
    textures: HashMap<String, Arc<Texture>>,
    /// Images of the library already looked for, found or not.
    library_textures: HashMap<String, Option<Arc<Texture>>>,
    /// Off while an export that writes no image is made.
    pub(crate) use_library_textures: bool,
}

impl<S: Source> FileResolver<S> {
    pub fn new(source: S) -> Self {
        Self::with_search_paths(source, DEFAULT_SEARCH_PATHS.iter().map(|s| s.to_string()).collect())
    }

    pub fn with_search_paths(source: S, search_paths: Vec<String>) -> Self {
        FileResolver { source, search_paths, local: HashMap::new(), cache: HashMap::new(), unofficial_local: Default::default(), unofficial: HashMap::new(), primitives: HashMap::new(), textures: HashMap::new(), library_textures: HashMap::new(), use_library_textures: true }
    }

    /// Registers the `0 FILE` sections of a loaded model.
    pub fn register_local(&mut self, files: Vec<LDrawFile>) {
        for f in files {
            self.local.insert(normalize_file_name(&f.name), Arc::new(f));
        }
    }

    pub fn clear_local(&mut self) {
        self.local.clear();
        self.textures.clear();
        self.unofficial_local.clear();
    }

    /// Notes which `.dat` sections of a model text are unofficial parts (their `!LDRAW_ORG` line
    /// says so), which the parsed sections no longer tell.
    pub fn register_unofficial(&mut self, text: &str) {
        let mut section: Option<String> = None;
        for line in text.lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            if let Some(name) = line.strip_prefix("0 FILE ") {
                section = Some(normalize_file_name(name));
            } else if says_unofficial(line) {
                if let Some(name) = section.as_ref().filter(|n| n.ends_with(".dat")) {
                    self.unofficial_local.insert(name.clone());
                }
            }
        }
    }

    /// Whether `name` is a part not yet published: a library file or a section of the model.
    pub fn is_unofficial(&mut self, name: &str) -> bool {
        let key = normalize_file_name(name);
        if self.unofficial_local.contains(&key) {
            return true;
        }
        if self.local.contains_key(&key) {
            return false;
        }
        if let Some(&known) = self.unofficial.get(&key) {
            return known;
        }
        let found = self.origin(&key) == PartOrigin::Unofficial;
        self.unofficial.insert(key, found);
        found
    }

    /// Registers the images embedded in a loaded model.
    pub fn register_textures(&mut self, files: Vec<(String, Vec<u8>)>) {
        for (name, bytes) in files {
            let name = normalize_file_name(&name);
            self.textures.insert(name.clone(), Arc::new(Texture { name, bytes }));
        }
    }

    /// The image a `!TEXMAP` names: one embedded in the model, else one of the library, looked
    /// for under `textures/` first (the specification's order). Looked for once.
    pub fn texture(&mut self, name: &str) -> Option<Arc<Texture>> {
        let name = normalize_file_name(name);
        if let Some(t) = self.textures.get(&name) {
            return Some(t.clone());
        }
        if !self.use_library_textures {
            return None;
        }
        if let Some(known) = self.library_textures.get(&name) {
            return known.clone();
        }
        let found = self
            .search_paths
            .iter()
            .flat_map(|dir| [format!("{dir}/textures/{name}"), format!("{dir}/{name}")])
            .find_map(|rel| self.source.read_bytes(&rel).ok().flatten())
            .map(|bytes| Arc::new(Texture { name: name.clone(), bytes }));
        self.library_textures.insert(name, found.clone());
        found
    }

    /// Drops cached library results (local sections are kept).
    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.primitives.clear();
        self.unofficial.clear();
        self.library_textures.clear();
    }

    /// Returns the parsed file, or `None` if it is nowhere to be found.
    pub fn resolve(&mut self, name: &str) -> Result<Option<Arc<LDrawFile>>, String> {
        let key = normalize_file_name(name);
        if let Some(f) = self.local.get(&key) {
            return Ok(Some(f.clone()));
        }
        if let Some(hit) = self.cache.get(&key) {
            return Ok(hit.clone());
        }
        let found = self.fetch(&key)?;
        self.cache.insert(key, found.clone());
        Ok(found)
    }

    /// Whether `name` is a library primitive (a drawing shape from `p/`, such as `4-4cyli.dat`) and not a part. A section
    /// of the model itself, or a file that is also in `parts/`, is a part; so is a file found nowhere.
    pub fn is_primitive(&mut self, name: &str) -> bool {
        let key = normalize_file_name(name);
        if self.local.contains_key(&key) {
            return false;
        }
        if let Some(&known) = self.primitives.get(&key) {
            return known;
        }
        let found = |dir: &str| matches!(self.source.read(&format!("{dir}/{key}")), Ok(Some(_)));
        // `p/` first: it is a quick miss for the parts, which are most of the references.
        let primitive = found("p") && !found("parts");
        self.primitives.insert(key, primitive);
        primitive
    }

    /// The text of a library file, as it is on disk (`None` for a section of the model or a file
    /// found nowhere).
    pub fn raw(&self, name: &str) -> Option<String> {
        let key = normalize_file_name(name);
        if self.local.contains_key(&key) {
            return None;
        }
        self.read_first(&key).map(|(_, text)| text)
    }

    /// The first search folder that has `key`, and its text. A folder that cannot be read counts as
    /// not having it.
    fn read_first(&self, key: &str) -> Option<(&str, String)> {
        self.search_paths.iter().find_map(|dir| Some((dir.as_str(), self.source.read(&format!("{dir}/{key}")).ok().flatten()?)))
    }

    /// Where a part comes from: a section of the model, the official library, an unofficial file
    /// (its `!LDRAW_ORG` says so, or it sits in an `unofficial` folder), or nowhere.
    pub fn origin(&self, name: &str) -> PartOrigin {
        let key = normalize_file_name(name);
        if self.local.contains_key(&key) {
            return PartOrigin::Model;
        }
        let Some((dir, text)) = self.read_first(&key) else { return PartOrigin::Missing };
        let unofficial = dir.to_lowercase().contains("unofficial")
            || text.lines().take(60).any(says_unofficial);
        if unofficial { PartOrigin::Unofficial } else { PartOrigin::Official }
    }

    /// The description of a library part: the first `0 ` line of its file (`Brick 2 x 4`). `None` for a part that
    /// is only in the model's own sections or nowhere.
    pub fn description(&self, name: &str) -> Option<String> {
        let key = normalize_file_name(name);
        let (_, text) = self.read_first(&key)?;
        crate::text::strip_bom(&text).lines().find_map(|l| {
            let rest = l.trim().strip_prefix('0')?;
            let rest = rest.strip_prefix(char::is_whitespace)?.trim();
            // the obsolete / alias / third-party markers in front of a title are not part of the name
            let rest = rest.trim_start_matches(['~', '=', '_']).trim();
            (!rest.is_empty()).then(|| rest.to_string())
        })
    }

    fn fetch(&self, key: &str) -> Result<Option<Arc<LDrawFile>>, String> {
        for dir in &self.search_paths {
            if let Some(text) = self.source.read(&format!("{dir}/{key}"))? {
                return Ok(Some(Arc::new(LDrawFile { name: key.to_string(), commands: parse_ldraw(&text) })));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod unofficial_tests {
    use super::*;

    #[test]
    fn unofficial_files_come_after_official_ones() {
        let root = std::env::temp_dir().join(format!("tessera-unofficial-{}", std::process::id()));
        for (file, text) in [("parts/a.dat", "official"), ("Unofficial/parts/a.dat", "unofficial"), ("Unofficial/parts/s/b.dat", "sub")] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let source = DirSource::new(&root);
        assert_eq!(source.read("parts/a.dat").unwrap().as_deref(), Some("official"));
        assert_eq!(source.read("parts/s/b.dat").unwrap().as_deref(), Some("sub"));
        assert_eq!(source.read("parts/c.dat").unwrap(), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
