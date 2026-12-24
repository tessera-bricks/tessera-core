//! Part editing: an LDraw part file (`.dat`) as a list of lines where the geometry lines
//! (types 1-5) are editable. Every other line (header, `!LDRAW_ORG`, BFC, comments) is kept
//! verbatim, so opening and saving a part does not rewrite it.
//!
//! Derived from the public LDraw file format spec only: line types 1 (sub-file), 2 (line),
//! 3 (triangle), 4 (quad), 5 (conditional line, two end points then two control points).
//! Units are LDU, f64 like the rest of tessera-core.

use crate::transform::{rotate, Axis, Frame, Pivot};
use crate::colors::{format_color, parse_color};
use crate::history::History;
use crate::math::{apply, cross, dot, norm, sub, Mat};
use crate::parse::{parse_placement, placement_line};
use crate::text::{fmt_num, is_meta, line_ending, meta, strip_bom};

pub mod adjacency;
pub mod bfc;
pub mod drag;
pub mod edit;
mod groups;
pub use groups::Group;
mod overlap;
pub use overlap::{overlaps, Overlap};
pub mod ops;
pub mod select;

pub use edit::{Applied, Change, Edit};

pub type P3 = [f64; 3];

/// One geometry line of a part.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    Ref { color: i32, matrix: Mat, file: String },
    Line { color: i32, p: [P3; 2] },
    Tri { color: i32, p: [P3; 3] },
    Quad { color: i32, p: [P3; 4] },
    /// End points `p[0..2]`, control points `p[2..4]`.
    Cond { color: i32, p: [P3; 4] },
}

impl Prim {
    pub fn color(&self) -> i32 {
        match self {
            Prim::Ref { color, .. } | Prim::Line { color, .. } | Prim::Tri { color, .. } | Prim::Quad { color, .. } | Prim::Cond { color, .. } => *color,
        }
    }

    fn color_mut(&mut self) -> &mut i32 {
        match self {
            Prim::Ref { color, .. } | Prim::Line { color, .. } | Prim::Tri { color, .. } | Prim::Quad { color, .. } | Prim::Cond { color, .. } => color,
        }
    }

    /// The points a user can grab. A sub-file reference has one: its origin.
    pub fn points(&self) -> Vec<P3> {
        match self {
            Prim::Ref { matrix, .. } => vec![[matrix[3], matrix[7], matrix[11]]],
            Prim::Line { p, .. } => p.to_vec(),
            Prim::Tri { p, .. } => p.to_vec(),
            Prim::Quad { p, .. } | Prim::Cond { p, .. } => p.to_vec(),
        }
    }

    pub fn points_mut(&mut self) -> Vec<&mut P3> {
        match self {
            Prim::Ref { .. } => Vec::new(),
            Prim::Line { p, .. } => p.iter_mut().collect(),
            Prim::Tri { p, .. } => p.iter_mut().collect(),
            Prim::Quad { p, .. } | Prim::Cond { p, .. } => p.iter_mut().collect(),
        }
    }

    pub fn type_code(&self) -> u8 {
        match self {
            Prim::Ref { .. } => 1,
            Prim::Line { .. } => 2,
            Prim::Tri { .. } => 3,
            Prim::Quad { .. } => 4,
            Prim::Cond { .. } => 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Raw(String),
    /// A geometry line. The text it was read from is kept until the line is changed, so an
    /// untouched line is written back exactly (`0.7071068` is not shortened to `0.7071`).
    Prim(u64, Prim, Option<String>),
}

/// What is wrong with a geometry line. Front ends translate it through [`IssueKind::code`];
/// `Display` is the English text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
    ZeroLengthLine,
    ZeroLengthConditional,
    DegenerateTriangle,
    DegenerateQuad,
    QuadConcave,
    QuadNotPlanar,
    RefWithoutName,
    /// Three corners almost in a line: a sliver with next to no area.
    CollinearCorners,
    /// A surface in the colour reserved to edges.
    SurfaceEdgeColour,
    /// A conditional line whose two control points are one: it is never drawn.
    SameControlPoints,
    /// A sub-file flattened by its matrix.
    FlatMatrix,
    MissingFile,
    /// A sub-file the library has renamed (`0 ~Moved to`).
    MovedFile,
    RecursiveFile,
}

impl IssueKind {
    /// Wrong, as opposed to worth a look.
    pub fn is_error(self) -> bool {
        !matches!(self, IssueKind::SameControlPoints | IssueKind::MovedFile)
    }

