//! Unificator: welds vertices that lie closer than a threshold to their average, then cleans up.
//!
//! Port of `VM17Unificator` from LDPartEditor (Copyright (c) 2012 - this year, Nils Schmidt, MIT),
//! "snap on vertices" mode. Vertices are visited in (x, y, z) order; each one that is not yet in a
//! group takes every later free vertex within the threshold, the group becomes its average rounded
//! to 6 decimals. All the file's primitives that used a moved vertex follow it (also those out of
//! scope), then the primitives that collapsed are dropped.
//!
//! Differences from LDPE: a quad that collapses to three distinct corners becomes a triangle
//! (LDPE keeps a quad with a repeated corner); a vertex already swallowed by a group never starts a
//! group of its own (LDPE lets it, and its first merge target is then overwritten).
//! Not ported: snapping to vertices inside sub-files (`Prim::Ref` contents are not read).

use super::{OpError, OpResult, Report, Scope};
use crate::math::{cross, norm, sub};
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnificatorParams {
    /// Vertices closer than this (LDU) are merged.
    pub vertex_threshold: f64,
    pub scope: Scope,
}

impl Default for UnificatorParams {
    fn default() -> Self {
        UnificatorParams { vertex_threshold: 0.005, scope: Scope::File }
    }
}

type Bits = [u64; 3];

fn bits(p: P3) -> Bits {
    // -0 and 0 are the same vertex.
    p.map(|v| if v == 0.0 { 0 } else { v.to_bits() })
}

fn round6(v: f64) -> f64 {
    let x = (v * 1e6).round() / 1e6;
    if x == 0.0 { 0.0 } else { x }
}

fn flat(p: &[P3]) -> bool {
    // Newell normal: zero for collinear points.
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let c = cross(p[i], p[(i + 1) % p.len()]);
        for k in 0..3 {
            n[k] += c[k];
        }
    }
    norm(n) < 1e-9
}

/// The primitive with its corners replaced, or `None` when nothing is left of it.
pub(super) fn collapse(prim: &Prim) -> Option<Prim> {
    match prim {
        Prim::Ref { .. } => Some(prim.clone()),
        Prim::Line { color, p } => (bits(p[0]) != bits(p[1])).then_some(Prim::Line { color: *color, p: *p }),
        Prim::Cond { color, p } => {
            let mut b: Vec<Bits> = p.iter().map(|q| bits(*q)).collect();
            b.sort_unstable();
            b.dedup();
            (b.len() == 4).then_some(Prim::Cond { color: *color, p: *p })
        }
        Prim::Tri { color, p } => {
            let distinct = bits(p[0]) != bits(p[1]) && bits(p[1]) != bits(p[2]) && bits(p[0]) != bits(p[2]);
            (distinct && !flat(p)).then_some(Prim::Tri { color: *color, p: *p })
        }
        Prim::Quad { color, p } => {
            let mut v: Vec<P3> = p.to_vec();
            let mut i = 0;
            while i < v.len() && v.len() > 2 {
                if bits(v[i]) == bits(v[(i + 1) % v.len()]) {
                    v.remove(i);
                } else {
                    i += 1;
                }
            }
            match v.len() {
                4 if !flat(&v) => Some(Prim::Quad { color: *color, p: [v[0], v[1], v[2], v[3]] }),
                3 if !flat(&v) => Some(Prim::Tri { color: *color, p: [v[0], v[1], v[2]] }),
                _ => None,
            }
        }
    }
}

pub fn unificator(doc: &PartDoc, sel: &Selection, p: &UnificatorParams) -> Result<OpResult, OpError> {
    if p.vertex_threshold <= 0.0 || !p.vertex_threshold.is_finite() {
        return Err(OpError::BadParam("vertex_threshold"));
    }
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let chosen = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, crate::partedit::adjacency::Mesh::EPS));
    let mut verts: Vec<P3> = Vec::new();
    for (id, prim) in doc.prims() {
        if matches!(prim, Prim::Ref { .. }) || chosen.as_ref().is_some_and(|c| !c.contains(&id)) {
            continue;
        }
        verts.extend(prim.points());
    }
    verts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2])));
    verts.dedup_by(|a, b| bits(*a) == bits(*b));

    let t2 = p.vertex_threshold * p.vertex_threshold;
    let mut target: HashMap<Bits, P3> = HashMap::new();
    let mut taken = vec![false; verts.len()];
    let mut merged = 0usize;
    for i in 0..verts.len() {
        if taken[i] {
            continue;
        }
        let mut group = vec![i];
        for j in i + 1..verts.len() {
            // Sorted by x: nothing further can be close.
            if verts[j][0] - verts[i][0] >= p.vertex_threshold {
                break;
            }
            if !taken[j] {
                let d = sub(verts[i], verts[j]);
                if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < t2 {
                    group.push(j);
                }
            }
        }
        if group.len() < 2 {
            continue;
        }
        let n = group.len() as f64;
        let avg = [0, 1, 2].map(|k| round6(group.iter().map(|&g| verts[g][k]).sum::<f64>() / n));
        for &g in &group {
            taken[g] = true;
            target.insert(bits(verts[g]), avg);
            merged += 1;
        }
    }

    let mut edit = Edit::default();
    let mut removed = 0usize;
    for (id, prim) in doc.prims() {
        let mut moved = prim.clone();
        if !matches!(moved, Prim::Ref { .. }) {
            for q in moved.points_mut() {
                if let Some(t) = target.get(&bits(*q)) {
                    *q = *t;
                }
            }
        }
        match collapse(&moved) {
            None => {
                edit.remove(id);
                removed += 1;
            }
            Some(n) if &n != prim => {
                if n.type_code() == prim.type_code() {
                    edit.set(id, n);
                } else {
                    edit.replace(id, vec![n]);
                }
            }
            Some(_) => {}
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.unificator.done", counts: vec![merged, removed] } })
}
