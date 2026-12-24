//! Undo and redo by snapshots of a whole document: simple and exact, and cheap next to a re-render.

use std::collections::VecDeque;

/// How many steps can be undone.
const LIMIT: usize = 200;

/// A document with undo/redo. Edits go through [`History::edit`], which snapshots first.
/// [`crate::Editor`] is this for models, [`crate::partedit::PartEditor`] for parts.
#[derive(Debug, Clone, Default)]
pub struct History<T> {
    pub doc: T,
    undo: VecDeque<T>,
    redo: Vec<T>,
    /// What [`History::checkpoint`] took off the redo side, in case it is cancelled.
    set_aside: Vec<T>,
}

impl<T: Clone> History<T> {
    pub fn new(doc: T) -> Self {
        History { doc, undo: VecDeque::new(), redo: Vec::new(), set_aside: Vec::new() }
    }

    /// Records the current state and returns what could have been redone.
    fn record(&mut self) -> Vec<T> {
        self.undo.push_back(self.doc.clone());
        if self.undo.len() > LIMIT {
            self.undo.pop_front();
        }
        std::mem::take(&mut self.redo)
    }

    /// Runs `f` on the document as one undoable step.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        self.record();
        self.set_aside.clear();
        f(&mut self.doc)
    }

    /// Records the current state as an undo step without changing anything, so that a long
    /// interaction (a drag) can then modify `doc` directly and still undo in one go.
    pub fn checkpoint(&mut self) {
        self.set_aside = self.record();
    }

    /// Drops the last checkpoint (the interaction turned out to change nothing).
    pub fn cancel_checkpoint(&mut self) {
        if self.undo.pop_back().is_some() {
            self.redo = std::mem::take(&mut self.set_aside);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop_back() else { return false };
        self.set_aside.clear();
        self.redo.push(std::mem::replace(&mut self.doc, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.set_aside.clear();
        self.undo.push_back(std::mem::replace(&mut self.doc, next));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_steps_are_forgotten() {
        let mut h = History::new(0);
        for i in 1..=LIMIT + 5 {
            h.edit(|d| *d = i);
        }
        let mut undone = 0;
        while h.undo() {
            undone += 1;
        }
        assert_eq!((undone, h.doc), (LIMIT, 5));
    }
}
