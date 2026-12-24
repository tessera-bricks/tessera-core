//! The header of a file (author, description, licence...) and its lines, one by one.

use super::{Document, Entry, Placed};
use crate::parse::{parse_placement, placement_line};
use crate::text::meta;

/// The meta lines at the top of a file, read into fields. What is not known stays in `other`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    pub description: String,
    pub name: String,
    pub author: String,
    /// `!LDRAW_ORG` (`Model`, `Part UPDATE 2020-01`...), without the keyword.
    pub org: String,
    pub license: String,
    pub category: String,
    pub keywords: String,
    pub help: Vec<String>,
    /// `(date, author, text)`.
    pub history: Vec<(String, String, String)>,
    /// Any other line of the header (BFC, `!TESSERA`...), kept as it is and written last.
    pub other: Vec<String>,
}

impl Header {
    /// Writes the fields that are empty here and that `from` has: author, type, licence, category
    /// and keywords. A field already written is never replaced; description, name, help and history
    /// belong to their file. True when something was written.
    pub fn fill_from(&mut self, from: &Header) -> bool {
        let mut changed = false;
        for (to, v) in [
            (&mut self.author, &from.author),
            (&mut self.org, &from.org),
            (&mut self.license, &from.license),
            (&mut self.category, &from.category),
            (&mut self.keywords, &from.keywords),
        ] {
            if to.is_empty() && !v.is_empty() {
                to.clone_from(v);
                changed = true;
            }
        }
        changed
    }
}

/// One line of a file, for showing it.
#[derive(Debug, Clone, PartialEq)]
pub struct LineView {
    /// 1-based, within the file (the `0 FILE` line is line 1).
    pub line: usize,
    pub text: String,
    /// The id of the placement, when the line is one.
    pub id: Option<u64>,
}

impl Document {
    /// The entries of file `file` that make its header: after `0 FILE`, up to the first placement,
    /// step or line that is not a comment.
    fn header_range(&self, file: usize) -> Option<(usize, usize)> {
        let (start, end) = self.range_of(file)?;
        let mut from = start;
        // an empty document (a new model) has no entry at all
        if matches!(self.entries.get(start), Some(Entry::Raw(l)) if meta(l, "FILE").is_some()) {
            from += 1;
        }
        let mut to = from;
        while to < end {
            match &self.entries[to] {
                Entry::Raw(l) if l.trim_start().starts_with('0') && meta(l, "STEP").is_none() && meta(l, "FILE").is_none() && meta(l, "!DATA").is_none() => to += 1,
                _ => break,
            }
        }
        Some((from, to))
    }

    /// The header of file `file`.
    pub fn header(&self, file: usize) -> Header {
        let mut h = Header::default();
        let Some((from, to)) = self.header_range(file) else { return h };
        let mut first = true;
        let mut last_continued: Option<&'static str> = None;
        for e in &self.entries[from..to] {
            let Entry::Raw(l) = e else { continue };
            let text = l.trim();
            let cont = last_continued.take();
            if let Some(v) = meta(text, "Name:") {
                h.name = v.into();
            } else if let Some(v) = meta(text, "Author:") {
                h.author = v.into();
            } else if let Some(v) = meta(text, "!LDRAW_ORG") {
                h.org = v.into();
            } else if let Some(v) = meta(text, "!LICENSE") {
                h.license = v.into();
            } else if let Some(v) = meta(text, "!CATEGORY") {
                h.category = v.into();
            } else if let Some(v) = meta(text, "!KEYWORDS") {
                h.keywords = v.into();
                last_continued = Some("keywords");
            } else if let Some(v) = meta(text, "!HELP") {
                h.help.push(v.into());
            } else if let Some(v) = meta(text, "!HISTORY") {
                let mut it = v.splitn(3, char::is_whitespace);
                let date = it.next().unwrap_or("").to_string();
                let rest = it.collect::<Vec<_>>().join(" ");
                let (who, what) = match rest.trim_start().strip_prefix('[').and_then(|r| r.split_once(']')) {
                    Some((w, t)) => (w.to_string(), t.trim().to_string()),
                    None => (String::new(), rest.trim().to_string()),
                };
                h.history.push((date, who, what));
            } else if cont == Some("keywords") && text.starts_with("0 //") {
                h.keywords.push(' ');
                h.keywords.push_str(text.trim_start_matches("0 //").trim());
                last_continued = Some("keywords");
            } else if first && meta(text, "BFC").is_none() && !text.starts_with("0 !") && !text.starts_with("0 //") && text != "0" {
                h.description = text.trim_start_matches('0').trim().to_string();
            } else if !text.is_empty() && text != "0" {
                h.other.push(text.to_string());
            }
            first = false;
        }
        h
    }

