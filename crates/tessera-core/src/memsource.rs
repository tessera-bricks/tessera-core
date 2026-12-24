//! A library held in memory that tells you what it is missing: the way to load a model where files
//! cannot be read synchronously (the browser).
//!
//! Load loop: call [`try_load`]; if it returns the names of files it needed, fetch them (try
//! `parts/`, `p/`, then `models/`), [`MemSource::add`] each one found (or
//! [`MemSource::mark_absent`] if none exists), and call it again. It ends when nothing is
//! missing. Each pass re-parses from scratch, which is simple and fast enough: a part library
//! subset parses in a few milliseconds.

use crate::colors::ColorTable;
use crate::geometry::GeometryBuilder;
use crate::model::{build_model_from_text, ModelData};
use crate::resolver::{FileResolver, Source, DEFAULT_SEARCH_PATHS};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

#[derive(Default)]
struct Inner {
    /// Keyed by lower-case path with forward slashes, e.g. `parts/s/3001s01.dat`.
    files: HashMap<String, Rc<str>>,
    needed: BTreeSet<String>,
    absent: HashSet<String>,
}

/// Shared handle: clones see the same files (the resolver owns one, the loader another).
#[derive(Clone, Default)]
pub struct MemSource(Rc<RefCell<Inner>>);

/// The file name without its library folder: `parts/s/x.dat` -> `s/x.dat`.
fn logical(rel: &str) -> &str {
    rel.split_once('/').map_or(rel, |(_, n)| n)
}

impl MemSource {
    pub fn new() -> MemSource {
        MemSource::default()
    }

    /// Adds a library file under its path in the library (`parts/3001.dat`, `p/stud.dat`).
    pub fn add(&self, rel: &str, text: &str) {
        self.0.borrow_mut().files.insert(rel.to_lowercase().replace('\\', "/"), Rc::from(text));
    }

    /// Records that `name` (`3001.dat`, `s/3001s01.dat`) exists in no library folder.
    pub fn mark_absent(&self, name: &str) {
        self.0.borrow_mut().absent.insert(name.to_lowercase().replace('\\', "/"));
    }

    pub fn len(&self) -> usize {
        self.0.borrow().files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Names asked for and found nowhere yet, forgotten once returned. Names that turned up in
    /// a later folder of the search path (found in `p/` after a miss in `parts/`) are not missing.
    pub fn take_needed(&self) -> Vec<String> {
        let mut i = self.0.borrow_mut();
        let needed = std::mem::take(&mut i.needed);
        needed
            .into_iter()
            .filter(|n| !DEFAULT_SEARCH_PATHS.iter().any(|d| i.files.contains_key(&format!("{d}/{n}"))))
            .collect()
    }
}

impl Source for MemSource {
    fn read(&self, rel: &str) -> Result<Option<String>, String> {
        let mut i = self.0.borrow_mut();
        if let Some(t) = i.files.get(rel) {
            return Ok(Some(t.to_string()));
        }
        let name = logical(rel).to_string();
        if !i.absent.contains(&name) {
            i.needed.insert(name);
        }
        Ok(None)
    }
}

/// Loads a model from the in-memory library. `Err(names)` means those files must be added first.
pub fn try_load(src: &MemSource, colors: &ColorTable, text: &str) -> Result<(GeometryBuilder<MemSource>, ModelData), Vec<String>> {
    src.take_needed(); // anything left from an earlier pass is irrelevant
    let mut resolver = FileResolver::new(src.clone());
    let model = build_model_from_text(&mut resolver, text, Default::default()).map_err(|e| vec![format!("error: {e}")])?;
    let mut builder = GeometryBuilder::new(resolver, colors.clone());
    let mut seen = HashSet::new();
    for g in &model.groups {
        if seen.insert(g.part.clone()) {
            builder.build(&g.part).map_err(|e| vec![format!("error: {e}")])?;
        }
    }
    let needed = src.take_needed();
    if needed.is_empty() { Ok((builder, model)) } else { Err(needed) }
}
