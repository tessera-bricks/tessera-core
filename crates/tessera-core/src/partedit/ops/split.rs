//! Splitting: edges into equal fractions, quads into triangles.
//!
//! Port of `VM14Splitter` (`split(fractions)`, `splitQuads`) from LDPartEditor (Copyright (c) 2012 -
//! this year, Nils Schmidt, MIT).
//!
//! `split_edges`: the chosen edges are cut into `fractions` equal parts; lines and conditional
//! lines on them are cut too (the control points stay), and every triangle or quad touching one is
//! triangulated so that no T-junction is left. The cut points of an edge are computed once from its
//! ordered end points, so two faces sharing the edge get the same points to the last bit.
//! Differences from LDPE: LDPE has a fixed triangle pattern per number of cut edges (1 to 4) and
//! then runs the Rectifier on the pieces; here the polygon (corners plus cut points) is cut into
//! triangles by repeatedly taking the ear with the best smallest angle, and the pieces are left as
//! they are.
//!
//! `split_quads`: a quad becomes two triangles. A quad whose edges cross (a bow tie) is cut along
//! the diagonal LDPE picks for it, with the same winding flips.

use super::{OpError, OpResult, Report, Scope};
use crate::math::{cross, dot, norm, sub};
use crate::partedit::adjacency::{edge_key, key, EdgeKey, Mesh};
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitParams {
    /// Number of parts each chosen edge is cut into (2 to 100).
    pub fractions: u32,
    /// `Selection`: the chosen edges. `File`: every edge of the part.
    pub scope: Scope,
}

impl Default for SplitParams {
    fn default() -> Self {
        SplitParams { fractions: 2, scope: Scope::Selection }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitQuadsParams {
    pub scope: Scope,
    /// Cut along the other diagonal (from the second corner to the fourth). A hollow or crossed quad has only one way to be cut.
    pub other_diagonal: bool,
}

impl Default for SplitQuadsParams {
    fn default() -> Self {
        SplitQuadsParams { scope: Scope::Selection, other_diagonal: false }
    }
}

fn ek(a: P3, b: P3) -> EdgeKey {
    edge_key(key(a, Mesh::EPS), key(b, Mesh::EPS))
}

/// The points strictly between `a` and `b`, in the direction a -> b.
fn cuts(a: P3, b: P3, n: u32) -> Vec<P3> {
    let flip = key(a, Mesh::EPS) > key(b, Mesh::EPS);
    let (lo, hi) = if flip { (b, a) } else { (a, b) };
    let mut v: Vec<P3> = (1..n)
        .map(|i| {
            let t = f64::from(i) / f64::from(n);
            [0, 1, 2].map(|k| lo[k] * (1.0 - t) + hi[k] * t)
        })
        .collect();
    if flip {
        v.reverse();
    }
    v
}

fn area_vec(p: &[P3]) -> P3 {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let c = cross(p[i], p[(i + 1) % p.len()]);
        for k in 0..3 {
            n[k] += c[k];
        }
    }
    n
}

fn min_angle(a: P3, b: P3, c: P3) -> f64 {
    let ang = |p: P3, q: P3, r: P3| {
        let (u, v) = (sub(q, p), sub(r, p));
        let d = norm(u) * norm(v);
        if d < 1e-18 { 0.0 } else { (dot(u, v) / d).clamp(-1.0, 1.0).acos() }
    };
    ang(a, b, c).min(ang(b, c, a)).min(ang(c, a, b))
}

/// `p` is in the triangle, its sides included: an ear may not swallow a point that lies on its
/// diagonal, or that point would be left without a corner of its own.
fn inside(p: P3, a: P3, b: P3, c: P3, n: P3) -> bool {
    let s = |x: P3, y: P3| dot(cross(sub(y, x), sub(p, x)), n);
    s(a, b) >= -1e-12 && s(b, c) >= -1e-12 && s(c, a) >= -1e-12
}

fn collinear(v: &[P3]) -> bool {
    v.iter().all(|q| norm(cross(sub(v[1], v[0]), sub(*q, v[0]))) < 1e-9)
}

/// Triangles of a flat polygon (corners and cut points), same winding, every point kept as a corner.
fn triangulate(poly: &[P3], color: i32) -> Vec<Prim> {
    let n = area_vec(poly);
    let mut ring: Vec<P3> = poly.to_vec();
    let mut out = Vec::new();
    while ring.len() > 3 {
        let m = ring.len();
        let mut best: Option<(usize, f64)> = None;
        for i in 0..m {
            let (a, b, c) = (ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]);
            // a strictly convex corner (collinear points cannot be ears)
            if dot(cross(sub(b, a), sub(c, b)), n) <= 1e-12 {
                continue;
            }
            if ring.iter().any(|q| *q != a && *q != b && *q != c && inside(*q, a, b, c, n)) {
                continue;
            }
            let score = min_angle(a, b, c);
            if best.is_none_or(|x| score > x.1) {
                best = Some((i, score));
            }
        }
        let Some((i, _)) = best else { break };
        out.push(Prim::Tri { color, p: [ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]] });
        ring.remove(i);
    }
    if ring.len() == 3 && norm(area_vec(&ring)) > 1e-12 {
        out.push(Prim::Tri { color, p: [ring[0], ring[1], ring[2]] });
    }
    out
}

