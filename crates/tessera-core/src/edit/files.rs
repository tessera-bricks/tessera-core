//! The files of an MPD (`0 FILE` sections): which there are, which is edited, their names.

use super::groups::MIRROR;
use super::{Document, Entry};
use crate::parse::normalize_file_name;
use crate::text::{is_meta, strip_bom};

/// Case-insensitive part name equality (`3001.DAT` == `3001.dat`).
pub fn same_part(a: &str, b: &str) -> bool {
    normalize_file_name(a) == normalize_file_name(b)
}

impl Document {
    /// The entries of file `file`, as `start..end`. The main file also holds whatever comes before the
    /// first `0 FILE` line; a text without `0 FILE` lines is one file.
    pub(super) fn range_of(&self, file: usize) -> Option<(usize, usize)> {
        let lines = &self.entries.files().lines;
        let n = self.entries.len();
        match (file, lines.len()) {
            (0, 0 | 1) => Some((0, n)),
            (0, _) => Some((0, lines[1])),
            (i, count) if i < count => Some((lines[i], lines.get(i + 1).copied().unwrap_or(n))),
            _ => None,
        }
    }

    /// [`Document::range_of`] up to where parts can go: a part written after `0 NOFILE` or among
    /// the embedded data would not be part of the file.
    pub(super) fn body_range(&self, file: usize) -> Option<(usize, usize)> {
        let (start, end) = self.range_of(file)?;
        let stop = self.entries[start..end].iter().position(|e| matches!(e, Entry::Raw(l) if is_meta(l, "NOFILE") || is_meta(l, "!DATA")));
        Some((start, stop.map_or(end, |i| start + i)))
    }

    /// How many files the document has (a plain `.ldr` has one).
    pub fn file_count(&self) -> usize {
        self.entries.files().lines.len().max(1)
    }

    /// The name each file gives itself (`0 FILE name`); empty for a text that does not.
    pub fn file_names(&self) -> Vec<String> {
        self.entries.files().names.clone()
    }

    /// [`Document::file_names`] as the keys references are matched with.
    pub(crate) fn file_keys(&self) -> &[String] {
        &self.entries.files().keys
    }

    /// The file a reference called `name` points at: the section of that name (a `.dat` one is a part the model
    /// brings with it, not a group).
    pub fn section_of(&self, name: &str) -> Option<usize> {
        self.entries.files().named(name)
    }

    /// A file of the model as a document of its own: the file first, then the sub-models it places (and theirs), each
    /// once, under their `0 FILE` lines. A file that places no sub-model comes alone, without its `0 FILE` line, as a
    /// plain `.ldr`. The second value is whether the text has several files (it must be an `.mpd`). `None` when there
    /// is no such file.
    pub fn export_file(&self, file: usize) -> Option<(String, bool)> {
        self.range_of(file)?;
        // the files it needs, outermost first, each once
        let mut order = vec![file];
        let mut next = 0;
        while next < order.len() {
            let (start, end) = self.body_range(order[next])?;
            for e in &self.entries[start..end] {
                if let Entry::Part(p) = e {
                    if let Some(sub) = self.section_of(&p.part).filter(|s| !order.contains(s)) {
                        order.push(sub);
                    }
                }
            }
            next += 1;
        }
        let several = order.len() > 1;
        let eol = if self.crlf { "\r\n" } else { "\n" };
        let mut out = String::new();
        for f in order {
            let (start, end) = self.range_of(f)?;
            for e in &self.entries[start..end] {
                let line = match e {
                    Entry::Raw(l) => l.clone(),
                    Entry::Part(p) => match self.originals.get(&p.id) {
                        Some((was, line)) if was == p => line.clone(),
                        _ => crate::parse::placement_line(p.color, &p.matrix, &p.part),
                    },
                };
                // alone, the file does not need to say its name
                if !several && is_meta(&line, "FILE") {
                    continue;
                }
                out.push_str(&line);
                out.push_str(eol);
            }
        }
        Some((out, several))
    }

    /// The file being edited (0 = the main file).
    pub fn active(&self) -> usize {
        self.active
    }

    /// Edits file `file` from now on. False (nothing changes) when there is no such file.
    pub fn set_active(&mut self, file: usize) -> bool {
        if file >= self.file_count() {
            return false;
        }
        self.active = file;
        true
    }

    /// Position of a part of the active file (`None` for a part of another file, or an unknown id).
    pub(super) fn active_position(&self, id: u64) -> Option<usize> {
        let (start, end) = self.range_of(self.active)?;
        self.position(id).filter(|at| (start..end).contains(at))
    }

    /// The file a part is in.
    pub fn file_of(&self, id: u64) -> Option<usize> {
        let at = self.position(id)?;
        (0..self.file_count()).find(|&f| self.range_of(f).is_some_and(|(s, e)| (s..e).contains(&at)))
    }

