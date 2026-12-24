//! A batch of changes to a part, produced by an operation and applied as one undo step.
//!
//! Operations do not mutate the document: they read it and return an [`Edit`]. That gives the live
//! preview for free (apply to a clone), a single undo step (the caller wraps [`PartDoc::apply`] in
//! `History::edit`), and MCP tools that can dry-run.

use super::{Entry, PartDoc, Prim};

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Delete line `id`.
    Remove(u64),
    /// Replace line `id`, in place, by these lines (new ids; empty = remove).
    Replace(u64, Vec<Prim>),
    /// Rewrite line `id` keeping its id (a moved vertex, a recolour).
    Set(u64, Prim),
    /// Append after the last geometry line.
    Add(Prim),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edit {
    pub changes: Vec<Change>,
}

/// What [`PartDoc::apply`] did, so the caller can fix the selection up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub added: Vec<u64>,
    pub removed: Vec<u64>,
    pub changed: Vec<u64>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn remove(&mut self, id: u64) -> &mut Self {
        self.changes.push(Change::Remove(id));
        self
    }

    pub fn replace(&mut self, id: u64, with: Vec<Prim>) -> &mut Self {
        self.changes.push(Change::Replace(id, with));
        self
    }

    pub fn set(&mut self, id: u64, p: Prim) -> &mut Self {
        self.changes.push(Change::Set(id, p));
        self
    }

    pub fn add(&mut self, p: Prim) -> &mut Self {
        self.changes.push(Change::Add(p));
        self
    }

    /// `doc` with this edit applied, `doc` itself untouched: the preview.
    pub fn preview(&self, doc: &PartDoc) -> PartDoc {
        let mut copy = doc.clone();
        copy.apply(self);
        copy
    }
}

impl PartDoc {
    /// Applies `edit`. A change naming a line that does not exist is skipped.
    pub fn apply(&mut self, edit: &Edit) -> Applied {
        let mut out = Applied::default();
        for c in &edit.changes {
            match c {
                Change::Remove(id) => {
                    if self.remove(*id) {
                        out.removed.push(*id);
                    }
                }
                Change::Set(id, p) => {
                    if self.change(*id, |q| {
                        *q = p.clone();
                        true
                    }) {
                        out.changed.push(*id);
                    }
                }
                Change::Add(p) => out.added.push(self.add(p.clone())),
                Change::Replace(id, with) => {
                    let Some(at) = self.entries.iter().position(|e| matches!(e, Entry::Prim(i, _, _) if i == id)) else { continue };
                    self.entries.remove(at);
                    out.removed.push(*id);
                    // `BFC INVERTNEXT` before the line goes for every sub-file that takes its place
                    let inverted = at > 0 && matches!(&self.entries[at - 1], Entry::Raw(l) if l.split_whitespace().eq(["0", "BFC", "INVERTNEXT"]));
                    let mut inserted = 0;
                    for (n, p) in with.iter().enumerate() {
                        let new = self.next_id;
                        self.next_id += 1;
                        if inverted && n > 0 && matches!(p, Prim::Ref { .. }) {
                            self.entries.insert(at + inserted, Entry::Raw("0 BFC INVERTNEXT".to_string()));
                            inserted += 1;
                        }
                        self.entries.insert(at + inserted, Entry::Prim(new, p.clone(), None));
                        inserted += 1;
                        out.added.push(new);
                    }
                }
            }
        }
        out
    }
}