    /// Stable key for translation catalogs, e.g. `issue.quad_concave`.
    pub fn code(self) -> &'static str {
        match self {
            IssueKind::ZeroLengthLine => "issue.zero_length_line",
            IssueKind::ZeroLengthConditional => "issue.zero_length_conditional",
            IssueKind::DegenerateTriangle => "issue.degenerate_triangle",
            IssueKind::DegenerateQuad => "issue.degenerate_quad",
            IssueKind::QuadConcave => "issue.quad_concave",
            IssueKind::QuadNotPlanar => "issue.quad_not_planar",
            IssueKind::RefWithoutName => "issue.ref_without_name",
            IssueKind::CollinearCorners => "issue.collinear_corners",
            IssueKind::SurfaceEdgeColour => "issue.surface_edge_colour",
            IssueKind::SameControlPoints => "issue.same_control_points",
            IssueKind::FlatMatrix => "issue.flat_matrix",
            IssueKind::MissingFile => "issue.missing_file",
            IssueKind::MovedFile => "issue.moved_file",
            IssueKind::RecursiveFile => "issue.recursive_file",
        }
    }
}

impl std::fmt::Display for IssueKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            IssueKind::ZeroLengthLine => "zero-length line",
            IssueKind::ZeroLengthConditional => "zero-length conditional line",
            IssueKind::DegenerateTriangle => "degenerate triangle (zero area)",
            IssueKind::DegenerateQuad => "degenerate quad (zero area)",
            IssueKind::QuadConcave => "quad is concave or self-intersecting (split it into triangles)",
            IssueKind::QuadNotPlanar => "quad is not planar (split it into triangles)",
            IssueKind::RefWithoutName => "sub-file without a name",
            IssueKind::CollinearCorners => "three corners almost in a line",
            IssueKind::SurfaceEdgeColour => "a surface in the edge colour (24)",
            IssueKind::SameControlPoints => "conditional line with identical control points",
            IssueKind::FlatMatrix => "sub-file flattened by its matrix",
            IssueKind::MissingFile => "sub-file not found",
            IssueKind::MovedFile => "sub-file renamed by the library (~Moved to)",
            IssueKind::RecursiveFile => "the part refers to itself",
        })
    }
}

/// What the library knows of a sub-file name, for [`PartDoc::check_references`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Found,
    Moved,
    Missing,
}

/// A problem found by [`PartDoc::validate`]. `prim` is the id of the offending line.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub prim: u64,
    pub kind: IssueKind,
    /// The English text of `kind`.
    pub message: String,
}

/// What is missing or wrong in the header, see [`PartDoc::validate_header`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderIssue {
    NoDescription,
    MissingName,
    NameMismatch { name: String, file: String },
    MissingAuthor,
    MissingOrg,
    MissingLicense,
}

impl HeaderIssue {
    /// Stable key for translation catalogs, e.g. `header_issue.missing_name`.
    pub fn code(&self) -> &'static str {
        match self {
            HeaderIssue::NoDescription => "header_issue.no_description",
            HeaderIssue::MissingName => "header_issue.missing_name",
            HeaderIssue::NameMismatch { .. } => "header_issue.name_mismatch",
            HeaderIssue::MissingAuthor => "header_issue.missing_author",
            HeaderIssue::MissingOrg => "header_issue.missing_org",
            HeaderIssue::MissingLicense => "header_issue.missing_license",
        }
    }

    /// Values for the `{0}`, `{1}` placeholders of the translated text.
    pub fn args(&self) -> Vec<String> {
        match self {
            HeaderIssue::NameMismatch { name, file } => vec![name.clone(), file.clone()],
            _ => Vec::new(),
        }
    }
}