pub fn split_edges(doc: &PartDoc, sel: &Selection, p: &SplitParams) -> Result<OpResult, OpError> {
    if !(2..=100).contains(&p.fractions) {
        return Err(OpError::BadParam("fractions"));
    }
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let mut edges: HashSet<EdgeKey> = sel.edges.clone().into_iter().collect();
    let mut all: Vec<EdgeKey> = Vec::new();
    for (id, prim) in doc.prims() {
        let pts: Vec<P3> = match prim {
            Prim::Ref { .. } => continue,
            Prim::Line { p, .. } => p.to_vec(),
            Prim::Cond { p, .. } => p[..2].to_vec(),
            q => q.points(),
        };
        let ring = pts.len() > 2;
        let mine: Vec<EdgeKey> = (0..pts.len()).filter(|&i| ring || i == 0).map(|i| ek(pts[i], pts[(i + 1) % pts.len()])).collect();
        if sel.prims.contains(&id) {
            edges.extend(mine.iter().copied());
        }
        all.extend(mine);
    }
    // Two selected vertices that are neighbours.
    let whole = p.scope == Scope::File;
    edges.extend(all.into_iter().filter(|(a, b)| whole || (sel.vertices.contains(a) && sel.vertices.contains(b))));
    if edges.is_empty() {
        return Err(OpError::NothingSelected);
    }

    let n = p.fractions;
    let (mut edit, mut pieces) = (Edit::default(), 0usize);
    for (id, prim) in doc.prims() {
        let new: Vec<Prim> = match prim {
            Prim::Line { color, p } if edges.contains(&ek(p[0], p[1])) => {
                let chain: Vec<P3> = std::iter::once(p[0]).chain(cuts(p[0], p[1], n)).chain(std::iter::once(p[1])).collect();
                chain.windows(2).map(|s| Prim::Line { color: *color, p: [s[0], s[1]] }).collect()
            }
            Prim::Cond { color, p } if edges.contains(&ek(p[0], p[1])) => {
                let chain: Vec<P3> = std::iter::once(p[0]).chain(cuts(p[0], p[1], n)).chain(std::iter::once(p[1])).collect();
                chain.windows(2).map(|s| Prim::Cond { color: *color, p: [s[0], s[1], p[2], p[3]] }).collect()
            }
            Prim::Tri { .. } | Prim::Quad { .. } => {
                let c = prim.points();
                let m = c.len();
                if !(0..m).any(|i| edges.contains(&ek(c[i], c[(i + 1) % m]))) {
                    continue;
                }
                let mut poly = Vec::new();
                for i in 0..m {
                    let (a, b) = (c[i], c[(i + 1) % m]);
                    poly.push(a);
                    if edges.contains(&ek(a, b)) {
                        poly.extend(cuts(a, b, n));
                    }
                }
                triangulate(&poly, prim.color())
            }
            _ => continue,
        };
        if new.is_empty() {
            continue;
        }
        pieces += new.len();
        edit.replace(id, new);
    }
    Ok(OpResult { edit, report: Report { key: "op.split.done", counts: vec![edges.len(), pieces] } })
}

/// How many corners of `v` turn the other way than the first: none for a sound quad.
fn turned(v: &[P3; 4]) -> usize {
    let side = |i: usize| sub(v[(i + 1) % 4], v[i]);
    let normals: Vec<P3> = (0..4).map(|i| cross(side(i), side((i + 1) % 4))).collect();
    (1..4).filter(|&i| dot(normals[0], normals[i]) < 0.0).count()
}

fn hollow(v: &[P3; 4]) -> bool {
    matches!(turned(v), 1 | 3)
}

fn crossed(v: &[P3; 4]) -> bool {
    turned(v) == 2
}

/// A quad as two triangles; a concave quad is cut from its hollow corner, an hourglass (bow-tie)
/// quad at its crossing, as LDPE does.
pub(crate) fn split_quad(color: i32, v: &[P3; 4]) -> Vec<Prim> {
    let side = |i: usize| sub(v[(i + 1) % 4], v[i]);
    let normals: Vec<P3> = (0..4).map(|i| cross(side(i), side((i + 1) % 4))).collect();
    let against: Vec<usize> = (0..4).filter(|&i| dot(normals[0], normals[i]) < 0.0).collect();
    let t = |a: usize, b: usize, c: usize| Prim::Tri { color, p: [v[a], v[b], v[c]] };
    // one corner turning the other way than the three others: the quad is hollow there, and only the
    // diagonal from that corner lies inside it (`normals[i]` is the turn at corner `i + 1`)
    let hollow = match against.len() {
        1 => Some((against[0] + 1) % 4),
        3 => Some(1),
        _ => None,
    };
    if matches!(hollow, Some(1 | 3)) {
        return vec![t(1, 2, 3), t(3, 0, 1)];
    }
    match (against.len() == 2).then(|| against[0]) {
        Some(1) => vec![t(1, 0, 2), t(2, 3, 1)],
        Some(_) => vec![t(0, 1, 3), t(3, 2, 0)],
        None => vec![t(0, 1, 2), t(2, 3, 0)],
    }
}

pub fn split_quads(doc: &PartDoc, sel: &Selection, p: &SplitQuadsParams) -> Result<OpResult, OpError> {
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let chosen = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, Mesh::EPS));
    let mut edit = Edit::default();
    let mut n = 0usize;
    for (id, prim) in doc.prims() {
        let Prim::Quad { color, p: v } = prim else { continue };
        if chosen.as_ref().is_some_and(|c| !c.contains(&id)) || collinear(v) {
            continue;
        }
        let mut tris = split_quad(*color, v);
        // a sound quad was cut from its first corner to its third: the other way goes from the second to the fourth
        if p.other_diagonal && !hollow(v) && !crossed(v) {
            let t = |a: usize, b: usize, c: usize| Prim::Tri { color: *color, p: [v[a], v[b], v[c]] };
            tris = vec![t(1, 2, 3), t(3, 0, 1)];
        }
        edit.replace(id, tris);
        n += 1;
    }
    Ok(OpResult { edit, report: Report { key: "op.splitquads.done", counts: vec![n] } })
}
