//! Lines written twice, and surfaces lying over one another: they flicker when drawn and are
//! refused for publication (the idea of `VM30OverlappingSurfacesFinder` of LDPartEditor, MIT).
//!
//! The faces inside sub-files are not looked at.

use super::{PartDoc, Prim, P3};
use crate::math::{cross, dot, norm, sub};

/// How far (LDU) from a plane, or how thin, still counts as on it, or as nothing.
const TOL: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    /// `extra` has the corners of `of`, which comes first in the file.
    Duplicate { of: u64, extra: u64 },
    /// Two surfaces of one plane sharing some of their area.
    Covering { a: u64, b: u64 },
}

struct Surface {
    id: u64,
    triangles: Vec<[P3; 3]>,
    lo: P3,
    hi: P3,
}

/// Duplicates and coverings, in the order of their first line.
pub fn overlaps(doc: &PartDoc) -> Vec<Overlap> {
    let mut out = Vec::new();
    let duplicates = duplicates(doc);
    out.extend(duplicates.iter().map(|&(of, extra)| Overlap::Duplicate { of, extra }));
    let mut surfaces: Vec<Surface> = doc
        .prims()
        .filter(|(id, _)| !duplicates.iter().any(|d| d.1 == *id))
        .filter_map(|(id, p)| {
            let triangles: Vec<[P3; 3]> = match p {
                Prim::Tri { p, .. } => vec![*p],
                Prim::Quad { color, p } => super::ops::split_quad(*color, p).iter().filter_map(|t| if let Prim::Tri { p, .. } = t { Some(*p) } else { None }).collect(),
                _ => return None,
            };
            let points = p.points();
            let lo = std::array::from_fn(|k| points.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min));
            let hi = std::array::from_fn(|k| points.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max));
            Some(Surface { id, triangles, lo, hi })
        })
        .collect();
    // along X, so that only neighbours are compared
    surfaces.sort_by(|a, b| a.lo[0].total_cmp(&b.lo[0]));
    for (i, a) in surfaces.iter().enumerate() {
        for b in surfaces[i + 1..].iter().take_while(|b| b.lo[0] <= a.hi[0] + TOL) {
            if (1..3).any(|k| b.lo[k] > a.hi[k] + TOL || a.lo[k] > b.hi[k] + TOL) {
                continue;
            }
            if a.triangles.iter().any(|x| b.triangles.iter().any(|y| covers(x, y))) {
                out.push(Overlap::Covering { a: a.id.min(b.id), b: a.id.max(b.id) });
            }
        }
    }
    out.sort_by_key(|o| match *o {
        Overlap::Duplicate { of, extra } => (of, extra),
        Overlap::Covering { a, b } => (a, b),
    });
    out
}

/// `(kept, extra)`: lines of one kind through the same corners, whatever their order; sub-files of
/// one name at one place. Two conditional lines of one edge differ by their control points.
fn duplicates(doc: &PartDoc) -> Vec<(u64, u64)> {
    let round = |q: &P3| q.map(|v| (v * 1e4).round() as i64);
    let sorted = |points: &[P3]| {
        let mut v: Vec<[i64; 3]> = points.iter().map(round).collect();
        v.sort_unstable();
        v
    };
    let mut seen: std::collections::BTreeMap<(u8, String, Vec<[i64; 3]>), u64> = Default::default();
    let mut out = Vec::new();
    for (id, p) in doc.prims() {
        let key = match p {
            Prim::Line { p, .. } => (2, String::new(), sorted(p)),
            Prim::Tri { p, .. } => (3, String::new(), sorted(p)),
            Prim::Quad { p, .. } => (4, String::new(), sorted(p)),
            Prim::Cond { p, .. } => {
                let mut points = sorted(&p[..2]);
                points.extend(sorted(&p[2..]));
                (5, String::new(), points)
            }
            Prim::Ref { matrix, file, .. } => {
                let placed: Vec<[i64; 3]> = matrix.as_chunks::<4>().0.iter().flat_map(|r| [round(&[r[0], r[1], r[2]]), round(&[r[3], 0.0, 0.0])]).collect();
                (1, file.to_ascii_lowercase().replace('/', "\\"), placed)
            }
        };
        match seen.get(&key) {
            Some(&of) => out.push((of, id)),
            None => {
                seen.insert(key, id);
            }
        }
    }
    out
}

/// Two triangles of one plane with an area in common.
fn covers(a: &[P3; 3], b: &[P3; 3]) -> bool {
    let n = cross(sub(a[1], a[0]), sub(a[2], a[0]));
    let len = norm(n);
    if len < 1e-9 || b.iter().any(|q| (dot(sub(*q, a[0]), n) / len).abs() > TOL) {
        return false;
    }
    // seen along the axis the plane faces most
    let drop = (0..3).max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs())).unwrap_or(0);
    let flat = |t: &[P3; 3]| {
        let mut out: Vec<[f64; 2]> = t.iter().map(|q| [q[(drop + 1) % 3], q[(drop + 2) % 3]]).collect();
        if area(&out) < 0.0 {
            out.reverse();
        }
        out
    };
    let mut common = flat(a);
    let clip = flat(b);
    for i in 0..clip.len() {
        let (p, q) = (clip[i], clip[(i + 1) % clip.len()]);
        let side = |v: [f64; 2]| (q[0] - p[0]) * (v[1] - p[1]) - (q[1] - p[1]) * (v[0] - p[0]);
        let input = std::mem::take(&mut common);
        for j in 0..input.len() {
            let (v, w) = (input[j], input[(j + 1) % input.len()]);
            let (s, t) = (side(v), side(w));
            if s >= 0.0 {
                common.push(v);
            }
            if (s >= 0.0) != (t >= 0.0) {
                let f = s / (s - t);
                common.push([v[0] + (w[0] - v[0]) * f, v[1] + (w[1] - v[1]) * f]);
            }
        }
    }
    // not a sliver left by rounding along a shared edge
    let longest = (0..common.len()).map(|i| (common[(i + 1) % common.len()][0] - common[i][0]).hypot(common[(i + 1) % common.len()][1] - common[i][1])).fold(0.0, f64::max);
    // (a single point gives a size and an area made of rounding alone: neither counts)
    longest > TOL && area(&common).abs() / longest > TOL
}

/// Signed area of a flat polygon.
fn area(p: &[[f64; 2]]) -> f64 {
    // from the first corner, so that large coordinates do not drown a small area
    let Some(&[x, y]) = p.first() else { return 0.0 };
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            (a[0] - x) * (b[1] - y) - (b[0] - x) * (a[1] - y)
        })
        .sum::<f64>()
        / 2.0
}