impl std::fmt::Display for HeaderIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeaderIssue::NoDescription => f.write_str("no description (the first line should be `0 <description>`)"),
            HeaderIssue::MissingName => f.write_str("missing `0 Name:` line"),
            HeaderIssue::NameMismatch { name, file } => write!(f, "Name: `{name}` differs from the file name `{file}`"),
            HeaderIssue::MissingAuthor => f.write_str("missing `Author:` line"),
            HeaderIssue::MissingOrg => f.write_str("missing `!LDRAW_ORG` line"),
            HeaderIssue::MissingLicense => f.write_str("missing `!LICENSE` line"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartDoc {
    entries: Vec<Entry>,
    next_id: u64,
    /// The text read ended its lines with CRLF, so does the text written.
    crlf: bool,
}

/// Is this text a model made of several files (`0 FILE name` sections, an MPD) rather than one
/// part? The part editor shows such a file but does not edit it.
pub fn is_model_text(text: &str) -> bool {
    strip_bom(text).lines().any(|l| is_meta(l, "FILE"))
}

/// Header lines [`PartDoc::set_header`] knows, in the order they customarily appear (after the
/// description).
pub const HEADER_KEYS: [&str; 6] = ["Name:", "Author:", "!LDRAW_ORG", "!LICENSE", "!CATEGORY", "!KEYWORDS"];

/// What the header holds besides the fields of the form: the lines of help and history, and any other comment
/// (without their leading `0 `), those before the first geometry line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeaderExtras {
    pub help: Vec<String>,
    pub history: Vec<String>,
    pub other: Vec<String>,
}

/// Is this line a title (`0 Plate 1 x 1`) rather than a header meta, a `0 !...` command, a
/// `0 BFC`/`STEP`/`FILE` line or a `0 //` comment?
fn is_title(line: &str) -> bool {
    let Some(rest) = line.trim().strip_prefix('0').map(str::trim) else { return false };
    let first = rest.split_whitespace().next().unwrap_or("");
    !first.is_empty()
        && !first.starts_with('!')
        && !first.starts_with("//")
        && !matches!(first, "BFC" | "STEP" | "FILE" | "NOFILE" | "SAVE" | "CLEAR" | "PAUSE" | "WRITE" | "PRINT")
        && !HEADER_KEYS.iter().any(|k| meta(line, k).is_some())
}

fn pts(p: &[P3]) -> String {
    p.iter().flatten().map(|x| fmt_num(*x, 4)).collect::<Vec<_>>().join(" ")
}

fn parse_prim(line: &str) -> Option<Prim> {
    let t: Vec<&str> = line.split_whitespace().collect();
    let kind: u8 = t.first()?.parse().ok()?;
    if kind == 1 {
        return parse_placement(line).map(|(color, matrix, file)| Prim::Ref { color, matrix, file });
    }
    let color = parse_color(t.get(1)?)?;
    let points = || -> Option<Vec<P3>> {
        let v: Vec<f64> = t[2..].iter().map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite())).collect::<Option<_>>()?;
        Some(v.as_chunks::<3>().0.to_vec())
    };
    match kind {
        2 if t.len() == 8 => Some(Prim::Line { color, p: points()?.try_into().ok()? }),
        3 if t.len() == 11 => Some(Prim::Tri { color, p: points()?.try_into().ok()? }),
        4 if t.len() == 14 => Some(Prim::Quad { color, p: points()?.try_into().ok()? }),
        5 if t.len() == 14 => Some(Prim::Cond { color, p: points()?.try_into().ok()? }),
        _ => None,
    }
}

fn prim_line(p: &Prim) -> String {
    let (kind, points): (u8, &[P3]) = match p {
        Prim::Ref { color, matrix, file } => return placement_line(*color, matrix, file),
        Prim::Line { p, .. } => (2, p),
        Prim::Tri { p, .. } => (3, p),
        Prim::Quad { p, .. } => (4, p),
        Prim::Cond { p, .. } => (5, p),
    };
    format!("{kind} {} {}", format_color(p.color()), pts(points))
}

