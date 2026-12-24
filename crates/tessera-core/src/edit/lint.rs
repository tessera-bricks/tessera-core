//! The checks of a document (the "debugger"): what is wrong in the lines of an LDraw file or an
//! MPD, and the fixes that are safe.

use super::{fit, technic, Document, Entry, PartInfo, Placed};
use crate::colors::{is_direct, INHERIT_COLOR, INHERIT_EDGE_COLOR};
use crate::math::{det, Mat};
use crate::parse::normalize_file_name;
use crate::text::{fmt_num, meta};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A fix that cannot lose anything.
#[derive(Debug, Clone, PartialEq)]
pub enum Fix {
    /// Writes `0 BFC INVERTNEXT` above the placement.
    InvertNext(u64),
    /// Takes out a line (an empty step).
    RemoveLine { file: usize, line: usize },
    /// Rounds the position of a placement to whole LDraw units.
    Snap(u64),
    /// Wipes the rounding noise of a placement (`1.0000001`, `-0.00002`, `19.998`): only values
    /// that sit a hair from a whole number, a zero or a one, so the part does not move.
    Clean(u64),
    /// Takes out a sub-model placed nowhere.
    RemoveFile(usize),
    /// Gives a placement the one colour its part officially exists in.
    SetColor(u64, i32),
    /// Moves a placement by this much (LDU, world axes): puts a part back on its studs.
    Nudge(u64, [f64; 3]),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub severity: Severity,
    /// A stable key for the kind of problem (`missing_ref`, `cycle`...): the panel translates it.
    pub code: &'static str,
    pub file: usize,
    pub line: Option<usize>,
    /// The part, file or text the problem is about.
    pub subject: String,
    pub fix: Option<Fix>,
    /// How much the fix would change, in LDU (`off_grid`: the distance the part moves when it is snapped).
    pub score: Option<f64>,
}

/// The size of a gap to the grid, from the distance (LDU) a part would move to be snapped.
pub fn gap_category(ldu: f64) -> &'static str {
    if ldu < 0.1 {
        "negligible"
    } else if ldu < 0.5 {
        "minor"
    } else if ldu < 2.0 {
        "visible"
    } else {
        "major"
    }
}

impl Issue {
    /// For `off_grid`: `negligible` (< 0.1 LDU, 0.04 mm), `minor` (< 0.5), `visible` (< 2) or `major` (the part
    /// is far from the grid: on purpose, or misplaced).
    pub fn category(&self) -> Option<&'static str> {
        self.score.filter(|_| ["off_grid", "overlap", "stud_offset", "not_seated", "floating", "hole_offset"].contains(&self.code)).map(gap_category)
    }
}

/// The colour codes a part officially exists in.
pub type OfficialColors<'a> = &'a dyn Fn(&str) -> Option<Vec<i32>>;

/// Of the given colour codes, the one closest to a colour.
pub type NearestColor<'a> = &'a dyn Fn(i32, &[i32]) -> Option<i32>;

/// The measurements of a part.
pub type PartInfoOf<'a> = &'a dyn Fn(&str) -> Option<PartInfo>;

/// The Technic connectors of a part.
pub type ConnectorsOf<'a> = &'a dyn Fn(&str) -> Option<Vec<crate::connect::Connector>>;

/// What the checks need to know from the library.
pub struct CheckEnv<'a> {
    /// Does this part or file exist in the library?
    pub part_exists: &'a dyn Fn(&str) -> bool,
    /// Is this colour code defined?
    pub color_known: &'a dyn Fn(i32) -> bool,
    /// The colours a part officially exists in (elements.csv); none: the check is off.
    pub official_colors: Option<OfficialColors<'a>>,
    /// Of these colours, the one closest to this colour (for the quick fix of an unofficial colour).
    pub nearest_color: Option<NearestColor<'a>>,
    /// The measurements of a part (box, studs, tubes): with them the parts are checked against each other
    /// (overlaps, studs that do not line up, a part resting off its studs, a part touching nothing).
    pub part_info: Option<PartInfoOf<'a>>,
    /// The Technic connectors of a part (holes, pins, axles): with them, pins and axles are checked against the holes they sit in.
    pub part_connectors: Option<ConnectorsOf<'a>>,
}

