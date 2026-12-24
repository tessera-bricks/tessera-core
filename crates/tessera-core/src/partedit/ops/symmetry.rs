//! Making a part symmetrical about a plane: one side is kept, what crosses the plane is cut along
//! it, and the kept side is written again as its reflection.
//!
//! The idea of `VM13SymSplitter` of LDPartEditor (Copyright (c) 2012 - this year, Nils Schmidt,
//! MIT). Differences: LDPE sorts the file into the three sides, colours them and checks them
//! against one another; here the other side is replaced by the reflection, each line next to the one
//! it comes from. A sub-file goes by its origin: on the plane it stays, alone.

use super::{split_quad, OpError, OpResult, Report, Scope};
use crate::partedit::adjacency::Mesh;
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SymmetryParams {
    /// 0, 1, 2: the plane faces X, Y or Z.
    pub axis: usize,
    /// Where the plane cuts that axis.
    pub offset: f64,
    /// The side kept: the one above `offset`, else the one below.
    pub keep_positive: bool,
    /// Points this close (LDU) to the plane are put on it.
    pub precision: f64,
    pub scope: Scope,
}

impl Default for SymmetryParams {
    fn default() -> Self {
        SymmetryParams { axis: 0, offset: 0.0, keep_positive: true, precision: 0.01, scope: Scope::File }
    }
}

struct Plane {
    axis: usize,
    offset: f64,
    /// +1 or -1: heights are positive on the kept side.
    sign: f64,
    precision: f64,
}

impl Plane {
    fn height(&self, p: P3) -> f64 {
        let h = (p[self.axis] - self.offset) * self.sign;
        if h.abs() <= self.precision { 0.0 } else { h }
    }

    fn snap(&self, mut p: P3) -> P3 {
        if self.height(p) == 0.0 {
            p[self.axis] = self.offset;
        }
        p
    }

    fn mirror(&self, mut p: P3) -> P3 {
        p[self.axis] = 2.0 * self.offset - p[self.axis] + 0.0;
        p
    }

    /// Where the segment `a b` goes through the plane.
    fn crossing(&self, a: P3, b: P3) -> P3 {
        let (s, t) = (self.height(a), self.height(b));
        let f = s / (s - t);
        let mut p: P3 = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f);
        p[self.axis] = self.offset;
        p
    }

    /// The part of a convex polygon on the kept side.
    fn clip(&self, poly: &[P3]) -> Vec<P3> {
        let mut out = Vec::new();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let (s, t) = (self.height(a), self.height(b));
            if s >= 0.0 {
                out.push(self.snap(a));
            }
            if s * t < 0.0 {
                out.push(self.crossing(a, b));
            }
        }
        out
    }
}

/// A face of three to five corners as triangles and quads.
fn faces(color: i32, p: &[P3]) -> Vec<Prim> {
    match *p {
        [a, b, c] => vec![Prim::Tri { color, p: [a, b, c] }],
        [a, b, c, d] => vec![Prim::Quad { color, p: [a, b, c, d] }],
        [a, b, c, d, e] => vec![Prim::Quad { color, p: [a, b, c, d] }, Prim::Tri { color, p: [a, d, e] }],
        _ => Vec::new(),
    }
}

fn reflection(prim: &Prim, plane: &Plane) -> Prim {
    let mut out = prim.clone();
    match &mut out {
        Prim::Ref { matrix, .. } => {
            let row = plane.axis * 4;
            for v in &mut matrix[row..row + 3] {
                *v = -*v + 0.0;
            }
            matrix[row + 3] = 2.0 * plane.offset - matrix[row + 3] + 0.0;
        }
        other => other.points_mut().into_iter().for_each(|q| *q = plane.mirror(*q)),
    }
    // the front stays outside
    match &mut out {
        Prim::Tri { p, .. } => p.swap(1, 2),
        Prim::Quad { p, .. } => p.swap(1, 3),
        _ => {}
    }
    out
}

/// What takes the place of `prim`: the pieces on the kept side, and whether they are to be reflected.
fn kept(prim: &Prim, plane: &Plane) -> (Vec<Prim>, bool) {
    match prim {
        Prim::Ref { matrix, .. } => {
            let h = plane.height([matrix[3], matrix[7], matrix[11]]);
            (if h >= 0.0 { vec![prim.clone()] } else { Vec::new() }, h > 0.0)
        }
        Prim::Line { color, p } | Prim::Cond { color, p: [p @ .., _, _] } => {
            let (s, t) = (plane.height(p[0]), plane.height(p[1]));
            if s <= 0.0 && t <= 0.0 {
                // lying in the plane it is its own reflection; below it, gone
                let in_plane = s == 0.0 && t == 0.0;
                return (if in_plane { vec![prim.clone()] } else { Vec::new() }, false);
            }
            let ends = [
                if s < 0.0 { plane.crossing(p[0], p[1]) } else { plane.snap(p[0]) },
                if t < 0.0 { plane.crossing(p[0], p[1]) } else { plane.snap(p[1]) },
            ];
            let line = match prim {
                Prim::Cond { p, .. } => Prim::Cond { color: *color, p: [ends[0], ends[1], p[2], p[3]] },
                _ => Prim::Line { color: *color, p: ends },
            };
            (vec![line], true)
        }
        Prim::Tri { color, .. } | Prim::Quad { color, .. } => {
            let points = prim.points();
            let heights: Vec<f64> = points.iter().map(|p| plane.height(*p)).collect();
            if heights.iter().all(|h| *h == 0.0) {
                return (vec![prim.clone()], false);
            }
            if heights.iter().all(|h| *h >= 0.0) {
                let mut whole = prim.clone();
                whole.points_mut().into_iter().for_each(|q| *q = plane.snap(*q));
                return (vec![whole], true);
            }
            // a hollow quad is cut as the two triangles it is made of
            let polys: Vec<Vec<P3>> = match prim {
                Prim::Quad { p, .. } if super::hollow(p) => split_quad(*color, p).iter().map(Prim::points).collect(),
                _ => vec![points],
            };
            (polys.iter().flat_map(|p| faces(*color, &plane.clip(p))).collect(), true)
        }
    }
}

pub fn symmetry(doc: &PartDoc, sel: &Selection, p: &SymmetryParams) -> Result<OpResult, OpError> {
    if p.axis > 2 || !p.offset.is_finite() || !(p.precision >= 0.0 && p.precision.is_finite()) {
        return Err(OpError::BadParam("plane"));
    }
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let chosen = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, Mesh::EPS));
    let plane = Plane { axis: p.axis, offset: p.offset, sign: if p.keep_positive { 1.0 } else { -1.0 }, precision: p.precision.max(1e-6) };
    let mut edit = Edit::default();
    let (mut removed, mut mirrored) = (0, 0);
    for (id, prim) in doc.prims() {
        if chosen.as_ref().is_some_and(|c| !c.contains(&id)) {
            continue;
        }
        let (mut new, reflect) = kept(prim, &plane);
        if new.is_empty() {
            edit.remove(id);
            removed += 1;
            continue;
        }
        if reflect {
            let copies: Vec<Prim> = new.iter().map(|n| reflection(n, &plane)).collect();
            mirrored += copies.len();
            new.extend(copies);
        }
        if new.len() != 1 || new[0] != *prim {
            edit.replace(id, new);
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.symmetry.done", counts: vec![mirrored, removed] } })
}
