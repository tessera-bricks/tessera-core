//! The document itself: its lines, read and written, and the parts placed by them.

use crate::parse::{parse_placement, placement_line};
use crate::math::Mat;
use crate::text::{line_ending, meta, strip_bom};
use super::Lines;
use std::collections::HashMap;
use std::rc::Rc;

/// One part (or sub-model) placed in the document.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Stable for the life of the document; undo/redo restore the same ids.
    pub id: u64,
    /// File name as written (`3001.dat`).
    pub part: String,
    pub color: i32,
    pub matrix: Mat,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Entry {
    /// Any line that is not an editable placement, kept verbatim (comments, steps, headers...).
    Raw(String),
    Part(Placed),
}

/// An LDraw file as a list of lines where the type-1 lines are editable. Everything else is
/// written back exactly as read (line endings included), so opening and saving a file does not
/// rewrite it.
///
/// An MPD has several files (`0 FILE` sections). One is *active* at a time (the main file at first,
/// see [`Document::set_active`]): the part list, adding and the build steps are those of the active
/// file, while the other files are kept as they are.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    pub(super) entries: Lines,
    pub(super) next_id: u64,
    /// The file being edited: its index among the `0 FILE` sections (0 = the main file). `parts`,
    /// `add`, the build steps... work on this file; ids and `get` reach every file.
    pub(super) active: usize,
    /// Every placement line as it was read, with the part it gave, so a part nobody touched is
    /// written back exactly as it came (spacing, number formats). Shared by clones (undo snapshots).
    pub(super) originals: Rc<HashMap<u64, (Placed, String)>>,
    /// The text read ended its lines with CRLF, so does the text written.
    pub(super) crlf: bool,
}

impl Document {
    pub fn new() -> Document {
        Document::default()
    }

    pub fn from_text(text: &str) -> Document {
        let mut doc = Document { crlf: line_ending(text) == "\r\n", ..Document::default() };
        doc.push_lines(strip_bom(text));
        doc
    }

    /// Adds the lines of `text` at the end, remembering how each part line was written.
    pub(super) fn push_lines(&mut self, text: &str) {
        let originals = Rc::make_mut(&mut self.originals);
        for line in text.lines() {
            match parse_placement(line) {
                Some((color, matrix, part)) => {
                    let id = self.next_id;
                    self.next_id += 1;
                    let placed = Placed { id, part, color, matrix };
                    originals.insert(id, (placed.clone(), line.to_string()));
                    self.entries.push(Entry::Part(placed));
                }
                None => self.entries.push(Entry::Raw(line.to_string())),
            }
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for e in self.entries.iter() {
            match e {
                Entry::Raw(l) => out.push_str(l),
                // Untouched since it was read: the line as it was.
                Entry::Part(p) => match self.originals.get(&p.id) {
                    Some((was, line)) if was == p => out.push_str(line),
                    _ => out.push_str(&placement_line(p.color, &p.matrix, &p.part)),
                },
            }
            out.push_str(if self.crlf { "\r\n" } else { "\n" });
        }
        out
    }

    /// The parts of the active file, in file order.
    pub fn parts(&self) -> impl Iterator<Item = &Placed> {
        let (start, end) = self.range_of(self.active).unwrap_or((0, 0));
        self.entries[start..end].iter().filter_map(|e| if let Entry::Part(p) = e { Some(p) } else { None })
    }

    /// The parts of file `file` (0 = the main file), active or not.
    pub fn parts_of(&self, file: usize) -> impl Iterator<Item = &Placed> {
        let (start, end) = self.range_of(file).unwrap_or((0, 0));
        self.entries[start..end].iter().filter_map(|e| if let Entry::Part(p) = e { Some(p) } else { None })
    }

    /// Number of parts in the active file.
    pub fn len(&self) -> usize {
        self.parts().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A part of any file, by id.
    pub fn get(&self, id: u64) -> Option<&Placed> {
        match &self.entries[self.position(id)?] {
            Entry::Part(p) => Some(p),
            Entry::Raw(_) => None,
        }
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Placed> {
        let at = self.position(id)?;
        self.entries.part_mut(at)
    }

    /// A number that changes whenever the lines do (two documents with the same number have the same lines): what a
    /// view computed from the document stays right while it is the same. The active file is not part of it.
    pub fn revision(&self) -> u64 {
        self.entries.revision()
    }

    /// Adds a part to the active file, after its last part (or at its end when there is none).
    pub fn add(&mut self, part: &str, color: i32, matrix: Mat) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let (start, end) = self.body_range(self.active).unwrap_or((0, self.entries.len()));
        let at = self.entries[start..end].iter().rposition(|e| matches!(e, Entry::Part(_))).map_or(end, |i| start + i + 1);
        self.entries.insert(at, Entry::Part(Placed { id, part: part.to_string(), color, matrix }));
        id
    }

    /// Takes out a part, with the `0 BFC INVERTNEXT` that belongs to it.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(at) = self.position(id) else { return false };
        let start = self.unit_start(at);
        self.entries.drain(start..=at);
        true
    }

    pub(super) fn position(&self, id: u64) -> Option<usize> {
        self.entries.position(id)
    }

    /// Where the lines that go with the part at `at` begin: a `0 BFC INVERTNEXT` right above a
    /// placement is part of it and moves or goes with it.
    pub(super) fn unit_start(&self, at: usize) -> usize {
        let mut first = at;
        while first > 0 && matches!(&self.entries[first - 1], Entry::Raw(l) if meta(l, "BFC") == Some("INVERTNEXT")) {
            first -= 1;
        }
        first
    }

    pub fn set_matrix(&mut self, id: u64, matrix: Mat) -> bool {
        self.get_mut(id).map(|p| p.matrix = matrix).is_some()
    }

    pub fn set_color(&mut self, id: u64, color: i32) -> bool {
        self.get_mut(id).map(|p| p.color = color).is_some()
    }

    /// Puts another part where line `id` is, keeping its place and colour.
    pub fn set_part(&mut self, id: u64, part: &str) -> bool {
        self.get_mut(id).map(|p| p.part = part.to_string()).is_some()
    }
}