    /// The lines [`Document::set_header`] writes for `h`, in the order LDraw files use.
    pub fn header_lines(h: &Header) -> Vec<String> {
        let mut out = Vec::new();
        if !h.description.is_empty() {
            out.push(format!("0 {}", h.description));
        }
        for (key, v) in [("Name:", &h.name), ("Author:", &h.author), ("!LDRAW_ORG", &h.org), ("!LICENSE", &h.license)] {
            if !v.is_empty() {
                out.push(format!("0 {key} {v}"));
            }
        }
        out.extend(h.help.iter().map(|l| format!("0 !HELP {l}")));
        for (key, v) in [("!CATEGORY", &h.category), ("!KEYWORDS", &h.keywords)] {
            if !v.is_empty() {
                out.push(format!("0 {key} {v}"));
            }
        }
        for (d, w, t) in &h.history {
            let who = if w.is_empty() { String::new() } else { format!("[{w}] ") };
            out.push(format!("0 !HISTORY {d} {who}{t}").trim_end().to_string());
        }
        out.extend(h.other.iter().cloned());
        out
    }

    /// Replaces the header of file `file` by `h`. The lines that belong to nothing known are kept
    /// (`h.other`). False when there is no such file.
    pub fn set_header(&mut self, file: usize, h: &Header) -> bool {
        let Some((from, to)) = self.header_range(file) else { return false };
        let lines: Vec<Entry> = Self::header_lines(h).into_iter().map(Entry::Raw).collect();
        self.entries.splice(from..to, lines);
        true
    }

    /// The files that are models, with their header: all of them but the embedded parts (`.dat`).
    pub fn model_headers(&self) -> Vec<(usize, Header)> {
        let names = self.file_names();
        (0..self.file_count())
            .filter(|&f| !names.get(f).is_some_and(|n| n.to_ascii_lowercase().ends_with(".dat")))
            .map(|f| (f, self.header(f)))
            .collect()
    }

    /// [`Header::fill_from`] on every model file; embedded parts keep their own header.
    /// Returns the files that changed.
    pub fn fill_headers(&mut self, from: &Header) -> Vec<usize> {
        let mut changed = Vec::new();
        for (file, mut h) in self.model_headers() {
            // a file with nothing to fill is not rewritten
            if h.fill_from(from) && self.set_header(file, &h) {
                changed.push(file);
            }
        }
        changed
    }

    /// The lines of file `file`, as text, numbered (1 = its first line).
    pub fn file_lines_of(&self, file: usize) -> Vec<LineView> {
        let Some((start, end)) = self.range_of(file) else { return Vec::new() };
        self.entries[start..end]
            .iter()
            .enumerate()
            .map(|(i, e)| match e {
                Entry::Raw(l) => LineView { line: i + 1, text: l.clone(), id: None },
                Entry::Part(p) => LineView { line: i + 1, text: self.line_text(p), id: Some(p.id) },
            })
            .collect()
    }

    fn line_text(&self, p: &Placed) -> String {
        match self.originals.get(&p.id) {
            Some((was, line)) if was == p => line.clone(),
            _ => placement_line(p.color, &p.matrix, &p.part),
        }
    }

