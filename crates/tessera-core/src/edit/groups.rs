//! Sub-models made of lines of the document: grouping, moving into one, linked mirror images.

use super::{identity_at, Document, Entry, Placed};
use crate::colors::INHERIT_COLOR;
use crate::math::Mat;

/// A line of a file as far as its content goes: a part, or the end of a build step.
#[derive(Debug, Clone, PartialEq)]
pub enum BodyLine {
    Part(Placed),
    Step,
}

/// The comment naming the sub-model a sub-model is the linked mirror image of.
pub(super) const MIRROR: &str = "0 !TESSERA MIRROR ";

impl Document {
    /// Makes a sub-model `name` of these lines of the file being edited: they move to a new
    /// `0 FILE` section, relative to `origin`, and one line placing it takes the place of the last
    /// of them (so it comes in their latest build step). Build steps among them are kept inside the
    /// sub-model; steps of the edited file left with nothing are removed. A plain `.ldr` becomes a
    /// multi-part document. Returns the new line, `None` (nothing changes) when a line is not of
    /// the edited file, there is none, or a file is already called `name`.
    pub fn group(&mut self, ids: &[u64], name: &str, origin: [f64; 3]) -> Option<u64> {
        if ids.is_empty() || ids.iter().any(|&id| self.active_position(id).is_none()) || self.section_of(name).is_some() {
            return None;
        }
        self.name_main_file();
        let (start, end) = self.range_of(self.active)?;
        let mut section = Self::section_head(name);
        // positions of the grouped lines, and of the steps that only held some of them
        let (mut taken, mut emptied) = (Vec::new(), Vec::new());
        let (mut step, mut last_step, mut kept) = (0, None, false);
        let mut in_step: Vec<usize> = Vec::new();
        for (at, entry) in self.entries.iter().enumerate().take(end).skip(start) {
            match entry {
                e if Self::is_step_line(e) => {
                    if !kept && !in_step.is_empty() {
                        emptied.push((at, in_step.clone()));
                    }
                    (step, kept) = (step + 1, false);
                    in_step.clear();
                }
                Entry::Part(p) if ids.contains(&p.id) => {
                    if last_step.is_some_and(|s| s != step) {
                        section.push(Entry::Raw("0 STEP".into()));
                    }
                    last_step = Some(step);
                    let first = self.unit_start(at);
                    section.extend_from_slice(&self.entries[first..at]);
                    taken.extend(first..at);
                    let mut moved = p.clone();
                    for (i, o) in [3, 7, 11].into_iter().zip(origin) {
                        moved.matrix[i] -= o;
                    }
                    section.push(Entry::Part(moved));
                    taken.push(at);
                    in_step.push(at);
                }
                Entry::Part(_) => kept = true,
                Entry::Raw(_) => {}
            }
        }
        let last = taken.pop()?;
        let id = self.next_id;
        self.next_id += 1;
        let matrix = identity_at(origin[0], origin[1], origin[2]);
        self.entries[last] = Entry::Part(Placed { id, part: name.to_string(), color: INHERIT_COLOR, matrix });
        let mut gone = taken;
        // the step that now holds the new line stays
        gone.extend(emptied.into_iter().filter(|(_, held)| !held.contains(&last)).map(|(at, _)| at));
        gone.sort_unstable();
        for at in gone.into_iter().rev() {
            self.entries.remove(at);
        }
        self.entries.extend(section);
        Some(id)
    }

    /// Moves lines of the file being edited into file `file`, after its last part, each placed there
    /// as `place` says from where it was. The step they leave empty, if any, is removed. False
    /// (nothing changes) for a line that is not of the edited file, or for that file itself.
    pub fn move_into(&mut self, ids: &[u64], file: usize, place: impl Fn(&Mat) -> Mat) -> bool {
        if ids.is_empty() || file == self.active || file >= self.file_count() || ids.iter().any(|&id| self.active_position(id).is_none()) {
            return false;
        }
        for &id in ids {
            let Some(part_at) = self.active_position(id) else { continue };
            let at = self.unit_start(part_at);
            let mut unit: Vec<Entry> = self.entries.drain(at..=part_at).collect();
            if let Some(Entry::Part(moved)) = unit.last_mut() {
                moved.matrix = place(&moved.matrix);
            }
            // a step with no part left goes with it
            let (start, end) = self.range_of(self.active).unwrap_or((0, self.entries.len()));
            let ends_step = |i: usize| i < end && Self::is_step_line(&self.entries[i]);
            let before = self.entries[start..at].iter().rposition(|e| matches!(e, Entry::Part(_)) || Self::is_step_line(e));
            if ends_step(at) && before.is_none_or(|i| Self::is_step_line(&self.entries[start + i])) {
                self.entries.remove(at);
            }
            let Some((from, to)) = self.body_range(file) else { continue };
            let after = self.entries[from..to].iter().rposition(|e| matches!(e, Entry::Part(_))).map_or(to, |i| from + i + 1);
            self.entries.splice(after..after, unit);
        }
        true
    }