impl PartDoc {
    pub fn from_text(text: &str) -> PartDoc {
        let mut d = PartDoc { crlf: line_ending(text) == "\r\n", ..PartDoc::default() };
        for line in strip_bom(text).lines() {
            match parse_prim(line) {
                Some(p) => {
                    d.entries.push(Entry::Prim(d.next_id, p, Some(line.to_string())));
                    d.next_id += 1;
                }
                None => d.entries.push(Entry::Raw(line.to_string())),
            }
        }
        d
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            match e {
                Entry::Raw(l) => out.push_str(l),
                Entry::Prim(_, _, Some(raw)) => out.push_str(raw),
                Entry::Prim(_, p, None) => out.push_str(&prim_line(p)),
            }
            out.push_str(if self.crlf { "\r\n" } else { "\n" });
        }
        out
    }

    pub fn prims(&self) -> impl Iterator<Item = (u64, &Prim)> {
        self.entries.iter().filter_map(|e| if let Entry::Prim(i, p, _) = e { Some((*i, p)) } else { None })
    }

    pub fn len(&self) -> usize {
        self.prims().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, id: u64) -> Option<&Prim> {
        self.prims().find(|(i, _)| *i == id).map(|(_, p)| p)
    }

    /// Runs `f` on line `id`. When `f` says it changed something, the line is written from its
    /// numbers from then on; otherwise it stays exactly as it was.
    fn change(&mut self, id: u64, f: impl FnOnce(&mut Prim) -> bool) -> bool {
        for e in &mut self.entries {
            match e {
                Entry::Prim(i, p, raw) if *i == id => {
                    let mut new = p.clone();
                    if !f(&mut new) {
                        return false;
                    }
                    *p = new;
                    *raw = None;
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Adds after the last geometry line (or at the end when there is none).
    pub fn add(&mut self, p: Prim) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let at = self.entries.iter().rposition(|e| matches!(e, Entry::Prim(..))).map_or(self.entries.len(), |i| groups::after_blocks(&self.entries, i));
        self.entries.insert(at, Entry::Prim(id, p, None));
        id
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| !matches!(e, Entry::Prim(i, _, _) if *i == id));
        self.entries.len() != before
    }

    pub fn set_color(&mut self, id: u64, color: i32) -> bool {
        self.change(id, |p| {
            *p.color_mut() = color;
            true
        })
    }

    /// Moves one point (`index` into [`Prim::points`]). A sub-file moves its origin.
    pub fn set_point(&mut self, id: u64, index: usize, to: P3) -> bool {
        self.change(id, |p| match p {
            Prim::Ref { matrix, .. } if index == 0 => {
                [matrix[3], matrix[7], matrix[11]] = to;
                true
            }
            p => p.points_mut().into_iter().nth(index).map(|q| *q = to).is_some(),
        })
    }

    /// Applies `m` to every point of the given lines (to a sub-file: `m * its matrix`).
    pub fn transform(&mut self, ids: &[u64], m: &Mat) {
        for &id in ids {
            self.change(id, |p| {
                match p {
                    Prim::Ref { matrix, .. } => *matrix = crate::math::mul(m, matrix),
                    p => p.points_mut().into_iter().for_each(|q| *q = apply(m, q[0], q[1], q[2])),
                }
                true
            });
        }
    }

    /// Turns a sub-file reference by quarter turns about the vertical (Y) axis through its own
    /// origin: the origin stays, the axes turn. `false` if `id` is not a reference.
    pub fn rotate_ref_y(&mut self, id: u64, quarters: i32) -> bool {
        self.change(id, |p| {
            let Prim::Ref { matrix, .. } = p else { return false };
            *matrix = rotate(matrix, Axis::Y.in_frame(Frame::Screen), 90.0 * f64::from(quarters), Pivot::Origin);
            true
        })
    }

    /// The 3x3 part of a reference's matrix, row-major `[a b c d e f g h i]`.
    pub fn ref_linear(&self, id: u64) -> Option<[f64; 9]> {
        match self.get(id)? {
            Prim::Ref { matrix: m, .. } => Some([m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]]),
            _ => None,
        }
    }

    /// Replaces the 3x3 part of a reference's matrix (the origin stays). `false` if `id` is not a
    /// reference or a number is not finite.
    pub fn set_ref_linear(&mut self, id: u64, l: [f64; 9]) -> bool {
        if l.iter().any(|v| !v.is_finite()) {
            return false;
        }
        self.change(id, |p| {
            let Prim::Ref { matrix: m, .. } = p else { return false };
            [m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]] = l;
            true
        })
    }

    /// Turns a reference by `degrees` about the X, Y or Z axis (`axis` 0, 1, 2) through its own
    /// origin: the axes turn, the origin stays. Positive turns follow the right-hand rule in
    /// LDraw's own (Y-down) coordinates.
    pub fn rotate_ref(&mut self, id: u64, axis: usize, degrees: f64) -> bool {
        if axis > 2 {
            return false;
        }
        self.change(id, |p| {
            let Prim::Ref { matrix, .. } = p else { return false };
            *matrix = rotate(matrix, Axis::from_index(axis), degrees, Pivot::Origin);
            true
        })
    }

    /// Scales a reference about its own origin.
    pub fn scale_ref(&mut self, id: u64, factor: f64) -> bool {
        if !factor.is_finite() || factor == 0.0 {
            return false;
        }
        match self.ref_linear(id) {
            Some(l) => self.set_ref_linear(id, l.map(|v| v * factor)),
            None => false,
        }
    }

    /// Reverses the winding of a triangle or quad (swaps which side is the front face).
    pub fn flip_winding(&mut self, id: u64) -> bool {
        self.change(id, |p| match p {
            Prim::Tri { p, .. } => {
                p.swap(1, 2);
                true
            }
            Prim::Quad { p, .. } => {
                p.swap(1, 3);
                true
            }
            _ => false,
        })
    }

    /// Splits a quad into two triangles (same winding, cut inside the quad). Returns the new ids.
    pub fn split_quad(&mut self, id: u64) -> Option<(u64, u64)> {
        let (color, p) = match self.get(id)? {
            Prim::Quad { color, p } => (*color, *p),
            _ => return None,
        };
        let at = self.entries.iter().position(|e| matches!(e, Entry::Prim(i, _, _) if *i == id))?;
        let (a, b) = (self.next_id, self.next_id + 1);
        self.next_id += 2;
        let mut tris = ops::split_quad(color, &p).into_iter();
        self.entries[at] = Entry::Prim(a, tris.next()?, None);
        self.entries.insert(at + 1, Entry::Prim(b, tris.next()?, None));
        Some((a, b))
    }

    /// Normal of a triangle or quad from its winding (counter-clockwise seen from the front in a
    /// right-handed frame; LDraw is Y-down so this flips on screen, the sign is what matters).
    pub fn normal(&self, id: u64) -> Option<P3> {
        let p = self.get(id)?.points();
        if !matches!(self.get(id)?, Prim::Tri { .. } | Prim::Quad { .. }) {
            return None;
        }
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = norm(n);
        (l > 1e-9).then(|| [n[0] / l, n[1] / l, n[2] / l])
    }

    /// Axis-aligned box of the points of all non-reference lines, `None` when there are none.
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let mut it = self.prims().filter(|(_, p)| !matches!(p, Prim::Ref { .. })).flat_map(|(_, p)| p.points());
        let first = it.next()?;
        let (mut lo, mut hi) = (first, first);
        for q in it {
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        Some((lo, hi))
    }

    /// First `0 ` line: the part description.
    pub fn description(&self) -> Option<&str> {
        self.entries.iter().find_map(|e| match e {
            Entry::Raw(l) if is_title(l) => l.trim().strip_prefix('0').map(str::trim),
            _ => None,
        })
    }

    /// Value of a `0 Key: value` or `0 !KEY value` meta line, e.g. `meta("Name:")`.
    pub fn meta(&self, key: &str) -> Option<&str> {
        self.entries.iter().find_map(|e| match e {
            Entry::Raw(l) => meta(l, key),
            _ => None,
        })
    }

    /// The file's own BFC statement: `Some(true)` for `0 BFC CERTIFY CCW`, `Some(false)` for
    /// `CERTIFY CW`, `None` when it is not certified (`NOCERTIFY` or no statement).
    pub fn bfc_winding(&self) -> Option<bool> {
        self.entries.iter().find_map(|e| match e {
            Entry::Raw(l) => {
                let mut w = l.split_whitespace();
                (w.next() == Some("0") && w.next() == Some("BFC") && w.next() == Some("CERTIFY")).then(|| w.next() != Some("CW"))
            }
            _ => None,
        })
    }

    /// Sets the BFC statement: `Some(ccw)` writes `0 BFC CERTIFY CCW|CW`, `None` writes `NOCERTIFY`.
    /// An existing statement is replaced in place; else it goes after the header lines.
    pub fn set_bfc(&mut self, winding: Option<bool>) {
        let line = match winding {
            Some(true) => "0 BFC CERTIFY CCW",
            Some(false) => "0 BFC CERTIFY CW",
            None => "0 BFC NOCERTIFY",
        };
        let is_statement = |e: &Entry| {
            matches!(e, Entry::Raw(l) if { let mut w = l.split_whitespace(); w.next() == Some("0") && w.next() == Some("BFC") && matches!(w.next(), Some("CERTIFY" | "NOCERTIFY")) })
        };
        match self.entries.iter().position(is_statement) {
            Some(i) => self.entries[i] = Entry::Raw(line.to_string()),
            None => {
                let last_header = self.entries.iter().rposition(|e| matches!(e, Entry::Raw(l) if is_title(l) || HEADER_KEYS.iter().any(|k| meta(l, k).is_some())));
                self.entries.insert(last_header.map_or(0, |i| i + 1), Entry::Raw(line.to_string()));
            }
        }
    }

    /// The header lines the form has no field for: `!HELP`, `!HISTORY` and the others, read only.
    pub fn header_extras(&self) -> HeaderExtras {
        let mut out = HeaderExtras::default();
        let mut title_seen = false;
        for e in &self.entries {
            let Entry::Raw(l) = e else { break };
            let text = l.trim();
            let Some(rest) = text.strip_prefix('0').map(str::trim) else { continue };
            if rest.is_empty() {
                continue;
            }
            if is_title(l) {
                if !title_seen {
                    title_seen = true;
                    continue;
                }
            } else if HEADER_KEYS.iter().any(|k| meta(l, k).is_some()) || rest.starts_with("BFC") {
                continue;
            }
            match rest.split_whitespace().next() {
                Some("!HELP") => out.help.push(rest.to_string()),
                Some("!HISTORY") => out.history.push(rest.to_string()),
                _ => out.other.push(rest.to_string()),
            }
        }
        out
    }

    /// Replaces the description (the first `0 ` line), or inserts one at the top.
    pub fn set_description(&mut self, text: &str) {
        let line = format!("0 {}", text.trim());
        let at = self.entries.iter().position(|e| matches!(e, Entry::Raw(l) if is_title(l)));
        match at {
            Some(i) => self.entries[i] = Entry::Raw(line),
            None => self.entries.insert(0, Entry::Raw(line)),
        }
    }

    /// Sets a header line (`Name:`, `Author:`, `!LDRAW_ORG`, ... see [`HEADER_KEYS`]) keeping the
    /// customary order of the header (description, Name, Author, !LDRAW_ORG, !LICENSE, ...).
    /// An empty value removes the line. A line that is already there is replaced in place.
    pub fn set_header(&mut self, key: &str, value: &str) {
        let value = value.trim();
        let found = self.entries.iter().position(|e| matches!(e, Entry::Raw(l) if meta(l, key).is_some()));
        match (found, value.is_empty()) {
            (Some(i), true) => {
                self.entries.remove(i);
            }
            (Some(i), false) => self.entries[i] = Entry::Raw(format!("0 {key} {value}")),
            (None, true) => {}
            (None, false) => {
                let rank = HEADER_KEYS.iter().position(|k| *k == key).unwrap_or(HEADER_KEYS.len());
                let before = self.entries.iter().rposition(|e| matches!(e, Entry::Raw(l) if HEADER_KEYS[..rank].iter().any(|k| meta(l, k).is_some())));
                let title = self.entries.iter().position(|e| matches!(e, Entry::Raw(l) if is_title(l)));
                let at = before.or(title).map_or(0, |i| i + 1);
                self.entries.insert(at, Entry::Raw(format!("0 {key} {value}")));
            }
        }
    }

    /// What the LDraw spec asks of a part header and is missing or wrong. `file_name` (such as
    /// `3001.dat`) is compared with the `Name:` line when given.
    pub fn validate_header(&self, file_name: Option<&str>) -> Vec<HeaderIssue> {
        let mut out = Vec::new();
        if self.description().is_none() {
            out.push(HeaderIssue::NoDescription);
        }
        match self.meta("Name:").filter(|v| !v.is_empty()) {
            None => out.push(HeaderIssue::MissingName),
            Some(n) => {
                if let Some(f) = file_name {
                    if !n.eq_ignore_ascii_case(f) {
                        out.push(HeaderIssue::NameMismatch { name: n.to_string(), file: f.to_string() });
                    }
                }
            }
        }
        for (key, issue) in [("Author:", HeaderIssue::MissingAuthor), ("!LDRAW_ORG", HeaderIssue::MissingOrg), ("!LICENSE", HeaderIssue::MissingLicense)] {
            if self.meta(key).is_none_or(str::is_empty) {
                out.push(issue);
            }
        }
        out
    }

    /// Sets (or inserts after the description) a meta line such as `0 Name: 3001.dat`.
    pub fn set_meta(&mut self, key: &str, value: &str) {
        let new = format!("0 {key} {value}");
        let found = self.entries.iter().position(|e| {
            matches!(e, Entry::Raw(l) if l.trim().strip_prefix('0').and_then(|r| r.trim_start().strip_prefix(key)).is_some())
        });
        match found {
            Some(i) => self.entries[i] = Entry::Raw(new),
            None => {
                let at = if self.description().is_some() { 1.min(self.entries.len()) } else { 0 };
                self.entries.insert(at, Entry::Raw(new));
            }
        }
    }

    /// Checks the things the LDraw spec asks of parts that can be seen from the geometry alone.
    /// The thresholds are those of LDPartEditor: on the official library they hardly ever speak.
    pub fn validate(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut push = |prim, kind: IssueKind| out.push(Issue { prim, kind, message: kind.to_string() });
        for (id, p) in self.prims() {
            match p {
                Prim::Line { p, .. } if norm(sub(p[0], p[1])) < 1e-6 => push(id, IssueKind::ZeroLengthLine),
                Prim::Cond { p, .. } if norm(sub(p[0], p[1])) < 1e-6 => push(id, IssueKind::ZeroLengthConditional),
                Prim::Cond { p, .. } if norm(sub(p[2], p[3])) < 1e-4 => push(id, IssueKind::SameControlPoints),
                Prim::Tri { p, .. } => {
                    if norm(cross(sub(p[1], p[0]), sub(p[2], p[0]))) < 1e-6 {
                        push(id, IssueKind::DegenerateTriangle);
                    } else if in_line(p) {
                        push(id, IssueKind::CollinearCorners);
                    }
                }
                Prim::Quad { p, .. } => {
                    let n1 = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                    let n2 = cross(sub(p[2], p[0]), sub(p[3], p[0]));
                    if norm(n1) < 1e-6 || norm(n2) < 1e-6 {
                        push(id, IssueKind::DegenerateQuad);
                    } else if dot(n1, n2) <= 0.0 || hollow(p) {
                        push(id, IssueKind::QuadConcave);
                    } else if in_line(p) {
                        push(id, IssueKind::CollinearCorners);
                    } else if bend(p) > MAX_BEND {
                        push(id, IssueKind::QuadNotPlanar);
                    }
                }
                Prim::Ref { file, .. } if file.trim().is_empty() => push(id, IssueKind::RefWithoutName),
                Prim::Ref { matrix: m, .. } => {
                    let det = dot([m[0], m[1], m[2]], cross([m[4], m[5], m[6]], [m[8], m[9], m[10]]));
                    if det.abs() < 1e-6 {
                        push(id, IssueKind::FlatMatrix);
                    }
                }
                _ => {}
            }
            if matches!(p, Prim::Tri { color: 24, .. } | Prim::Quad { color: 24, .. }) {
                push(id, IssueKind::SurfaceEdgeColour);
            }
        }
        out
    }

    /// Sub-files that are missing, renamed or the part itself (`own_name`, such as `3001.dat`).
    /// `target` says what the library has under a name.
    pub fn check_references(&self, own_name: Option<&str>, target: &mut dyn FnMut(&str) -> Target) -> Vec<Issue> {
        let key = |n: &str| n.trim().to_ascii_lowercase().replace('/', "\\");
        let own = own_name.map(key);
        let mut out = Vec::new();
        for (id, p) in self.prims() {
            let Prim::Ref { file, .. } = p else { continue };
            if file.trim().is_empty() {
                continue;
            }
            let kind = if own.as_deref() == Some(key(file).as_str()) {
                IssueKind::RecursiveFile
            } else {
                match target(file) {
                    Target::Found => continue,
                    Target::Moved => IssueKind::MovedFile,
                    Target::Missing => IssueKind::MissingFile,
                }
            };
            out.push(Issue { prim: id, kind, message: kind.to_string() });
        }
        out
    }

    /// Lines that should draw something and cannot be read (wrong number of values, bad number or
    /// colour, unknown type), with their number from 1. They are kept as they are and draw nothing.
    pub fn unreadable(&self) -> Vec<(usize, &str)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e {
                Entry::Raw(l) if l.split_whitespace().next().is_some_and(|t| t != "0") => Some((i + 1, l.as_str())),
                _ => None,
            })
            .collect()
    }
}

