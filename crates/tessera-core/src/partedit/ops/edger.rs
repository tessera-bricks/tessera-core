//! Edger2: draws the edge lines and conditional lines a part needs, from the angle between faces.
//!
//! Port of `VM06Edger2` from LDPartEditor (Copyright (c) 2012 - this year, Nils Schmidt, MIT).
//! For each edge shared by two faces, the angle `a` between them decides (thresholds `af <= ac <= ae`):
//! `a <= af` nothing, `af < a <= ac` a conditional line, `ac < a <= ae` a conditional line and an
//! edge line, above `ae` an edge line. Edges that already carry a line or a conditional line are
//! left alone; nothing is ever replaced.
//!
//! Differences from LDPE, on purpose:
//! - « Diagonals of warped quads » follows its checkbox in every scope (LDPE ignores it in two of
//!   its three scopes).
//! - Faces of sub-files are not looked into (LDPE's « All data » scope does); the facets of this
//!   file are the « No Subfile Facets » scope.

use super::{OpError, OpResult, Report, Scope};
use crate::math::{cross, dot, norm, sub};
use crate::partedit::adjacency::Welder;
use crate::partedit::bfc::Winding;
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::{HashMap, HashSet};

/// Which edges to treat, by how many faces share them (LDPE: « unmatched mode »).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Unmatched {
    /// Edges shared by two faces or more, and the open edges too.
    Both,
    /// Only the edges shared by two faces or more.
    #[default]
    Matched,
    /// Only the open edges (one face), as red lines.
    OnlyOpen,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgerParams {
    /// Points closer than this (LDU) are one point.
    pub equal_distance: f64,
    /// At most this angle (degrees): no line.
    pub af: f64,
    /// Up to this angle: conditional line only.
    pub ac: f64,
    /// Up to this angle: conditional line and edge line; above: edge line only.
    pub ae: f64,
    /// Angle from 0 to 180 taking the winding into account (a convex and a concave corner differ),
    /// instead of 0 to 90.
    pub extended_range: bool,
    /// Also put a conditional line on the diagonal of each quad that is not flat.
    pub condline_on_quads: bool,
    pub unmatched: Unmatched,
    pub scope: Scope,
}

impl Default for EdgerParams {
    fn default() -> Self {
        EdgerParams { equal_distance: 0.001, af: 0.1, ac: 60.0, ae: 60.0, extended_range: false, condline_on_quads: false, unmatched: Unmatched::Matched, scope: Scope::File }
    }
}

/// A triangle or quad with the cluster of each corner.
struct Facet {
    id: u64,
    p: Vec<P3>,
    c: Vec<usize>,
    winding: Winding,
}

#[derive(Default)]
struct EdgeInfo {
    count: usize,
    /// Original end points of the first face that has this edge.
    first: [P3; 2],
}

fn normal(a: P3, b: P3, c: P3) -> P3 {
    // LDPE's `Vector3d.getNormal(a, b, c)`: (a - b) x (c - b).
    cross(sub(a, b), sub(c, b))
}