    /// The parts and step ends of file `file`, in order.
    pub fn body(&self, file: usize) -> Vec<BodyLine> {
        let (start, end) = self.range_of(file).unwrap_or((0, 0));
        self.entries[start..end].iter().filter_map(|e| match e {
            Entry::Part(p) => Some(BodyLine::Part(p.clone())),
            e if Self::is_step_line(e) => Some(BodyLine::Step),
            Entry::Raw(_) => None,
        }).collect()
    }

    /// Puts `body` in the place of what file `file` holds; its heading comments stay. The parts get
    /// new ids.
    pub fn set_body(&mut self, file: usize, body: &[BodyLine]) {
        let Some((start, end)) = self.body_range(file) else { return };
        let first = (start..end).find(|&i| matches!(self.entries[i], Entry::Part(_)) || Self::is_step_line(&self.entries[i])).unwrap_or(end);
        let new = self.entries_of(body);
        self.entries.splice(first..end, new);
    }

    fn entries_of(&mut self, body: &[BodyLine]) -> Vec<Entry> {
        body.iter()
            .map(|l| match l {
                BodyLine::Step => Entry::Raw("0 STEP".into()),
                BodyLine::Part(p) => {
                    let id = self.next_id;
                    self.next_id += 1;
                    Entry::Part(Placed { id, ..p.clone() })
                }
            })
            .collect()
    }

    /// Adds a sub-model at the end, the linked mirror image of `mirror` if one is named. A plain
    /// `.ldr` becomes a multi-part document.
    pub fn add_file(&mut self, name: &str, mirror: Option<&str>, body: &[BodyLine]) {
        self.name_main_file();
        let mut section = Self::section_head(name);
        if let Some(source) = mirror {
            section.push(Entry::Raw(format!("{MIRROR}{source}")));
        }
        section.extend(self.entries_of(body));
        self.entries.extend(section);
    }

    /// The name of the sub-model `file` is the linked mirror image of.
    pub fn mirror_source(&self, file: usize) -> Option<String> {
        let (start, end) = self.range_of(file)?;
        self.entries[start..end].iter().find_map(|e| match e {
            Entry::Raw(l) => l.trim().strip_prefix(MIRROR).map(|n| n.trim().to_string()),
            Entry::Part(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::translated;

    #[test]
    fn grouping_moves_lines_into_a_sub_model_and_drops_the_steps_it_empties() {
        let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 1 20 -24 40 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 2 60 0 40 1 0 0 0 1 0 0 0 1 3003.dat\n1 7 0 0 90 1 0 0 0 1 0 0 0 1 3005.dat\n";
        let mut doc = Document::from_text(text);
        let ids: Vec<u64> = doc.parts().map(|p| p.id).collect();
        let new = doc.group(&[ids[1], ids[2]], "groupe-1.ldr", [40.0, 0.0, 40.0]).unwrap();
        assert_eq!(doc.file_names(), ["main.ldr", "groupe-1.ldr"]);
        // the step that held only a grouped line is gone, the new line is in the last of theirs
        assert_eq!(doc.step_count(), 2);
        assert_eq!(doc.step_of(new), Some(2));
        assert_eq!(doc.parts().map(|p| p.id).collect::<Vec<_>>(), [ids[0], new, ids[3]]);
        let inside: Vec<[f64; 3]> = doc.parts_of(1).map(|p| [p.matrix[3], p.matrix[7], p.matrix[11]]).collect();
        assert_eq!(inside, [[-20.0, -24.0, 0.0], [20.0, 0.0, 0.0]]);
        assert!(doc.set_active(1));
        assert_eq!(doc.step_count(), 2);
        // written and read again, it is the same document
        let again = Document::from_text(&doc.to_text());
        assert_eq!(again.file_names(), doc.file_names());
        assert_eq!(again.to_text(), doc.to_text());
        // a line can be moved into the sub-model, and the step it leaves empty goes
        assert!(doc.set_active(0));
        assert!(doc.move_into(&[ids[0]], 1, |m| translated(m, -40.0, 0.0, -40.0)));
        assert_eq!((doc.len(), doc.step_count(), doc.parts_of(1).count()), (2, 1, 3));
        assert_eq!(doc.get(ids[0]).map(|p| p.matrix[3]), Some(-40.0));
        assert!(doc.set_active(1));
        // a line of another file cannot be grouped from here
        assert_eq!(doc.group(&[ids[3]], "groupe-2.ldr", [0.0; 3]), None);
    }
}