    /// The sub-models the main model does not hold, directly or through others: what is left of a
    /// group once its last line is deleted.
    pub fn unused_files(&self) -> Vec<usize> {
        let mut used = vec![false; self.file_count()];
        let mut next = vec![0];
        while let Some(file) = next.pop() {
            if std::mem::replace(&mut used[file], true) {
                continue;
            }
            next.extend(self.parts_of(file).filter_map(|p| self.section_of(&p.part)));
        }
        (0..used.len()).filter(|&f| !used[f]).collect()
    }

    /// Takes out the sub-models placed nowhere (see [`Document::unused_files`]; the parts the model
    /// brings with it stay), and goes back to the main file. Returns the names taken out.
    pub fn remove_unused_files(&mut self) -> Vec<String> {
        let names = self.file_names();
        let gone: Vec<usize> = self.unused_files().into_iter().filter(|&f| !names[f].to_lowercase().ends_with(".dat")).collect();
        self.remove_files(&gone)
    }

    /// [`Document::remove_unused_files`] for sub-model `file` alone. Refused (`None`) when it is
    /// placed in the model, or in another sub-model, which would lose it.
    pub fn remove_unused_file(&mut self, file: usize) -> Option<String> {
        let name = self.file_names().get(file)?.clone();
        if name.to_lowercase().ends_with(".dat") || !self.unused_files().contains(&file) || self.holder_of(file).is_some() {
            return None;
        }
        self.remove_files(&[file]).pop()
    }

    /// The name of a file that places sub-model `file`.
    pub fn holder_of(&self, file: usize) -> Option<String> {
        let names = self.file_names();
        let key = normalize_file_name(names.get(file)?);
        (0..self.file_count()).filter(|&f| f != file).find(|&f| self.parts_of(f).any(|p| normalize_file_name(&p.part) == key)).map(|f| names[f].clone())
    }

    pub(super) fn remove_files(&mut self, files: &[usize]) -> Vec<String> {
        let names = self.file_names();
        // from the last one: the others keep their places
        let mut gone = files.to_vec();
        gone.sort_unstable();
        for &file in gone.iter().rev() {
            let Some((start, end)) = self.range_of(file) else { continue };
            // embedded data (textures) written after the section stays
            let end = (start..end).find(|&i| matches!(&self.entries[i], Entry::Raw(l) if l.trim_start().starts_with("0 !DATA"))).unwrap_or(end);
            self.entries.drain(start..end);
        }
        let removed: Vec<String> = gone.iter().map(|&f| names[f].clone()).collect();
        let keys: Vec<String> = removed.iter().map(|n| normalize_file_name(n)).collect();
        // a mirror whose source is gone is on its own
        self.entries.retain(|e| !matches!(e, Entry::Raw(l) if l.trim().strip_prefix(MIRROR).is_some_and(|n| keys.contains(&normalize_file_name(n.trim())))));
        if !removed.is_empty() {
            self.active = 0;
        }
        removed
    }

    /// A text without `0 FILE` lines gets one for its only file, before more are added.
    pub(super) fn name_main_file(&mut self) {
        if self.entries.files().lines.is_empty() {
            self.entries.insert(0, Entry::Raw("0 FILE main.ldr".into()));
        }
    }

    pub(super) fn section_head(name: &str) -> Vec<Entry> {
        [format!("0 FILE {name}"), format!("0 {name}"), format!("0 Name: {name}")].map(Entry::Raw).into()
    }

    /// Gives sub-model `file` another name (`.ldr` added when there is no extension), in its own
    /// header and in every line that places it. Returns the name taken, or `None` (nothing
    /// changes) for a main file that does not name itself (`0 FILE`), an empty or `.dat` name, or one another file has.
    pub fn rename_file(&mut self, file: usize, name: &str) -> Option<String> {
        let mut name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.to_lowercase().ends_with(".dat") {
            return None;
        }
        if ![".ldr", ".mpd"].iter().any(|e| name.to_lowercase().ends_with(e)) {
            name.push_str(".ldr");
        }
        let names = self.file_names();
        let old = normalize_file_name(names.get(file)?);
        if old.is_empty() {
            return None;
        }
        // a part the model brings with it keeps its name: it is how the library's are told apart
        if old.ends_with(".dat") {
            return None;
        }
        let new = normalize_file_name(&name);
        if names.iter().enumerate().any(|(i, n)| i != file && normalize_file_name(n) == new) {
            return None;
        }
        let (start, end) = self.range_of(file)?;
        for entry in &mut self.entries[start..end] {
            let Entry::Raw(line) = entry else { continue };
            let Some(rest) = line.trim().strip_prefix("0 ") else { continue };
            for prefix in ["FILE ", "Name: ", ""] {
                if rest.strip_prefix(prefix).is_some_and(|r| normalize_file_name(r) == old) {
                    *entry = Entry::Raw(format!("0 {prefix}{name}"));
                    break;
                }
            }
        }
        for e in self.entries.iter_mut() {
            if let Entry::Raw(l) = e {
                if l.trim().strip_prefix(MIRROR).is_some_and(|n| normalize_file_name(n.trim()) == old) {
                    *l = format!("{MIRROR}{name}");
                }
            }
            if let Entry::Part(p) = e {
                if normalize_file_name(&p.part) == old {
                    p.part = name.clone();
                }
            }
        }
        Some(name)
    }

