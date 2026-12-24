//! T-junction fixer: a vertex that lies on the inside of another surface's edge is joined to it.
//!
//! Port of the idea of `VM22TJunctionFixer` + `merge(NEAREST_EDGE_SPLIT)` + `split` from
//! LDPartEditor (Copyright (c) 2012 - this year, Nils Schmidt, MIT). A corner of a triangle or quad
//! that sits within `distance` of the interior of an edge of another surface is moved onto that edge
//! and the surface is split there: a triangle `a b c` at `p` on `a b` gives `a p c` and `p b c`; a
//! quad `v1 v2 v3 v4` at `p` on `v1 v2` gives `v4 v1 p`, `p v2 v4` and `v2 v3 v4` (as LDPE). Lines and
//! conditional lines drawn along the split edge are split too. With several corners on one edge the
//! pieces are chained.
//!
//! Differences from LDPE: the candidate test is geometric (distance to the edge interior), where
//! LDPE first counts the surfaces around the vertex; LDPE's « merge everything » mode, which snaps
//! whatever is nearest at any distance, is not offered; LDPE runs the Rectifier on the new
//! triangles afterwards, here the caller chooses to.

use super::{OpError, OpResult, Report, Scope};
use crate::math::{add, dot, norm, scale, sub};
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TJunctionParams {
    /// How far (LDU) a corner may be from the edge to count as on it.
    pub distance: f64,
    /// `false`: only count them, the edit is empty.
    pub fix: bool,
    /// `Selection`: only the corners of the selected primitives are looked at.
    pub scope: Scope,
}

impl Default for TJunctionParams {
    fn default() -> Self {
        TJunctionParams { distance: 0.001, fix: true, scope: Scope::File }
    }
}

const MAX_PASSES: usize = 16;

/// A primitive in progress, and the primitive of the document it comes from.
pub(super) struct Work {
    pub origin: u64,
    pub prim: Prim,
}

fn edge_of(p: &Prim, e: usize) -> Option<(P3, P3)> {
    match p {
        Prim::Tri { p, .. } => Some((p[e], p[(e + 1) % 3])),
        Prim::Quad { p, .. } => Some((p[e], p[(e + 1) % 4])),
        _ => None,
    }
}

fn same(a: P3, b: P3, tol: f64) -> bool {
    norm(sub(a, b)) <= tol
}

/// Where `v` falls on the interior of segment `a b`: the parameter and the point, if it is within `tol`.
fn on_edge(v: P3, a: P3, b: P3, tol: f64) -> Option<(f64, P3)> {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    if len2 < 1e-18 {
        return None;
    }
    let t = dot(sub(v, a), ab) / len2;
    let q = add(a, scale(ab, t));
    let end = tol / len2.sqrt(); // keep clear of the end points, in parameter units
    (t > end && t < 1.0 - end && norm(sub(v, q)) <= tol && !same(v, a, tol) && !same(v, b, tol)).then_some((t, q))
}

struct Event {
    prim: usize,
    edge: usize,
    t: f64,
    at: P3,
    from: P3,
}

/// The corners of the surfaces within `tol` of the inside of another surface's edge, as if every
/// corner were tried against every edge in file order. The corners are sorted along the axis the
/// part is widest on, so that each edge only meets those beside it.
fn find(work: &[Work], tol: f64, only: Option<&HashSet<u64>>) -> Vec<Event> {
    let surfaces: Vec<usize> = (0..work.len()).filter(|&i| matches!(work[i].prim, Prim::Tri { .. } | Prim::Quad { .. })).collect();
    // (surface, corner, position)
    let mut corners: Vec<(usize, usize, P3)> = Vec::new();
    for &s in &surfaces {
        if only.is_some_and(|o| !o.contains(&work[s].origin)) {
            continue;
        }
        corners.extend(work[s].prim.points().into_iter().enumerate().map(|(i, p)| (s, i, p)));
    }
    let extent = |k: usize| corners.iter().map(|c| c.2[k]).fold(f64::NEG_INFINITY, f64::max) - corners.iter().map(|c| c.2[k]).fold(f64::INFINITY, f64::min);
    let axis = (0..3).max_by(|&a, &b| extent(a).total_cmp(&extent(b))).unwrap_or(0);
    corners.sort_by(|a, b| a.2[axis].total_cmp(&b.2[axis]));
    // by (corner surface, corner, edge surface, edge): the order they are taken in
    let mut found: Vec<([usize; 4], f64, P3, P3)> = Vec::new();
    for &t in &surfaces {
        for e in 0..work[t].prim.points().len() {
            let Some((a, b)) = edge_of(&work[t].prim, e) else { continue };
            let lo: P3 = std::array::from_fn(|k| a[k].min(b[k]) - tol);
            let hi: P3 = std::array::from_fn(|k| a[k].max(b[k]) + tol);
            let first = corners.partition_point(|c| c.2[axis] < lo[axis]);
            for &(s, i, v) in corners[first..].iter().take_while(|c| c.2[axis] <= hi[axis]) {
                if s == t || (0..3).any(|k| v[k] < lo[k] || v[k] > hi[k]) {
                    continue;
                }
                if let Some((param, at)) = on_edge(v, a, b, tol) {
                    found.push(([s, i, t, e], param, at, v));
                }
            }
        }
    }
    found.sort_by_key(|f| f.0);
    // one event for corners falling on the same place of an edge: the first in file order
    let mut taken: HashMap<(usize, usize), Vec<f64>> = HashMap::new();
    let mut out = Vec::new();
    for ([_, _, t, e], param, at, from) in found {
        let places = taken.entry((t, e)).or_default();
        if !places.iter().any(|p| (p - param).abs() < 1e-9) {
            places.push(param);
            out.push(Event { prim: t, edge: e, t: param, at, from });
        }
    }
    out
}

