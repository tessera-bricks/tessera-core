//! What differs between a reference and a proposal, for reviewing a part or a model. Compared by
//! geometry, not by line: the order of the lines and rounding under [`TOLERANCE`] do not count.

use crate::model::{ModelData, PartInstance};
use crate::parse::normalize_file_name;
use crate::partedit::{PartDoc, Prim, P3};

/// LDU under which two coordinates are the same.
pub const TOLERANCE: f64 = 0.01;
/// The same for the terms of a rotation / scale matrix.
const TURN_TOLERANCE: f64 = 1e-4;
/// How far (LDU, between centres) a line of a part may be from one that went to count as that one, changed.
const NEAR: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Added,
    Removed,
    Changed,
}

/// Indices into the two lists compared: `reference` is empty for what was added, `proposal` for what went.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub status: Status,
    pub reference: Option<usize>,
    pub proposal: Option<usize>,
}

/// A geometry line of a part, with its line number in the file (from 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub number: usize,
    pub prim: Prim,
}

/// A header field on both sides (empty when the file does not say).
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderRow {
    pub field: Field,
    pub reference: String,
    pub proposal: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Description,
    Bfc,
    Category,
    History,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartComparison {
    pub reference: Vec<Line>,
    pub proposal: Vec<Line>,
    pub header: Vec<HeaderRow>,
    pub differences: Vec<Difference>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelComparison {
    /// Indices are into `instances` of each model.
    pub differences: Vec<Difference>,
}

fn close(a: &P3, b: &P3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= TOLERANCE)
}

fn same_turn(a: &[f64; 12], b: &[f64; 12]) -> bool {
    [0, 1, 2, 4, 5, 6, 8, 9, 10].iter().all(|&i| (a[i] - b[i]).abs() <= TURN_TOLERANCE)
}

fn position(m: &[f64; 12]) -> P3 {
    [m[3], m[7], m[11]]
}

/// The corners of a face in the same turning order, from any of them.
fn same_loop(a: &[P3], b: &[P3]) -> bool {
    a.len() == b.len() && (0..a.len()).any(|s| (0..a.len()).all(|i| close(&a[i], &b[(i + s) % b.len()])))
}

fn same_edge(a: &[P3], b: &[P3]) -> bool {
    (close(&a[0], &b[0]) && close(&a[1], &b[1])) || (close(&a[0], &b[1]) && close(&a[1], &b[0]))
}

fn same_prim(a: &Prim, b: &Prim) -> bool {
    if a.color() != b.color() || a.type_code() != b.type_code() {
        return false;
    }
    match (a, b) {
        (Prim::Ref { matrix: m, file: f, .. }, Prim::Ref { matrix: n, file: g, .. }) => normalize_file_name(f) == normalize_file_name(g) && same_turn(m, n) && close(&position(m), &position(n)),
        (Prim::Line { p, .. }, Prim::Line { p: q, .. }) => same_edge(p, q),
        (Prim::Tri { p, .. }, Prim::Tri { p: q, .. }) => same_loop(p, q),
        (Prim::Quad { p, .. }, Prim::Quad { p: q, .. }) => same_loop(p, q),
        // the edge either way round; the two control points go with no particular one
        (Prim::Cond { p, .. }, Prim::Cond { p: q, .. }) => same_edge(&p[..2], &q[..2]) && same_edge(&p[2..], &q[2..]),
        _ => false,
    }
}

fn centre(p: &Prim) -> P3 {
    if let Prim::Ref { matrix, .. } = p {
        return position(matrix);
    }
    let points = p.points();
    let mut c = [0.0; 3];
    for q in &points {
        for i in 0..3 {
            c[i] += q[i] / points.len() as f64;
        }
    }
    c
}

fn distance(a: &P3, b: &P3) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt()
}

/// Pairs what is equal, then what `passes` call the same thing changed (one pass after the other, the
/// nearest first within a pass). `passes` give a distance, `None` when the two are unrelated.
fn pair<A, B>(a: &[A], b: &[B], equal: impl Fn(&A, &B) -> bool, passes: &[&dyn Fn(&A, &B) -> Option<f64>]) -> Vec<Difference> {
    let mut gone: Vec<usize> = Vec::new();
    let mut taken = vec![false; b.len()];
    for (i, x) in a.iter().enumerate() {
        match (0..b.len()).find(|&j| !taken[j] && equal(x, &b[j])) {
            Some(j) => taken[j] = true,
            None => gone.push(i),
        }
    }
    let came: Vec<usize> = (0..b.len()).filter(|&j| !taken[j]).collect();
    let mut out = Vec::new();
    let mut used_a = vec![false; a.len()];
    for pass in passes {
        let mut near: Vec<(f64, usize, usize)> = Vec::new();
        for &i in gone.iter().filter(|&&i| !used_a[i]) {
            for &j in came.iter().filter(|&&j| !taken[j]) {
                if let Some(d) = pass(&a[i], &b[j]) {
                    near.push((d, i, j));
                }
            }
        }
        near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        for (_, i, j) in near {
            if !used_a[i] && !taken[j] {
                used_a[i] = true;
                taken[j] = true;
                out.push(Difference { status: Status::Changed, reference: Some(i), proposal: Some(j) });
            }
        }
    }
    out.extend(came.iter().filter(|&&j| !taken[j]).map(|&j| Difference { status: Status::Added, reference: None, proposal: Some(j) }));
    out.extend(gone.iter().filter(|&&i| !used_a[i]).map(|&i| Difference { status: Status::Removed, reference: Some(i), proposal: None }));
    out
}

fn lines(text: &str) -> Vec<Line> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter_map(|(n, l)| PartDoc::from_text(l).prims().next().map(|(_, p)| Line { number: n + 1, prim: p.clone() }))
        .collect()
}

