//! The lines of a document and what is looked up in them often. The lookups are built on demand and dropped when the
//! lines change, so a panel that asks for every file and part of a large model does not read all of it each time.

use super::{Entry, Placed};
use crate::parse::normalize_file_name;
use crate::text::{is_meta, meta};
use std::cell::{Cell, OnceCell};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Looking a part up by reading the lines is cheap a few times; after this many without a change, they are indexed.
const LOOKUPS_BEFORE_INDEXING: u32 = 8;

/// The `0 FILE` sections.
#[derive(Debug)]
pub(super) struct Files {
    /// Positions of the `0 FILE` lines.
    pub lines: Vec<usize>,
    /// The name each file gives itself (one empty name for a text without `0 FILE` lines).
    pub names: Vec<String>,
    /// The names as references are matched with.
    pub keys: Vec<String>,
    by_key: HashMap<String, usize>,
}

impl Files {
    /// The file a reference names.
    pub fn named(&self, name: &str) -> Option<usize> {
        self.by_key.get(&normalize_file_name(name)).copied()
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Lines {
    list: Vec<Entry>,
    revision: u64,
    files: OnceCell<Rc<Files>>,
    parts: OnceCell<Rc<HashMap<u64, usize>>>,
    lookups: Cell<u32>,
}

/// A number no other state of any document has had: undo then another edit never gives an old one back.
fn fresh() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl PartialEq for Lines {
    fn eq(&self, other: &Lines) -> bool {
        self.list == other.list
    }
}

impl Deref for Lines {
    type Target = Vec<Entry>;

    fn deref(&self) -> &Vec<Entry> {
        &self.list
    }
}

/// Any change through here may add, remove or rename lines: everything looked up is forgotten.
impl DerefMut for Lines {
    fn deref_mut(&mut self) -> &mut Vec<Entry> {
        self.revision = fresh();
        self.files.take();
        self.parts.take();
        self.lookups.set(0);
        &mut self.list
    }
}

impl Lines {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The part written at `at`, to be changed. Its line stays where it is with the same id, so the lookups hold.
    pub fn part_mut(&mut self, at: usize) -> Option<&mut Placed> {
        match self.list.get_mut(at) {
            Some(Entry::Part(p)) => {
                self.revision = fresh();
                Some(p)
            }
            _ => None,
        }
    }

    pub fn files(&self) -> &Files {
        self.files.get_or_init(|| {
            let lines: Vec<usize> = self.list.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Raw(l) if is_meta(l, "FILE"))).map(|(i, _)| i).collect();
            let mut names: Vec<String> = lines
                .iter()
                .map(|&i| match &self.list[i] {
                    Entry::Raw(l) => meta(l, "FILE").unwrap_or_default().to_string(),
                    Entry::Part(_) => String::new(),
                })
                .collect();
            if names.is_empty() {
                names.push(String::new());
            }
            let keys: Vec<String> = names.iter().map(|n| normalize_file_name(n)).collect();
            let mut by_key = HashMap::new();
            for (i, key) in keys.iter().enumerate().filter(|(_, k)| !k.is_empty()) {
                by_key.entry(key.clone()).or_insert(i);
            }
            Rc::new(Files { lines, names, keys, by_key })
        })
    }

    /// Where the part `id` is written.
    pub fn position(&self, id: u64) -> Option<usize> {
        let find = |e: &Entry| matches!(e, Entry::Part(p) if p.id == id);
        if self.parts.get().is_none() {
            self.lookups.set(self.lookups.get().saturating_add(1));
            if self.lookups.get() <= LOOKUPS_BEFORE_INDEXING {
                return self.list.iter().position(find);
            }
        }
        let index = self.parts.get_or_init(|| Rc::new(self.list.iter().enumerate().filter_map(|(i, e)| if let Entry::Part(p) = e { Some((p.id, i)) } else { None }).collect()));
        index.get(&id).copied()
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::{identity_at, Document};

    const TEXT: &str = "0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 sub.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n0 STEP\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3002.dat\n0 FILE sub.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3003.dat\n";

    /// What the index answers is what reading the lines again from scratch answers.
    fn agrees(d: &Document) {
        let again = Document::from_text(&d.to_text());
        assert_eq!(d.file_names(), again.file_names());
        for f in 0..d.file_names().len() {
            assert_eq!(d.section_of(&d.file_names()[f]), Some(f));
        }
        let ids: Vec<u64> = (0..d.file_names().len()).flat_map(|f| d.parts_of(f).map(|p| p.id)).collect();
        // more look-ups than it takes to index them, twice
        for _ in 0..8 {
            for &id in &ids {
                assert_eq!(d.get(id).map(|p| p.id), Some(id));
            }
        }
        let steps = d.part_steps();
        assert_eq!(steps.len(), d.parts().count());
        for p in d.parts() {
            assert_eq!(steps.get(&p.id).copied(), d.step_of(p.id), "{}", p.part);
        }
    }

    #[test]
    fn the_lookups_follow_every_kind_of_change() {
        let mut d = Document::from_text(TEXT);
        agrees(&d);
        let ids: Vec<u64> = d.parts().map(|p| p.id).collect();
        let before = d.revision();
        assert!(d.set_matrix(ids[1], identity_at(10.0, 0.0, 0.0)));
        assert!(d.revision() != before && d.get(ids[1]).unwrap().matrix[3] == 10.0);
        agrees(&d);
        let added = d.add("3004.dat", 4, identity_at(0.0, 0.0, 0.0));
        assert_eq!(d.get(added).unwrap().part, "3004.dat");
        agrees(&d);
        assert!(d.remove(ids[1]));
        assert!(d.get(ids[1]).is_none());
        agrees(&d);
        assert_eq!(d.section_of("SUB.ldr"), Some(1), "references ignore case");
        assert_eq!(d.section_of("nothing.ldr"), None);
    }

    #[test]
    fn a_revision_is_never_given_twice_even_after_going_back() {
        let first = Document::from_text(TEXT);
        let id = first.parts().next().unwrap().id;
        let (mut one, mut other) = (first.clone(), first.clone());
        assert_eq!(one.revision(), first.revision(), "a copy has the same lines");
        one.set_color(id, 1);
        other.set_color(id, 2); // the same change of the same snapshot, but other lines
        assert_ne!(one.revision(), other.revision());
        assert_eq!(one, one.clone());
        assert_ne!(one, other);
    }
}