fn tri(color: i32, a: P3, b: P3, c: P3) -> Prim {
    Prim::Tri { color, p: [a, b, c] }
}

fn whole(doc: &PartDoc) -> Vec<Work> {
    doc.prims().map(|(id, prim)| Work { origin: id, prim: prim.clone() }).collect()
}

/// The surfaces with the corner of another one on the inside of an edge, in file order.
pub fn tjunctions(doc: &PartDoc, distance: f64) -> Vec<u64> {
    let work = whole(doc);
    let found: std::collections::BTreeSet<usize> = find(&work, distance.max(1e-6), None).iter().map(|e| e.prim).collect();
    found.into_iter().map(|i| work[i].origin).collect()
}

/// Joins the corners lying on the edges of surface `id`, and leaves the other junctions alone.
pub fn tjunction_of(doc: &PartDoc, id: u64, distance: f64) -> OpResult {
    let (work, found, split_prims) = fix(whole(doc), distance.max(1e-6), None, Some(id));
    OpResult { edit: edit_from_work(doc, work), report: Report { key: "op.tjunction.done", counts: vec![found, split_prims] } }
}

pub fn tjunction(doc: &PartDoc, sel: &Selection, p: &TJunctionParams) -> Result<OpResult, OpError> {
    if p.distance < 0.0 || !p.distance.is_finite() {
        return Err(OpError::BadParam("distance"));
    }
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let tol = p.distance.max(1e-6);
    let only = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, crate::partedit::adjacency::Mesh::EPS).into_iter().collect::<HashSet<u64>>());
    let work = whole(doc);

    if !p.fix {
        let found = find(&work, tol, only.as_ref()).len();
        return Ok(OpResult { edit: Edit::default(), report: Report { key: "op.tjunction.done", counts: vec![found, 0] } });
    }

    let (work, found, split_prims) = fix(work, tol, only.as_ref(), None);
    Ok(OpResult { edit: edit_from_work(doc, work), report: Report { key: "op.tjunction.done", counts: vec![found, split_prims] } })
}