    /// Where, in the entries, line `line` of file `file` is.
    pub(super) fn entry_at(&self, file: usize, line: usize) -> Option<usize> {
        let (start, end) = self.range_of(file)?;
        (line >= 1 && start + line - 1 < end).then(|| start + line - 1)
    }

    /// Takes out line `line` (1-based, as in [`Document::file_lines_of`]) of file `file` and returns
    /// its text. The `0 FILE` line stays (taking it out would join two files).
    pub fn delete_line(&mut self, file: usize, line: usize) -> Option<String> {
        let i = self.entry_at(file, line)?;
        if matches!(&self.entries[i], Entry::Raw(l) if meta(l, "FILE").is_some()) {
            return None;
        }
        let text = match &self.entries[i] {
            Entry::Raw(l) => l.clone(),
            Entry::Part(p) => self.line_text(p),
        };
        self.entries.remove(i);
        Some(text)
    }

    /// Puts `text` back as line `at` (0-based, among the lines of file `file`; past the end is the
    /// end). A part line becomes a part again, with a new id. False when there is no such file.
    pub fn insert_line(&mut self, file: usize, at: usize, text: &str) -> bool {
        let Some((start, end)) = self.range_of(file) else { return false };
        let at = (start + at).min(end);
        let entry = match parse_placement(text) {
            Some((color, matrix, part)) => {
                let id = self.next_id;
                self.next_id += 1;
                Entry::Part(Placed { id, part, color, matrix })
            }
            None => Entry::Raw(text.to_string()),
        };
        self.entries.insert(at, entry);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_read_and_written_back() {
        let text = "0 FILE a.ldr\n0 My model\n0 Name: a.ldr\n0 Author: Me\n0 !LICENSE Free\n0 !KEYWORDS x, y\n0 // z\n0 !HISTORY 2026-01-01 [Me] first\n0 BFC CERTIFY CCW\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
        let mut d = Document::from_text(text);
        let mut h = d.header(0);
        assert_eq!((h.description.as_str(), h.author.as_str(), h.keywords.as_str()), ("My model", "Me", "x, y z"));
        assert_eq!(h.history, vec![("2026-01-01".into(), "Me".into(), "first".into())]);
        assert_eq!(h.other, vec!["0 BFC CERTIFY CCW".to_string()]);
        h.author = "You".into();
        assert!(d.set_header(0, &h));
        let out = d.to_text();
        assert!(out.contains("0 Author: You") && out.contains("0 BFC CERTIFY CCW") && out.contains("3001.dat"));
        assert!(out.starts_with("0 FILE a.ldr\n0 My model\n"));
        assert_eq!(d.parts_of(0).count(), 1);
    }

    #[test]
    fn only_the_empty_fields_of_model_files_are_filled() {
        let text = "0 FILE main.ldr\n0 Main\n0 Author: Me\n0 !LICENSE Free\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n0 FILE a.ldr\n0 A\n0 Author: Other\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 p.dat\n0 FILE p.dat\n0 P\n";
        let mut d = Document::from_text(text);
        let from = d.header(0);
        assert_eq!(d.fill_headers(&from), vec![1]);
        let a = d.header(1);
        assert_eq!((a.description.as_str(), a.author.as_str(), a.license.as_str()), ("A", "Other", "Free"));
        assert!(d.header(2).license.is_empty());
        assert!(d.fill_headers(&from).is_empty());
    }

    #[test]
    fn a_deleted_line_goes_back_where_it_was() {
        let text = "0 FILE a.ldr\n0 A\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 1 20 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
        let mut d = Document::from_text(text);
        assert!(d.delete_line(0, 1).is_none(), "the FILE line stays");
        let line = d.delete_line(0, 3).unwrap();
        assert_eq!(d.parts_of(0).count(), 1);
        assert!(d.insert_line(0, 2, &line));
        assert_eq!(d.to_text(), text);
        assert_eq!(d.parts_of(0).count(), 2);
    }
}
