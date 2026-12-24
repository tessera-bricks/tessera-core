//! Named groups of lines, to show and hide together. They are written in the file itself, as comments
//! other programs ignore, around the lines they hold:
//!
//! ```text
//! 0 !TESSERA GROUP BEGIN Studs
//! 1 16 ... stud.dat
//! 0 !TESSERA GROUP END Studs
//! ```
//!
//! A group scattered over the file is written as several such blocks, and a line may be in several
//! groups. Being positions, they follow the edits: what replaces a line of a group is in the group.

use super::{Entry, PartDoc};
use std::collections::BTreeSet;

const MARK: &str = "!TESSERA";

/// The name and the lines (ids) of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub ids: Vec<u64>,
}

/// `(begins, name)` when the line opens or closes a block.
fn marker(line: &str) -> Option<(bool, &str)> {
    let rest = line.trim().strip_prefix('0')?.trim_start().strip_prefix(MARK)?.trim_start().strip_prefix("GROUP")?.trim_start();
    let (word, name) = rest.split_once(char::is_whitespace)?;
    let begins = match word {
        "BEGIN" => true,
        "END" => false,
        _ => return None,
    };
    Some((begins, name.trim()))
}

fn is_invert_next(e: &Entry) -> bool {
    matches!(e, Entry::Raw(l) if l.split_whitespace().eq(["0", "BFC", "INVERTNEXT"]))
}

/// Where a line added after the geometry line at `last` goes: outside the blocks that end there.
pub(super) fn after_blocks(entries: &[Entry], last: usize) -> usize {
    let closing = entries[last + 1..].iter().take_while(|e| matches!(e, Entry::Raw(l) if marker(l).is_some_and(|m| !m.0))).count();
    last + 1 + closing
}

impl PartDoc {
    /// The groups that hold something, in the order they first appear.
    pub fn groups(&self) -> Vec<Group> {
        let mut out: Vec<Group> = Vec::new();
        let mut open: Vec<&str> = Vec::new();
        for e in &self.entries {
            match e {
                Entry::Raw(l) => match marker(l) {
                    Some((true, name)) => open.push(name),
                    Some((false, name)) => open.retain(|o| *o != name),
                    None => {}
                },
                Entry::Prim(id, ..) => {
                    for name in &open {
                        match out.iter_mut().find(|g| g.name == *name) {
                            Some(g) if g.ids.last() != Some(id) => g.ids.push(*id),
                            Some(_) => {}
                            None => out.push(Group { name: name.to_string(), ids: vec![*id] }),
                        }
                    }
                }
            }
        }
        out
    }

    /// Makes `ids` the lines of the group `name` (none: the group is gone). False when the name
    /// cannot be written or nothing changed.
    pub fn set_group(&mut self, name: &str, ids: &BTreeSet<u64>) -> bool {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return false;
        }
        let before = self.to_text();
        self.entries.retain(|e| !matches!(e, Entry::Raw(l) if marker(l).is_some_and(|m| m.1 == name)));
        let member = |e: &Entry| matches!(e, Entry::Prim(i, ..) if ids.contains(i));
        let mut i = 0;
        while i < self.entries.len() {
            if !member(&self.entries[i]) {
                i += 1;
                continue;
            }
            // the block runs on over comments, up to the last member before a line that is not one
            let mut last = i;
            for (j, e) in self.entries.iter().enumerate().skip(i + 1) {
                match e {
                    Entry::Prim(..) if member(e) => last = j,
                    Entry::Prim(..) => break,
                    Entry::Raw(_) => {}
                }
            }
            self.entries.insert(last + 1, Entry::Raw(format!("0 {MARK} GROUP END {name}")));
            // `BFC INVERTNEXT` speaks of the very next line: nothing goes between them
            let mut first = i;
            while first > 0 && is_invert_next(&self.entries[first - 1]) {
                first -= 1;
            }
            self.entries.insert(first, Entry::Raw(format!("0 {MARK} GROUP BEGIN {name}")));
            i = last + 3;
        }
        before != self.to_text()
    }

    /// Takes every group out of the file, for publication. False when there was none.
    pub fn strip_groups(&mut self) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| !matches!(e, Entry::Raw(l) if marker(l).is_some()));
        self.entries.len() != before
    }
}