/// Joins every corner found within `tol` of another surface's edge, pass after pass.
/// Returns the new list, the corners joined and the surfaces split.
/// `edges_of`: only the edges of that surface are joined.
pub(super) fn fix(mut work: Vec<Work>, tol: f64, only: Option<&HashSet<u64>>, edges_of: Option<u64>) -> (Vec<Work>, usize, usize) {
    let (mut found, mut split_prims) = (0usize, 0usize);
    for _ in 0..MAX_PASSES {
        let mut all = find(&work, tol, only);
        if let Some(id) = edges_of {
            all.retain(|e| work[e.prim].origin == id);
        }
        if all.is_empty() {
            break;
        }
        // One edge per surface per pass: the others are looked at again on the new pieces.
        let mut chosen: BTreeMap<usize, usize> = BTreeMap::new();
        for e in &all {
            chosen.entry(e.prim).or_insert(e.edge);
        }
        let events: Vec<&Event> = all.iter().filter(|e| chosen[&e.prim] == e.edge).collect();
        found += events.len();
        // The corners join the edges.
        let moves: Vec<(P3, P3)> = events.iter().filter(|e| !same(e.from, e.at, 1e-9)).map(|e| (e.from, e.at)).collect();
        for w in work.iter_mut() {
            for q in w.prim.points_mut() {
                if let Some((_, to)) = moves.iter().find(|(f, _)| same(*f, *q, 1e-9)) {
                    *q = *to;
                }
            }
        }
        let mut by_edge: HashMap<(usize, usize), Vec<(f64, P3)>> = HashMap::new();
        for e in &events {
            by_edge.entry((e.prim, e.edge)).or_default().push((e.t, e.at));
        }
        // Lines drawn along a split edge, by (end, end).
        let mut along: Vec<((P3, P3), Vec<P3>)> = Vec::new();
        let mut next: Vec<Work> = Vec::new();
        for (i, w) in work.iter().enumerate() {
            let Some(&e) = chosen.get(&i) else { continue };
            let mut pts = by_edge[&(i, e)].clone();
            pts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let pts: Vec<P3> = pts.into_iter().map(|x| x.1).collect();
            let (a, b) = edge_of(&w.prim, e).unwrap();
            along.push(((a, b), pts.clone()));
            let color = w.prim.color();
            let pieces: Vec<Prim> = match &w.prim {
                Prim::Tri { p, .. } => {
                    let c = p[(e + 2) % 3];
                    let chain: Vec<P3> = std::iter::once(a).chain(pts).chain(std::iter::once(b)).collect();
                    chain.windows(2).map(|s| tri(color, s[0], s[1], c)).collect()
                }
                Prim::Quad { p, .. } => {
                    let (v1, v2, v3, v4) = (p[e], p[(e + 1) % 4], p[(e + 2) % 4], p[(e + 3) % 4]);
                    let chain: Vec<P3> = std::iter::once(v1).chain(pts).chain(std::iter::once(v2)).collect();
                    let mut out = vec![tri(color, v4, chain[0], chain[1])];
                    for s in chain[1..].windows(2) {
                        out.push(tri(color, s[0], s[1], v4));
                    }
                    out.push(tri(color, v2, v3, v4));
                    out
                }
                _ => unreachable!(),
            };
            split_prims += 1;
            for prim in pieces {
                next.push(Work { origin: w.origin, prim });
            }
        }
        let mut rebuilt: Vec<Work> = Vec::new();
        let replaced: HashSet<usize> = chosen.keys().copied().collect();
        let mut pieces = next.into_iter();
        for (i, w) in work.into_iter().enumerate() {
            if replaced.contains(&i) {
                let n = match &w.prim {
                    Prim::Tri { .. } => by_edge[&(i, chosen[&i])].len() + 1,
                    _ => by_edge[&(i, chosen[&i])].len() + 2,
                };
                rebuilt.extend(pieces.by_ref().take(n));
                continue;
            }
            // Lines along the split edge, in either direction.
            let cut = |a: P3, b: P3| -> Option<Vec<P3>> {
                along.iter().find_map(|((x, y), pts)| {
                    if same(a, *x, 1e-9) && same(b, *y, 1e-9) {
                        Some(pts.clone())
                    } else if same(a, *y, 1e-9) && same(b, *x, 1e-9) {
                        Some(pts.iter().rev().copied().collect())
                    } else {
                        None
                    }
                })
            };
            match &w.prim {
                Prim::Line { color, p } => match cut(p[0], p[1]) {
                    Some(pts) => {
                        let chain: Vec<P3> = std::iter::once(p[0]).chain(pts).chain(std::iter::once(p[1])).collect();
                        rebuilt.extend(chain.windows(2).map(|s| Work { origin: w.origin, prim: Prim::Line { color: *color, p: [s[0], s[1]] } }));
                    }
                    None => rebuilt.push(w),
                },
                Prim::Cond { color, p } => match cut(p[0], p[1]) {
                    Some(pts) => {
                        let chain: Vec<P3> = std::iter::once(p[0]).chain(pts).chain(std::iter::once(p[1])).collect();
                        rebuilt.extend(chain.windows(2).map(|s| Work { origin: w.origin, prim: Prim::Cond { color: *color, p: [s[0], s[1], p[2], p[3]] } }));
                    }
                    None => rebuilt.push(w),
                },
                _ => rebuilt.push(w),
            }
        }
        work = rebuilt;
    }

    (work, found, split_prims)
}

/// The edit that turns the document into `work`.
pub(super) fn edit_from_work(doc: &PartDoc, work: Vec<Work>) -> Edit {
    let mut edit = Edit::default();
    let mut groups: BTreeMap<u64, Vec<Prim>> = BTreeMap::new();
    for w in work {
        groups.entry(w.origin).or_default().push(w.prim);
    }
    for (id, prim) in doc.prims() {
        let Some(now) = groups.get(&id) else {
            edit.remove(id);
            continue;
        };
        if now.len() == 1 && &now[0] == prim {
            continue;
        }
        if now.len() == 1 && now[0].type_code() == prim.type_code() {
            edit.set(id, now[0].clone());
        } else {
            edit.replace(id, now.clone());
        }
    }
    edit
}