/// How far (degrees) the two halves of a quad may bend.
const MAX_BEND: f64 = 3.0;

/// The angle between two directions, in degrees.
fn angle(a: P3, b: P3) -> f64 {
    norm(cross(a, b)).atan2(dot(a, b)).to_degrees()
}

/// A corner is so flat or so sharp that it is almost in a line with its neighbours.
fn in_line(p: &[P3]) -> bool {
    let n = p.len();
    (0..n).any(|i| {
        let a = angle(sub(p[(i + n - 1) % n], p[i]), sub(p[(i + 1) % n], p[i]));
        !(0.025..=179.9).contains(&a)
    })
}

/// How much a quad is folded along its diagonals, in degrees.
fn bend(p: &[P3; 4]) -> f64 {
    let n: [P3; 4] = std::array::from_fn(|i| cross(sub(p[(i + 1) % 4], p[i]), sub(p[(i + 2) % 4], p[(i + 1) % 4])));
    angle(n[0], n[2]).max(angle(n[1], n[3]))
}

/// A corner of the quad turns against the others: the diagonals give the way the quad faces.
fn hollow(p: &[P3; 4]) -> bool {
    let n = cross(sub(p[2], p[0]), sub(p[3], p[1]));
    (0..4).any(|i| dot(cross(sub(p[(i + 1) % 4], p[i]), sub(p[(i + 2) % 4], p[(i + 1) % 4])), n) < -1e-6)
}