impl Document {
    /// Applies a fix of [`check`]. False when it no longer applies.
    pub fn apply_fix(&mut self, fix: &Fix) -> bool {
        match fix {
            Fix::InvertNext(id) => match self.entries.iter().position(|e| matches!(e, Entry::Part(p) if p.id == *id)) {
                Some(i) => {
                    self.entries.insert(i, Entry::Raw("0 BFC INVERTNEXT".into()));
                    true
                }
                None => false,
            },
            Fix::RemoveLine { file, line } => match self.entry_at(*file, *line) {
                Some(i) if matches!(&self.entries[i], Entry::Raw(_)) => {
                    self.entries.remove(i);
                    true
                }
                _ => false,
            },
            Fix::Snap(id) => match self.get(*id).map(|p| p.matrix) {
                Some(mut m) => {
                    for k in [3, 7, 11] {
                        m[k] = m[k].round();
                    }
                    self.set_matrix(*id, m)
                }
                None => false,
            },
            Fix::Nudge(id, d) => match self.get(*id).map(|p| p.matrix) {
                Some(mut m) => {
                    for (k, v) in [3, 7, 11].into_iter().zip(d) {
                        m[k] += v;
                    }
                    self.set_matrix(*id, m)
                }
                None => false,
            },
            Fix::Clean(id) => match self.get(*id).map(|p| p.matrix) {
                Some(m) => self.set_matrix(*id, cleaned(&m)),
                None => false,
            },
            Fix::RemoveFile(file) => !self.remove_files(&[*file]).is_empty(),
            Fix::SetColor(id, color) => self.set_color(*id, *color),
        }
    }
}

/// The matrix with its rounding noise wiped: a position within 0.005 LDU of a whole number, a
/// rotation term within 0.0005 of 0, 1 or -1. Nothing else moves.
fn cleaned(m: &Mat) -> Mat {
    let mut out = *m;
    for k in 0..12 {
        let tol = if matches!(k, 3 | 7 | 11) { 0.005 } else { 0.0005 };
        if (m[k] - m[k].round()).abs() <= tol {
            out[k] = m[k].round();
        }
    }
    out
}

/// True when [`cleaned`] would change a number the file writes differently.
fn has_noise(m: &Mat) -> bool {
    let c = cleaned(m);
    (0..12).any(|k| fmt_num(m[k], 4) != fmt_num(c[k], 4))
}

pub(super) fn off_grid(m: &Mat) -> bool {
    [3, 7, 11].iter().any(|&k| (m[k] - m[k].round()).abs() > 0.001)
}

/// A sub-model that is meant to bend or hang loose (a rope, a hose, a chain, a cable): its parts are not on the
/// grid and touch nothing, and that is the point. Marked with `0 !TESSERA FLEX`, or told by its name.
pub fn is_flex(name: &str, lines: &[crate::edit::LineView]) -> bool {
    let n = name.to_lowercase();
    ["rope", "hose", "chain", "cable", "string", "flex"].iter().any(|w| n.contains(w))
        || lines.iter().any(|l| l.text.split_whitespace().map(str::to_uppercase).collect::<Vec<_>>().join(" ").starts_with("0 !TESSERA FLEX"))
}

