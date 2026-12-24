//! Merging: selected vertices go to one place.
//!
//! Port of `VM21Merger.merge` and `Merger.mergeTo` from LDPartEditor (Copyright (c) 2012 - this year,
//! Nils Schmidt, MIT). The vertices concerned are those of the selection (selected vertices, ends of
//! selected edges, corners of selected primitives). Every primitive of the file that uses a moved
//! vertex follows it, then the primitives that collapsed are dropped (as LDPE's identical vertex
//! remover does; a quad left with three distinct corners becomes a triangle).
//!
//! * `Average`: all of them to their mean.
//! * `Target(p)`: all of them to `p` (LDPE: « the last selected vertex », the caller knows which).
//! * `NearestVertex`: each to the nearest vertex outside the selection, never a conditional line's
//!   control point. (LDPE keeps the best distance from one origin vertex to the next; here each
//!   vertex looks for its own nearest.)
//! * `NearestEdge`, `NearestEdgeSplit`, `NearestFace`: each to the nearest point of the edges or
//!   faces that do not touch the selection; the split variant also cuts that edge there.
//! * `Along(d)`: each to the first face met going along `d`, left alone when there is none.

use super::tjunction::{edit_from_work, fix, Work};
use super::unificator::collapse;
use super::{OpError, OpResult, Report};
use crate::math::{add, cross, dot, norm, scale, sub};
use crate::partedit::adjacency::{key, Key, Mesh};
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MergeTo {
    Average,
    Target(P3),
    NearestVertex,
    NearestEdge,
    NearestEdgeSplit,
    NearestFace,
    Along(P3),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MergeParams {
    pub to: MergeTo,
}

impl Default for MergeParams {
    fn default() -> Self {
        MergeParams { to: MergeTo::Average }
    }
}

fn k(p: P3) -> Key {
    key(p, Mesh::EPS)
}

/// The nearest point of segment `a b` to `p`.
fn on_segment(p: P3, a: P3, b: P3) -> P3 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 < 1e-18 { 0.0 } else { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) };
    add(a, scale(ab, t))
}

/// The nearest point of triangle `a b c` to `p` (Ericson, Real-Time Collision Detection).
fn on_triangle(p: P3, a: P3, b: P3, c: P3) -> P3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add(b, scale(sub(c, b), w));
    }
    let n = cross(ab, ac);
    let l2 = dot(n, n);
    if l2 < 1e-18 {
        return a;
    }
    sub(p, scale(n, dot(sub(p, a), n) / l2))
}

/// Distance along `d` from `o` to triangle `a b c`, if the ray meets it (Moller-Trumbore).
fn ray_triangle(o: P3, d: P3, a: P3, b: P3, c: P3) -> Option<f64> {
    let (e1, e2) = (sub(b, a), sub(c, a));
    let h = cross(d, e2);
    let det = dot(e1, h);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = sub(o, a);
    let u = dot(s, h) / det;
    let q = cross(s, e1);
    let v = dot(d, q) / det;
    let t = dot(e2, q) / det;
    ((-1e-9..=1.0 + 1e-9).contains(&u) && v >= -1e-9 && u + v <= 1.0 + 1e-9 && t > 1e-9).then_some(t)
}

fn triangles(prim: &Prim) -> Vec<[P3; 3]> {
    match prim {
        Prim::Tri { p, .. } => vec![*p],
        Prim::Quad { p, .. } => vec![[p[0], p[1], p[2]], [p[2], p[3], p[0]]],
        _ => vec![],
    }
}