fn header(text: &str) -> [String; 4] {
    let mut description = String::new();
    let mut bfc = String::new();
    let mut category = String::new();
    let mut history = 0;
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let Some(rest) = line.trim().strip_prefix('0') else { continue };
        let rest = rest.trim();
        if n == 0 {
            description = rest.to_string();
        } else if let Some(v) = rest.strip_prefix("BFC ") {
            if bfc.is_empty() && v.trim().starts_with("CERTIFY") || v.trim() == "NOCERTIFY" {
                bfc = v.trim().to_string();
            }
        } else if let Some(v) = rest.strip_prefix("!CATEGORY ") {
            category = v.trim().to_string();
        } else if rest.starts_with("!HISTORY") {
            history += 1;
        }
    }
    if category.is_empty() {
        category = description.trim_start_matches(['~', '=', '_', '|']).split_whitespace().next().unwrap_or_default().to_string();
    }
    [description, bfc, category, if history == 0 { String::new() } else { history.to_string() }]
}

/// The two texts of a part.
pub fn compare_parts(reference: &str, proposal: &str) -> PartComparison {
    let (a, b) = (lines(reference), lines(proposal));
    let same_file = |x: &Line, y: &Line| match (&x.prim, &y.prim) {
        (Prim::Ref { file: f, .. }, Prim::Ref { file: g, .. }) => normalize_file_name(f) == normalize_file_name(g),
        (p, q) => p.type_code() == q.type_code(),
    };
    let near = |x: &Line, y: &Line| {
        let d = distance(&centre(&x.prim), &centre(&y.prim));
        (same_file(x, y) && d <= NEAR).then_some(d)
    };
    let differences = pair(&a, &b, |x, y| same_prim(&x.prim, &y.prim), &[&near]);
    let header = [Field::Description, Field::Bfc, Field::Category, Field::History]
        .into_iter()
        .zip(header(reference).into_iter().zip(header(proposal)))
        .map(|(field, (reference, proposal))| HeaderRow { field, reference, proposal })
        .collect();
    PartComparison { reference: a, proposal: b, header, differences }
}

/// The pieces of two models, each at its place in the whole model: how it is split in sub-models
/// does not count.
pub fn compare_models(reference: &ModelData, proposal: &ModelData) -> ModelComparison {
    let at = |p: &PartInstance| position(&p.matrix);
    let equal = |x: &PartInstance, y: &PartInstance| x.part == y.part && x.color == y.color && same_turn(&x.matrix, &y.matrix) && close(&at(x), &at(y));
    // recoloured or turned where it was
    let in_place = |x: &PartInstance, y: &PartInstance| (x.part == y.part && close(&at(x), &at(y))).then_some(0.0);
    // moved
    let moved = |x: &PartInstance, y: &PartInstance| (x.part == y.part && x.color == y.color).then(|| distance(&at(x), &at(y)));
    ModelComparison { differences: pair(&reference.instances, &proposal.instances, equal, &[&in_place, &moved]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{build_model_from_text, FileResolver, MemSource};

    const PART: &str = "0 Brick 1 x 1\n0 BFC CERTIFY CCW\n4 16 0 0 0 10 0 0 10 0 10 0 0 10\n2 24 0 0 0 10 0 0\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n";

    #[test]
    fn order_rotation_of_corners_and_rounding_do_not_count() {
        let other = "0 Brick 1 x 1\n0 BFC CERTIFY CCW\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 STUD.DAT\n2 24 10 0 0 0 0 0\n4 16 10 0 0 10 0 10 0 0 10 0.001 0 0\n";
        assert!(compare_parts(PART, other).differences.is_empty());
    }

    #[test]
    fn a_line_moved_a_little_is_changed_and_a_new_one_is_added() {
        let other = PART.replace("2 24 0 0 0 10 0 0", "2 24 0 0 0 10.2 0 0") + "3 16 40 0 0 50 0 0 50 0 10\n";
        let c = compare_parts(PART, &other);
        let got: Vec<Status> = c.differences.iter().map(|d| d.status).collect();
        assert_eq!(got, [Status::Changed, Status::Added]);
        assert_eq!(c.proposal[c.differences[1].proposal.unwrap()].number, 6);
    }

    #[test]
    fn a_face_turned_over_is_a_change() {
        let other = PART.replace("4 16 0 0 0 10 0 0 10 0 10 0 0 10", "4 16 0 0 0 0 0 10 10 0 10 10 0 0");
        assert_eq!(compare_parts(PART, &other).differences.len(), 1);
    }

    #[test]
    fn pieces_that_came_moved_were_recoloured_or_went() {
        let model = |t: &str| {
            let mem = MemSource::new();
            mem.add("parts/a.dat", "0 A\n");
            let mut lib = FileResolver::new(mem);
            build_model_from_text(&mut lib, t, Default::default()).unwrap()
        };
        let line = |colour: i32, x: i32| format!("1 {colour} {x} 0 0 1 0 0 0 1 0 0 0 1 a.dat\n");
        let before = model(&[line(4, 0), line(1, 20), line(2, 40), line(14, 60)].concat());
        let after = model(&[line(4, 0), line(15, 20), line(2, 80), line(7, 100)].concat());
        let got: Vec<(Status, Option<usize>, Option<usize>)> = compare_models(&before, &after).differences.iter().map(|d| (d.status, d.reference, d.proposal)).collect();
        assert_eq!(got, [(Status::Changed, Some(1), Some(1)), (Status::Changed, Some(2), Some(2)), (Status::Added, None, Some(3)), (Status::Removed, Some(3), None)]);
    }
}