/// Snaps a value to a grid; a grid of 0 or less leaves it unchanged.
pub fn snap(v: f64, grid: f64) -> f64 {
    if grid > 0.0 { (v / grid).round() * grid } else { v }
}

pub fn snap_point(p: P3, grid: f64) -> P3 {
    [snap(p[0], grid), snap(p[1], grid), snap(p[2], grid)]
}

/// A part with undo/redo, like [`crate::edit::Editor`] for models.
pub type PartEditor = History<PartDoc>;

#[cfg(test)]
mod bfc_statement_tests {
    use super::*;

    #[test]
    fn the_header_lines_without_a_field_are_listed() {
        let doc = PartDoc::from_text("0 Brick\n0 Name: a.dat\n0 !LDRAW_ORG Part\n0 BFC CERTIFY CCW\n0 !HELP see the box\n0 !HISTORY 2020-01-01 [x] first\n0 !HISTORY 2021-02-02 [y] second\n0 // note\n2 24 0 0 0 1 0 0\n0 // later\n");
        let x = doc.header_extras();
        assert_eq!(x.help, vec!["!HELP see the box"]);
        assert_eq!(x.history.len(), 2);
        assert_eq!(x.other, vec!["// note"]);
    }

    #[test]
    fn the_bfc_statement_is_read_and_replaced() {
        let mut d = PartDoc::from_text("0 Brick\n0 Name: a.dat\n0 !LDRAW_ORG Part\n0 BFC CERTIFY CCW\n");
        assert_eq!(d.bfc_winding(), Some(true));
        d.set_bfc(Some(false));
        assert_eq!(d.bfc_winding(), Some(false));
        d.set_bfc(None);
        assert_eq!(d.bfc_winding(), None);
        assert!(d.to_text().contains("0 BFC NOCERTIFY"));
    }

    #[test]
    fn a_missing_statement_goes_after_the_header() {
        let mut d = PartDoc::from_text("0 Brick\n0 Name: a.dat\n4 16 0 0 0 1 0 0 1 0 1 0 0 1\n");
        d.set_bfc(Some(true));
        assert_eq!(d.to_text().lines().nth(2), Some("0 BFC CERTIFY CCW"));
    }
}
