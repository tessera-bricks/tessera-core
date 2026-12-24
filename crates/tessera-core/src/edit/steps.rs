//! Build steps. A step ends at each `0 STEP` line of the file being edited. Steps are 1-based.

use super::{Document, Entry};
use crate::text::is_meta;

impl Document {
    pub(super) fn is_step_line(e: &Entry) -> bool {
        matches!(e, Entry::Raw(l) if is_meta(l, "STEP"))
    }

    /// End (exclusive) of the active file.
    fn section_end(&self) -> usize {
        self.range_of(self.active).map_or(self.entries.len(), |r| r.1)
    }

    /// Positions of the `0 STEP` lines of the active file.
    fn step_lines(&self) -> Vec<usize> {
        let (start, end) = self.range_of(self.active).unwrap_or((0, self.entries.len()));
        (start..end).filter(|&i| Self::is_step_line(&self.entries[i])).collect()
    }

    /// Number of build steps: one more than the number of `0 STEP` lines, except that a trailing
    /// `0 STEP` (nothing after it) does not open an empty step.
    pub fn step_count(&self) -> u32 {
        let lines = self.step_lines();
        let end = self.section_end();
        let trailing = lines.last().is_some_and(|&l| !self.entries[l + 1..end].iter().any(|e| matches!(e, Entry::Part(_))));
        (lines.len() + 1 - usize::from(trailing)) as u32
    }

    /// The step (1-based) a part of the active file belongs to.
    pub fn step_of(&self, id: u64) -> Option<u32> {
        let at = self.active_position(id)?;
        Some(self.step_lines().iter().filter(|&&l| l < at).count() as u32 + 1)
    }

    /// [`Document::step_of`] for every part of the active file at once, in one reading of it.
    pub fn part_steps(&self) -> std::collections::HashMap<u64, u32> {
        let Some((start, end)) = self.range_of(self.active) else { return Default::default() };
        let (mut step, mut out) = (1, std::collections::HashMap::new());
        let mut lines = self.step_lines().into_iter().peekable();
        for (at, e) in self.entries.iter().enumerate().take(end).skip(start) {
            while lines.next_if(|&l| l < at).is_some() {
                step += 1;
            }
            if let Entry::Part(p) = e {
                out.insert(p.id, step);
            }
        }
        out
    }

    /// Ends the current step right after the part: the parts that follow it in the file start
    /// the next step. False when the part does not exist or is already the last of its step.
    pub fn split_step_after(&mut self, id: u64) -> bool {
        let Some(at) = self.active_position(id) else { return false };
        // what comes next, a part or the end of the step, among what follows in the file
        let next = self.entries[at + 1..self.section_end()].iter().find(|e| matches!(e, Entry::Part(_)) || Self::is_step_line(e));
        if !matches!(next, Some(Entry::Part(_))) {
            return false;
        }
        self.entries.insert(at + 1, Entry::Raw("0 STEP".into()));
        true
    }

    /// How many parts each step of the active file has.
    pub fn step_sizes(&self) -> Vec<usize> {
        let (start, end) = self.range_of(self.active).unwrap_or((0, self.entries.len()));
        let mut sizes = vec![0];
        for e in &self.entries[start..end] {
            match e {
                e if Self::is_step_line(e) => sizes.push(0),
                Entry::Part(_) => *sizes.last_mut().expect("never empty") += 1,
                _ => {}
            }
        }
        sizes.truncate(self.step_count() as usize);
        sizes
    }

    /// Opens an empty step right after step `step`, which must not be the last one (a part put in
    /// step `step_count() + 1` opens that one).
    pub fn insert_step_after(&mut self, step: u32) -> bool {
        if step == 0 || step >= self.step_count() {
            return false;
        }
        let Some(&l) = self.step_lines().get(step as usize - 1) else { return false };
        self.entries.insert(l, Entry::Raw("0 STEP".into()));
        true
    }

    /// Merges step `step` with the next one by removing the `0 STEP` line that separates them.
    pub fn merge_step_with_next(&mut self, step: u32) -> bool {
        let lines = self.step_lines();
        match step.checked_sub(1).and_then(|i| lines.get(i as usize)) {
            Some(&l) => {
                self.entries.remove(l);
                true
            }
            None => false,
        }
    }

    /// Moves a part to the end of step `step`. `step_count() + 1` opens a new last step. False
    /// for an unknown part or a step out of range.
    pub fn set_step(&mut self, id: u64, step: u32) -> bool {
        let Some(from) = self.active_position(id) else { return false };
        if step == 0 || step > self.step_count() + 1 {
            return false;
        }
        if self.step_of(id) == Some(step) {
            return true;
        }
        let first = self.unit_start(from);
        let unit: Vec<Entry> = self.entries.drain(first..=from).collect();
        let lines = self.step_lines();
        let (start, end) = self.body_range(self.active).unwrap_or((0, self.entries.len()));
        let after_last_part = self.entries[start..end].iter().rposition(|e| matches!(e, Entry::Part(_))).map(|i| start + i + 1);
        let at = if let Some(&l) = lines.get(step as usize - 1) {
            l // before the `0 STEP` that ends the step
        } else if step as usize == lines.len() + 1 {
            // the last step: after a trailing `0 STEP` if there is one, else after the last part
            match (lines.last(), after_last_part) {
                (Some(&l), Some(p)) if p > l => p,
                (Some(&l), _) => l + 1,
                (None, p) => p.unwrap_or(end),
            }
        } else {
            // one step past the last: close the last step, then start a new one
            let p = after_last_part.unwrap_or(end);
            self.entries.insert(p, Entry::Raw("0 STEP".into()));
            p + 1
        };
        self.entries.splice(at..at, unit);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_counted_and_opened_in_the_middle() {
        let mut d = Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3002.dat\n");
        assert_eq!(d.step_sizes(), vec![1, 1]);
        assert!(!d.insert_step_after(2) && d.insert_step_after(1));
        assert_eq!(d.step_sizes(), vec![1, 0, 1]);
        let id = d.add("3003.dat", 4, crate::math::IDENTITY);
        assert!(d.set_step(id, 2));
        assert_eq!(d.step_sizes(), vec![1, 1, 1]);
    }
}