    /// The substitutions recorded in the model (see [`crate::Substitute`]).
    pub fn substitutes(&self) -> Vec<crate::Substitute> {
        self.entries.iter().filter_map(|e| if let Entry::Raw(l) = e { crate::Substitute::parse(l) } else { None }).collect()
    }

    /// Records `subs` in the header of the main file, in the place of what was recorded. False when
    /// nothing changes.
    pub fn set_substitutes(&mut self, subs: &[crate::Substitute]) -> bool {
        if self.substitutes() == subs {
            return false;
        }
        self.entries.retain(|e| !matches!(e, Entry::Raw(l) if crate::Substitute::parse(l).is_some()));
        // after the comments at the head of the main file
        let word = |l: &str, w: &str| l.split_whitespace().nth(1) == Some(w);
        let mut at = 0;
        while let Some(Entry::Raw(l)) = self.entries.get(at) {
            if !l.trim_start().starts_with('0') || word(l, "STEP") || (at > 0 && word(l, "FILE")) {
                break;
            }
            at += 1;
        }
        for (i, s) in subs.iter().enumerate() {
            self.entries.insert(at + i, Entry::Raw(s.line()));
        }
        true
    }

    /// Adds sections (`0 FILE …` blocks) after those of the document: parts it brings with it.
    pub fn append_sections(&mut self, text: &str) {
        self.name_main_file();
        self.push_lines(strip_bom(text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sub_models_placed_nowhere_are_taken_out() {
        let text = "0 FILE main.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n0 FILE old.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE a.ldr\n0 !TESSERA MIRROR old.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3002.dat\n";
        let mut d = Document::from_text(text);
        assert_eq!(d.unused_files(), vec![1]);
        assert_eq!(d.remove_unused_files(), vec!["old.ldr".to_string()]);
        assert_eq!(d.file_names(), vec!["main.ldr".to_string(), "a.ldr".to_string()]);
        assert_eq!((d.parts_of(1).count(), d.mirror_source(1)), (1, None));
        assert!(d.remove_unused_files().is_empty());
        // one at a time: not one in use, nor one another sub-model holds
        let mut d = Document::from_text("0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE a.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 b.ldr\n0 FILE b.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3002.dat\n");
        assert_eq!((d.remove_unused_file(2), d.holder_of(2).as_deref()), (None, Some("a.ldr")));
        assert_eq!(d.remove_unused_file(0), None);
        assert_eq!(d.remove_unused_file(1).as_deref(), Some("a.ldr"));
        assert_eq!(d.remove_unused_file(1).as_deref(), Some("b.ldr"));
        assert_eq!(d.file_names(), vec!["main.ldr".to_string()]);
    }

    #[test]
    fn renames_a_sub_model_wherever_it_is_named() {
        assert!(Document::from_text("0 FILE main.ldr\n0 FILE 42863.dat\n").rename_file(1, "x").is_none());
        let mut d = Document::from_text("0 FILE main.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 groupe-1.ldr\n0 FILE groupe-1.ldr\n0 groupe-1.ldr\n0 Name: groupe-1.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n");
        assert_eq!(d.rename_file(1, "châssis").as_deref(), Some("châssis.ldr"));
        let text = d.to_text();
        assert!(!text.contains("groupe-1"), "{text}");
        assert!(text.contains("0 FILE châssis.ldr\n0 châssis.ldr\n0 Name: châssis.ldr"));
        assert_eq!(d.parts().next().unwrap().part, "châssis.ldr");
        assert!(d.rename_file(1, "main.ldr").is_none() && d.rename_file(1, " ").is_none() && d.rename_file(1, "a.dat").is_none());
    }

    #[test]
    fn the_main_file_can_be_renamed_when_it_names_itself() {
        let mut d = Document::from_text("0 FILE main.ldr\n0 main.ldr\n0 Name: main.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n0 FILE a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n");
        assert_eq!(d.rename_file(0, "42088-1 - Cherry Picker").as_deref(), Some("42088-1 - Cherry Picker.ldr"));
        assert_eq!(d.file_names()[0], "42088-1 - Cherry Picker.ldr");
        assert!(d.to_text().contains("0 Name: 42088-1 - Cherry Picker.ldr"));
        // a text that does not name its file has nothing to rename
        assert!(Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").rename_file(0, "x").is_none());
    }
}