fn angle(n1: P3, n2: P3) -> f64 {
    let (l1, l2) = (norm(n1), norm(n2));
    if l1 < 1e-12 || l2 < 1e-12 {
        return f64::NAN;
    }
    (dot(n1, n2) / (l1 * l2)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Normal of a face at an edge, and the corner opposite the edge (its control point), as LDPE takes
/// them: a triangle has one normal; a quad takes the corner next to the edge.
fn side(f: &Facet, a: usize, b: usize) -> Option<(P3, P3)> {
    let rest: Vec<usize> = (0..f.c.len()).filter(|&i| f.c[i] != a && f.c[i] != b).collect();
    if rest.is_empty() {
        return None;
    }
    let p = &f.p;
    if p.len() == 3 {
        return Some((normal(p[2], p[0], p[1]), p[rest[0]]));
    }
    let has = |i: usize| rest.contains(&i);
    Some(if has(0) && has(1) {
        (normal(p[2], p[3], p[0]), p[0])
    } else if has(1) && has(2) {
        (normal(p[3], p[0], p[1]), p[1])
    } else if has(2) && has(3) {
        (normal(p[0], p[1], p[2]), p[2])
    } else {
        (normal(p[1], p[2], p[3]), p[3])
    })
}

pub fn edger2(doc: &PartDoc, sel: &Selection, p: &EdgerParams) -> Result<OpResult, OpError> {
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    if !(p.af <= p.ac && p.ac <= p.ae) {
        return Err(OpError::BadParam("thresholds"));
    }
    let windings = doc.windings();
    let mut w = Welder::new(p.equal_distance);
    let mut facets = Vec::new();
    let mut present: HashSet<(usize, usize)> = HashSet::new();
    let ordered = |a: usize, b: usize| if a <= b { (a, b) } else { (b, a) };
    for (id, prim) in doc.prims() {
        match prim {
            Prim::Tri { p, .. } => {
                let c = p.iter().map(|q| w.weld(*q)).collect();
                facets.push(Facet { id, p: p.to_vec(), c, winding: windings[&id] });
            }
            Prim::Quad { p, .. } => {
                let c = p.iter().map(|q| w.weld(*q)).collect();
                facets.push(Facet { id, p: p.to_vec(), c, winding: windings[&id] });
            }
            Prim::Line { p, .. } => {
                let (a, b) = (w.weld(p[0]), w.weld(p[1]));
                present.insert(ordered(a, b));
            }
            Prim::Cond { p, .. } => {
                let (a, b) = (w.weld(p[0]), w.weld(p[1]));
                present.insert(ordered(a, b));
            }
            Prim::Ref { .. } => {}
        }
    }
    let selected: HashSet<u64> = sel.prims.iter().copied().collect();
    let in_scope = |f: &Facet| p.scope == Scope::File || selected.contains(&f.id);

    let mut edit = Edit::default();
    let (mut conds, mut lines, mut already) = (0usize, 0usize, HashSet::new());
    let add = |edit: &mut Edit, kind: u8, color: i32, pts: &[P3], conds: &mut usize, lines: &mut usize| {
        if kind == 5 {
            edit.add(Prim::Cond { color, p: [pts[0], pts[1], pts[2], pts[3]] });
            *conds += 1;
        } else {
            edit.add(Prim::Line { color, p: [pts[0], pts[1]] });
            *lines += 1;
        }
    };
    // What to draw for an angle: (conditional line, edge line, colour of the edge line).
    let verdict = |a: f64| -> (bool, bool, i32) {
        if a <= p.af {
            (false, false, 24)
        } else if a > p.af && a <= p.ac {
            (true, false, 24)
        } else if a > p.ac && a <= p.ae {
            (true, true, 2) // LDPE draws the edge line of the mixed band in green, as a flag
        } else {
            (false, true, 24)
        }
    };
    let angle_of = |f1: &Facet, n1: P3, f2: &Facet, n2: P3| -> f64 {
        let flip = |f: &Facet, n: P3| if p.extended_range && f.winding == Winding::Ccw { [-n[0], -n[1], -n[2]] } else { n };
        let a = angle(flip(f1, n1), flip(f2, n2));
        if p.extended_range || a.is_nan() || a <= 90.0 { a } else { 180.0 - a }
    };

    // Diagonal of every quad that is not flat.
    if p.condline_on_quads {
        for f in facets.iter().filter(|f| f.p.len() == 4 && in_scope(f)) {
            if f.c[0] == f.c[2] || present.contains(&ordered(f.c[0], f.c[2])) {
                continue;
            }
            let (q, flip) = (&f.p, p.extended_range && f.winding == Winding::Ccw);
            let (mut n1, mut n2) = (normal(q[2], q[0], q[1]), normal(q[0], q[1], q[3]));
            if flip {
                n1 = [-n1[0], -n1[1], -n1[2]];
                n2 = [-n2[0], -n2[1], -n2[2]];
            }
            let mut a = angle(n1, n2);
            if !p.extended_range && !a.is_nan() && a > 90.0 {
                a = 180.0 - a;
            }
            let distinct = f.c.iter().collect::<HashSet<_>>().len() == 4;
            let (cond, edge, color) = verdict(a);
            if cond && distinct {
                add(&mut edit, 5, 24, &[q[0], q[2], q[1], q[3]], &mut conds, &mut lines);
            }
            if edge {
                add(&mut edit, 2, color, &[q[0], q[2]], &mut conds, &mut lines);
            }
        }
    }

    // Edges of the faces, with how many faces share each.
    let mut table: HashMap<(usize, usize), EdgeInfo> = HashMap::new();
    let mut order: Vec<(usize, usize)> = Vec::new();
    for f in &facets {
        let n = f.c.len();
        for i in 0..n {
            let (a, b) = (f.c[i], f.c[(i + 1) % n]);
            let k = ordered(a, b);
            if a == b || present.contains(&k) {
                continue;
            }
            let e = table.entry(k).or_insert_with(|| {
                order.push(k);
                EdgeInfo { count: 0, first: [f.p[i], f.p[(i + 1) % n]] }
            });
            e.count += 1;
        }
    }
    // The edges of a selection: those of the selected faces.
    let wanted: Option<HashSet<(usize, usize)>> = (p.scope == Scope::Selection).then(|| {
        facets.iter().filter(|f| in_scope(f)).flat_map(|f| (0..f.c.len()).map(move |i| ordered(f.c[i], f.c[(i + 1) % f.c.len()]))).collect()
    });

    for k in &order {
        if wanted.as_ref().is_some_and(|w| !w.contains(k)) || !already.insert(*k) {
            continue;
        }
        let info = &table[k];
        if info.count > 1 {
            if p.unmatched == Unmatched::OnlyOpen {
                continue;
            }
            let (ra, rb) = (w.rep(k.0), w.rep(k.1));
            // Faces having both ends, as LDPE finds them (a quad's diagonal counts too).
            let common: Vec<&Facet> = facets.iter().filter(|f| f.c.contains(&k.0) && f.c.contains(&k.1)).collect();
            if common.len() == 2 {
                let (Some((n1, v3)), Some((n2, v4))) = (side(common[0], k.0, k.1), side(common[1], k.0, k.1)) else { continue };
                let (cond, edge, color) = verdict(angle_of(common[0], n1, common[1], n2));
                if cond && [ra, rb, v3, v4].iter().enumerate().all(|(i, a)| [ra, rb, v3, v4].iter().skip(i + 1).all(|b| a != b)) {
                    add(&mut edit, 5, 24, &[ra, rb, v3, v4], &mut conds, &mut lines);
                }
                if edge {
                    add(&mut edit, 2, color, &[ra, rb], &mut conds, &mut lines);
                }
            } else {
                add(&mut edit, 2, 24, &[ra, rb], &mut conds, &mut lines);
            }
        } else if p.unmatched != Unmatched::Matched {
            add(&mut edit, 2, 4, &info.first, &mut conds, &mut lines);
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.edger2.done", counts: vec![conds, lines] } })
}