fn segments(prim: &Prim) -> Vec<(P3, P3)> {
    match prim {
        Prim::Line { p, .. } => vec![(p[0], p[1])],
        Prim::Cond { p, .. } => vec![(p[0], p[1])],
        Prim::Tri { p, .. } => (0..3).map(|i| (p[i], p[(i + 1) % 3])).collect(),
        Prim::Quad { p, .. } => (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect(),
        Prim::Ref { .. } => vec![],
    }
}

pub fn merge(doc: &PartDoc, sel: &Selection, p: &MergeParams) -> Result<OpResult, OpError> {
    let origin: BTreeSet<Key> = sel.points(doc, Mesh::EPS);
    if origin.is_empty() {
        return Err(OpError::NothingSelected);
    }
    // Position of each welded point, and whether it is anything but a conditional line's control point.
    let mut pos: BTreeMap<Key, P3> = BTreeMap::new();
    let mut usable: HashSet<Key> = HashSet::new();
    for (_, prim) in doc.prims() {
        if matches!(prim, Prim::Ref { .. }) {
            continue;
        }
        for (i, q) in prim.points().into_iter().enumerate() {
            pos.entry(k(q)).or_insert(q);
            if !(matches!(prim, Prim::Cond { .. }) && i >= 2) {
                usable.insert(k(q));
            }
        }
    }
    let origin: Vec<Key> = origin.into_iter().filter(|key| pos.contains_key(key)).collect();
    if origin.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let origin_set: HashSet<Key> = origin.iter().copied().collect();
    // Primitives that do not touch the selection: the only ones a vertex may snap to.
    let others: Vec<&Prim> = doc.prims().map(|(_, q)| q).filter(|q| !matches!(q, Prim::Ref { .. }) && !q.points().iter().any(|x| origin_set.contains(&k(*x)))).collect();

    let mut target: HashMap<Key, P3> = HashMap::new();
    match p.to {
        MergeTo::Average => {
            let n = origin.len() as f64;
            let avg = [0, 1, 2].map(|c| origin.iter().map(|o| pos[o][c]).sum::<f64>() / n);
            origin.iter().for_each(|o| {
                target.insert(*o, avg);
            });
        }
        MergeTo::Target(t) => origin.iter().for_each(|o| {
            target.insert(*o, t);
        }),
        MergeTo::NearestVertex => {
            for o in &origin {
                let best = pos.iter().filter(|(c, _)| !origin_set.contains(*c) && usable.contains(*c)).map(|(_, q)| (norm(sub(*q, pos[o])), *q)).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, q)) = best {
                    target.insert(*o, q);
                }
            }
        }
        MergeTo::NearestEdge | MergeTo::NearestEdgeSplit => {
            let segs: Vec<(P3, P3)> = others.iter().flat_map(|q| segments(q)).collect();
            for o in &origin {
                let best = segs.iter().map(|(a, b)| on_segment(pos[o], *a, *b)).map(|q| (norm(sub(q, pos[o])), q)).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, q)) = best {
                    target.insert(*o, q);
                }
            }
        }
        MergeTo::NearestFace => {
            let tris: Vec<[P3; 3]> = others.iter().flat_map(|q| triangles(q)).collect();
            for o in &origin {
                let best = tris.iter().map(|t| on_triangle(pos[o], t[0], t[1], t[2])).map(|q| (norm(sub(q, pos[o])), q)).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, q)) = best {
                    target.insert(*o, q);
                }
            }
        }
        MergeTo::Along(d) => {
            if norm(d) < 1e-12 {
                return Err(OpError::BadParam("direction"));
            }
            let tris: Vec<[P3; 3]> = others.iter().flat_map(|q| triangles(q)).collect();
            for o in &origin {
                let best = tris.iter().filter_map(|t| ray_triangle(pos[o], d, t[0], t[1], t[2])).min_by(f64::total_cmp);
                if let Some(t) = best {
                    target.insert(*o, add(pos[o], scale(d, t)));
                }
            }
        }
    }
    if target.is_empty() {
        return Err(OpError::NothingSelected);
    }

    let moved = target.iter().filter(|(c, to)| pos[*c] != **to).count();
    let mut touched: HashSet<u64> = HashSet::new();
    let mut work: Vec<Work> = Vec::new();
    for (id, prim) in doc.prims() {
        let mut new = prim.clone();
        if !matches!(new, Prim::Ref { .. }) {
            for q in new.points_mut() {
                if let Some(to) = target.get(&k(*q)) {
                    if *q != *to {
                        touched.insert(id);
                    }
                    *q = *to;
                }
            }
        }
        if let Some(n) = collapse(&new) {
            work.push(Work { origin: id, prim: n });
        }
    }
    let mut split = 0;
    if p.to == MergeTo::NearestEdgeSplit {
        let (w, _, s) = fix(work, 1e-6, Some(&touched), None);
        work = w;
        split = s;
    }
    let removed = doc.prims().count() - work.iter().map(|w| w.origin).collect::<HashSet<_>>().len();
    Ok(OpResult { edit: edit_from_work(doc, work), report: Report { key: "op.merge.done", counts: vec![moved, removed, split] } })
}