/// Looks the document over, every file of it. Errors first, then warnings, then infos; in each
/// kind in file order.
pub fn check(doc: &Document, env: &CheckEnv) -> Vec<Issue> {
    let names = doc.file_names();
    let keys = doc.file_keys();
    // by id once: [`Document::get`] reads the whole document
    let by_id: HashMap<u64, &Placed> = doc.entries.iter().filter_map(|e| if let Entry::Part(p) = e { Some((p.id, p)) } else { None }).collect();
    let mut out: Vec<Issue> = Vec::new();
    // the score of the next problem pushed (set just before it, taken by it)
    let next_score = std::cell::Cell::new(None);
    let mut push = |severity, code, file, line, subject: String, fix| out.push(Issue { severity, code, file, line, subject, fix, score: next_score.take() });
    for file in 0..doc.file_count() {
        if names[file].to_lowercase().ends_with(".dat") {
            continue;
        }
        let lines = doc.file_lines_of(file);
        let flex = is_flex(&names[file], &lines);
        let mut parts_in_step = 0usize;
        let mut invert_next = false;
        let mut floating: Vec<(u64, usize, String, f64)> = Vec::new();
        let mut off_grid_at: Vec<(u64, usize, &Placed)> = Vec::new();
        // the parts that are held by a neighbour (studs on the lattice, a shaft in its hole, a ball in its socket)
        let mut held: std::collections::HashSet<u64> = std::collections::HashSet::new();
        for lv in &lines {
            let text = lv.text.trim();
            if let Some(id) = lv.id {
                let Some(&p) = by_id.get(&id) else { continue };
                parts_in_step += 1;
                let known_file = keys.contains(&normalize_file_name(&p.part));
                if !known_file && !(env.part_exists)(&p.part) {
                    push(Severity::Error, "missing_ref", file, Some(lv.line), p.part.clone(), None);
                }
                if p.color >= 0 && !is_direct(p.color) && !(env.color_known)(p.color) {
                    push(Severity::Warning, "unknown_color", file, Some(lv.line), format!("{} ({})", p.part, p.color), None);
                }
                // a colour the part was never made in (colours inherited from the parent are fine)
                if let (Some(official), true) = (env.official_colors, p.color != INHERIT_COLOR && p.color != INHERIT_EDGE_COLOR && (known_file || (env.part_exists)(&p.part))) {
                    if let Some(list) = official(&p.part).filter(|l| !l.is_empty() && !l.contains(&p.color)) {
                        let nearest = if list.len() == 1 { Some(list[0]) } else { env.nearest_color.and_then(|f| f(p.color, &list)) };
                        let fix = nearest.map(|c| Fix::SetColor(id, c));
                        push(Severity::Warning, "color_not_official", file, Some(lv.line), format!("{} ({})", p.part, p.color), fix);
                    }
                }
                let d = det(&p.matrix);
                if d.abs() < 1e-6 {
                    push(Severity::Warning, "degenerate", file, Some(lv.line), p.part.clone(), None);
                } else if d < 0.0 && !invert_next {
                    push(Severity::Warning, "mirror_no_bfc", file, Some(lv.line), p.part.clone(), Some(Fix::InvertNext(id)));
                }
                if has_noise(&p.matrix) {
                    push(Severity::Info, "rounding_noise", file, Some(lv.line), p.part.clone(), Some(Fix::Clean(id)));
                } else if !flex && off_grid(&p.matrix) {
                    // kept aside: a part held by its neighbours is not a fault, see below
                    off_grid_at.push((id, lv.line, p));
                }
                invert_next = false;
            } else if text.split_whitespace().next() == Some("1") {
                push(Severity::Error, "bad_line", file, Some(lv.line), text.chars().take(60).collect(), None);
            } else if meta(text, "BFC").is_some_and(|r| r.starts_with("INVERTNEXT")) {
                invert_next = true;
            } else if meta(text, "STEP").is_some() {
                if parts_in_step == 0 {
                    push(Severity::Warning, "empty_step", file, Some(lv.line), String::new(), Some(Fix::RemoveLine { file, line: lv.line }));
                }
                parts_in_step = 0;
            }
        }
        // the library parts of the file, for the checks of one against another
        let placed: Vec<&Placed> = lines
            .iter()
            .filter_map(|lv| by_id.get(&lv.id?).copied())
            .filter(|p| p.part.to_lowercase().ends_with(".dat") && doc.section_of(&p.part).is_none())
            .collect();
        let line_of: HashMap<u64, usize> = lines.iter().filter_map(|lv| Some((lv.id?, lv.line))).collect();
        // the parts against each other
        if let Some(info_of) = env.part_info.filter(|_| !flex) {
            let mut infos: HashMap<String, Option<PartInfo>> = HashMap::new();
            for p in &placed {
                infos.entry(normalize_file_name(&p.part)).or_insert_with(|| info_of(&p.part));
            }
            let items: Vec<fit::Item> = placed
                .iter()
                .filter_map(|p| Some(fit::Item { id: p.id, line: line_of[&p.id], part: &p.part, matrix: p.matrix, info: infos.get(&normalize_file_name(&p.part))?.as_ref()? }))
                .collect();
            let (found, joined) = fit::analyse(&items);
            held.extend(joined);
            for f in found {
                let me = by_id.get(&f.id).map_or("", |p| &p.part);
                let (severity, code) = match f.kind {
                    fit::Kind::Overlap => (Severity::Info, "overlap"),
                    // only a stud off the grid is a sure sign; the others are hints a box cannot always settle
                    fit::Kind::StudOffset => (Severity::Warning, "stud_offset"),
                    fit::Kind::NotSeated => (Severity::Info, "not_seated"),
                    fit::Kind::Floating => (Severity::Info, "floating"),
                };
                let subject = match f.other {
                    Some(o) => format!("{me} ↔ {}", items[o].part),
                    None => me.to_string(),
                };
                // a part that touches nothing in the boxes may still be held by a joint: decided below
                if f.kind == fit::Kind::Floating {
                    floating.push((f.id, f.line, subject, f.score));
                    continue;
                }
                next_score.set(Some(f.score));
                push(severity, code, file, Some(f.line), subject, f.nudge.map(|d| Fix::Nudge(f.id, d)));
            }
        }
        // pins and axles in their holes
        if let Some(conn_of) = env.part_connectors.filter(|_| !flex) {
            let mut known: HashMap<String, Vec<crate::connect::Connector>> = HashMap::new();
            for p in &placed {
                known.entry(normalize_file_name(&p.part)).or_insert_with(|| conn_of(&p.part).unwrap_or_default());
            }
            let items: Vec<technic::Item> = placed
                .iter()
                .map(|p| technic::Item { id: p.id, line: line_of[&p.id], part: &p.part, matrix: p.matrix, connectors: &known[&normalize_file_name(&p.part)] })
                .filter(|it| !it.connectors.is_empty())
                .collect();
            held.extend(technic::connected(&items));
            for f in technic::check(&items) {
                let me = by_id.get(&f.id).map_or("", |p| &p.part);
                // a pin in a cross hole is a sure fault; a turned axle or an offset shaft are hints (off-centre holes, joiners)
                let (severity, code, fix) = match f.kind {
                    technic::Kind::PinInCross => (Severity::Warning, "pin_in_cross", None),
                    technic::Kind::AxleTurned => (Severity::Info, "axle_turned", None),
                    technic::Kind::ShaftsOverlap => (Severity::Warning, "shafts_overlap", None),
                    technic::Kind::HoleOffset => (Severity::Info, "hole_offset", f.nudge.map(|d| Fix::Nudge(f.id, d))),
                };
                next_score.set(Some(f.score));
                push(severity, code, file, Some(f.line), format!("{me} ↔ {}", items[f.other].part), fix);
            }
        }
        for (id, line, subject, score) in floating {
            if !held.contains(&id) {
                next_score.set(Some(score));
                push(Severity::Info, "floating", file, Some(line), subject, None);
            }
        }
        // off the grid matters only for a part nothing holds: a connected part may sit between two studs
        for (id, line, p) in off_grid_at {
            if held.contains(&id) {
                continue;
            }
            let at = [p.matrix[3], p.matrix[7], p.matrix[11]].map(|v| fmt_num(v, 4)).join(" ");
            let moved = [3, 7, 11].iter().map(|&k| (p.matrix[k] - p.matrix[k].round()).powi(2)).sum::<f64>().sqrt();
            // far from the grid: not a rounding slip any more
            let severity = if gap_category(moved) == "major" { Severity::Warning } else { Severity::Info };
            next_score.set(Some(moved));
            push(severity, "off_grid", file, Some(line), format!("{} ({at})", p.part), Some(Fix::Snap(id)));
        }
        // the header
        let h = doc.header(file);
        let mut lacks = Vec::new();
        if h.description.is_empty() {
            lacks.push("description");
        }
        if h.author.is_empty() {
            lacks.push("Author");
        }
        if h.license.is_empty() {
            lacks.push("!LICENSE");
        }
        if !lacks.is_empty() {
            push(Severity::Info, "header_incomplete", file, None, lacks.join(", "), None);
        }
        if !names[file].is_empty() && !h.name.is_empty() && normalize_file_name(&h.name) != keys[file] {
            push(Severity::Info, "name_differs", file, None, format!("{} ≠ {}", h.name, names[file]), None);
        }
    }
    // cycles
    for (file, cycle) in cycles(doc) {
        push(Severity::Error, "cycle", file, None, cycle, None);
    }
    // sub-models placed nowhere
    for file in doc.unused_files() {
        if !names[file].to_lowercase().ends_with(".dat") && file != 0 {
            push(Severity::Warning, "unplaced", file, None, names[file].clone(), Some(Fix::RemoveFile(file)));
        }
    }
    out.sort_by_key(|i| (i.severity, i.file, i.line.unwrap_or(0)));
    out
}

/// The files that end up holding themselves: `(a file of the loop, "a → b → a")`, once per loop.
fn cycles(doc: &Document) -> Vec<(usize, String)> {
    use crate::limits::MAX_DEPTH;
    struct Search {
        children: Vec<Vec<usize>>,
        done: Vec<bool>,
        path: Vec<usize>,
        /// Each loop once: its files sorted, to recognise it, and in the order walked.
        loops: Vec<(Vec<usize>, Vec<usize>)>,
    }
    impl Search {
        fn walk(&mut self, file: usize) {
            if let Some(at) = self.path.iter().position(|&p| p == file) {
                let mut walked = self.path[at..].to_vec();
                let mut members = walked.clone();
                members.sort_unstable();
                if !self.loops.iter().any(|l| l.0 == members) {
                    walked.push(file);
                    self.loops.push((members, walked));
                }
                return;
            }
            if self.done[file] || self.path.len() >= MAX_DEPTH {
                return;
            }
            self.path.push(file);
            for child in self.children[file].clone() {
                self.walk(child);
            }
            self.path.pop();
            self.done[file] = true;
        }
    }
    let children: Vec<Vec<usize>> = (0..doc.file_count()).map(|f| doc.parts_of(f).filter_map(|p| doc.section_of(&p.part)).collect()).collect();
    let count = children.len();
    let mut search = Search { children, done: vec![false; count], path: Vec::new(), loops: Vec::new() };
    (0..count).for_each(|f| search.walk(f));
    let names = doc.file_names();
    search.loops.into_iter().map(|(_, walked)| (walked[0], walked.iter().map(|&i| names[i].as_str()).collect::<Vec<_>>().join(" → "))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> CheckEnv<'static> {
        CheckEnv { part_exists: &|n| n != "nope.dat", color_known: &|c| c < 500, official_colors: None, nearest_color: None, part_info: None, part_connectors: None }
    }

    #[test]
    fn an_empty_document_can_be_looked_over() {
        let doc = Document::from_text("");
        assert!(check(&doc, &env()).iter().all(|i| i.severity != Severity::Error));
        assert_eq!(doc.header(0).description, "");
    }

    #[test]
    fn a_flex_sub_model_is_not_held_to_the_grid() {
        let part = "1 4 10.3 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
        let off = |text: &str| check(&Document::from_text(text), &env()).iter().filter(|i| i.code == "off_grid").count();
        assert_eq!(off(&format!("0 FILE a.ldr\n{part}")), 1);
        assert_eq!(off(&format!("0 FILE ropeLQ-1.ldr\n{part}")), 0, "a rope, by its name");
        assert_eq!(off(&format!("0 FILE a.ldr\n0 !TESSERA FLEX\n{part}")), 0, "marked");
    }

    #[test]
    fn an_off_grid_part_gets_a_score_and_a_category() {
        assert_eq!(gap_category(0.04), "negligible");
        assert_eq!(gap_category(0.3), "minor");
        assert_eq!(gap_category(1.2), "visible");
        assert_eq!(gap_category(7.0), "major");
        let doc = Document::from_text("0 Model\n1 4 10.3 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 4 10.5 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n");
        let issues = check(&doc, &env());
        let mut off: Vec<&Issue> = issues.iter().filter(|i| i.code == "off_grid").collect();
        off.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap());
        assert_eq!(off.len(), 2);
        assert!((off[0].score.unwrap() - 0.3).abs() < 1e-4, "{:?}", off[0].score);
        assert_eq!(off[0].category(), Some("minor"));
    }

    #[test]
    fn a_colour_the_part_never_came_in_is_flagged_and_mended_when_there_is_one_choice() {
        let mut d = Document::from_text("0 FILE a.ldr\n0 My model\n0 Name: a.ldr\n0 Author: Me\n0 !LICENSE Free\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 973pr1.dat\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 973pr1.dat\n");
        let official = |p: &str| match p { "973pr1.dat" => Some(vec![15]), "3001.dat" => Some(vec![1, 4, 15]), _ => None };
        let env = CheckEnv { part_exists: &|_| true, color_known: &|_| true, official_colors: Some(&official), nearest_color: Some(&|_, l| l.first().copied()), part_info: None, part_connectors: None };
        let issues = check(&d, &env);
        let bad: Vec<_> = issues.iter().filter(|i| i.code == "color_not_official").collect();
        assert_eq!(bad.len(), 1, "only the printed part in red; 3001 comes in red, 16 is inherited");
        let fix = bad[0].fix.clone().expect("one official colour: a fix");
        assert!(d.apply_fix(&fix));
        assert!(!check(&d, &env).iter().any(|i| i.code == "color_not_official"));
    }

    #[test]
    fn rounding_noise_is_wiped_and_nothing_else_moves() {
        let text = "0 FILE a.ldr\n1 4 19.998 -8.4 0.0003 1.0001 0 0 0 0.9999 0.0002 0 -0.0002 1 3001.dat\n1 4 0 -86.68 455 1 0 0 0 0.9397 0.342 0 -0.342 0.9397 3001.dat\n";
        let mut d = Document::from_text(text);
        let issues = check(&d, &env());
        let noisy: Vec<_> = issues.iter().filter(|i| i.code == "rounding_noise").collect();
        assert_eq!(noisy.len(), 1, "{issues:?}");
        assert!(d.apply_fix(noisy[0].fix.as_ref().unwrap()));
        let out = d.to_text();
        assert!(out.contains("1 4 20 -8.4 0 1 0 0 0 1 0 0 0 1 3001.dat"), "{out}");
        assert!(out.contains("1 4 0 -86.68 455 1 0 0 0 0.9397 0.342"), "{out}");
        assert!(!check(&d, &env()).iter().any(|i| i.code == "rounding_noise"));
    }

    #[test]
    fn the_checks_find_what_is_wrong_and_the_fixes_work() {
        let text = "0 FILE main.ldr\n0 Main\n0 Name: main.ldr\n0 Author: Me\n0 !LICENSE Free\n1 4 0 -8.4 0 -1 0 0 0 1 0 0 0 1 3001.dat\n1 9999 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 nope.dat\n0 STEP\n0 STEP\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n0 FILE a.ldr\n0 A\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 main.ldr\n0 FILE lost.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
        let mut d = Document::from_text(text);
        let issues = check(&d, &env());
        let codes: Vec<&str> = issues.iter().map(|i| i.code).collect();
        for c in ["missing_ref", "cycle", "unknown_color", "mirror_no_bfc", "empty_step", "off_grid", "unplaced", "header_incomplete"] {
            assert!(codes.contains(&c), "{c} in {codes:?}");
        }
        assert_eq!(issues[0].severity, Severity::Error);
        let fix = issues.iter().find(|i| i.code == "mirror_no_bfc").unwrap().fix.clone().unwrap();
        assert!(d.apply_fix(&fix));
        assert!(d.to_text().contains("0 BFC INVERTNEXT\n1 4 0 -8.4 0 -1"));
        let fix = issues.iter().find(|i| i.code == "off_grid").unwrap().fix.clone().unwrap();
        assert!(d.apply_fix(&fix));
        assert!(!check(&d, &env()).iter().any(|i| i.code == "mirror_no_bfc" || i.code == "off_grid"));
        let fix = issues.iter().find(|i| i.code == "empty_step").unwrap().fix.clone().unwrap();
        assert!(d.apply_fix(&fix));
        assert!(!check(&d, &env()).iter().any(|i| i.code == "empty_step"));
    }
}
