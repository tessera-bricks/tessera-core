//! Rectifier: pairs triangles into quads, and quads into `rect` primitives.
//!
//! Port of `VM04Rectifier` from LDPartEditor (Copyright (c) 2012 - this year, Nils Schmidt, MIT).
//! Triangles that share an edge, have the same colour, lie in one plane (within `max_angle`) and make
//! a convex quad with no corner near 0 or 180 degrees are replaced by that quad; of several
//! candidates the one whose diagonals are closest in length wins. Optionally a parallelogram that
//! carries edge lines on some of its sides becomes a reference to `rect.dat`, `rect1.dat`,
//! `rect2a.dat`, `rect2p.dat` or `rect3.dat` (the primitive with the matching sides drawn), and
//! those edge lines are removed.
//!
//! Quirks kept on purpose: a conditional line on the 2nd, 3rd or 4th side of a quad always blocks
//! the conversion to a rect (LDPE's operator precedence), and when two parallelograms share a side
//! the first one takes its edge line.
//! Not kept: a corner angle that is not a number (a zero-length side) fails the test, in LDPE it
//! passes.

use super::{OpError, OpResult, Report, Scope};
use crate::math::{cross, det, dot, norm, sub, Mat};
use crate::partedit::adjacency::Welder;
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::{HashMap, HashSet};

/// Smallest and largest corner angle (degrees) of a quad LDPE accepts (`Threshold`).
const CORNER_MIN: f64 = 0.025;
const CORNER_MAX: f64 = 179.9;
const SINGULARITY: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectifierParams {
    /// Triangles whose planes differ by at most this many degrees may become a quad.
    pub max_angle: f64,
    /// Show the result: new quads yellow (14), new rects blue (1).
    pub colourise: bool,
    /// Pair triangles into quads.
    pub pair_triangles: bool,
    /// Turn parallelograms with edge lines into rect primitives.
    pub to_rect: bool,
    /// Do not make a rect when a quad has conditional lines next to it (see the quirk above).
    pub no_rect_on_adjacent_condlines: bool,
    /// Make a rect only if its matrix has no decimals, or is a plain permutation of the axes.
    pub no_decimals_in_rect: bool,
    pub scope: Scope,
}

impl Default for RectifierParams {
    fn default() -> Self {
        RectifierParams { max_angle: 0.95, colourise: false, pair_triangles: true, to_rect: false, no_rect_on_adjacent_condlines: true, no_decimals_in_rect: true, scope: Scope::File }
    }
}

/// Lines by the clusters of their two end points.
type Lines = HashMap<(usize, usize), Vec<u64>>;

struct Facet {
    id: u64,
    color: i32,
    p: Vec<P3>,
    c: Vec<usize>,
}

fn ang(u: P3, v: P3) -> f64 {
    let (a, b) = (norm(u), norm(v));
    if a < 1e-12 || b < 1e-12 {
        return f64::NAN;
    }
    (dot(u, v) / (a * b)).clamp(-1.0, 1.0).acos().to_degrees()
}

fn corner_ok(a: f64) -> bool {
    (CORNER_MIN..=CORNER_MAX).contains(&a) // NaN fails
}

/// LDPE's `Vector3d.getNormal`-free normal of a triangle: (p3 - p1) x (p2 - p1).
fn tri_normal(p: &[P3]) -> P3 {
    cross(sub(p[2], p[0]), sub(p[1], p[0]))
}

fn text(v: f64) -> String {
    let s = format!("{v:.6}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".into() } else { t.into() }
}

fn axis(v: P3) -> Option<usize> {
    let z = |x: f64| x.abs() < 1e-9;
    match (z(v[0]), z(v[1]), z(v[2])) {
        (false, true, true) => Some(0),
        (true, false, true) => Some(1),
        (true, true, false) => Some(2),
        _ => None,
    }
}

/// LDPE's `repair`: a rect's Y axis (its normal) is scaled to unit length, by a signed axis vector,
/// so the matrix reads cleanly.
fn repair(m: &mut Mat) {
    let q = [m[1], m[5], m[9]];
    if (norm(q) - 1.0).abs() <= 1e-6 {
        return;
    }
    let mut tried = *m;
    for k in 0..3 {
        tried = *m;
        // k = 0 puts the Y axis on Y, 1 on X, 2 on Z, keeping the sign that component had.
        let on = [1usize, 0, 2][k];
        let sign = if q[on] < 0.0 { -1.0 } else { 1.0 };
        let mut v = [0.0; 3];
        v[on] = sign;
        (tried[1], tried[5], tried[9]) = (v[0], v[1], v[2]);
        if det(&tried).abs() >= SINGULARITY {
            break;
        }
    }
    *m = tried;
}

/// Which `rect*.dat` and how many turns of the corners, from the sides that carry an edge line
/// (bit 0: side 0-1, bit 1: side 1-2, bit 2: 2-3, bit 3: 3-0). `None` when there is none.
fn rect_for(flags: u8) -> Option<(&'static str, usize)> {
    Some(match flags {
        1 => ("rect1.dat", 3),
        2 => ("rect1.dat", 0),
        4 => ("rect1.dat", 1),
        8 => ("rect1.dat", 2),
        3 => ("rect2a.dat", 3),
        6 => ("rect2a.dat", 0),
        12 => ("rect2a.dat", 1),
        9 => ("rect2a.dat", 2),
        5 => ("rect2p.dat", 0),
        10 => ("rect2p.dat", 1),
        7 => ("rect3.dat", 3),
        14 => ("rect3.dat", 0),
        13 => ("rect3.dat", 1),
        11 => ("rect3.dat", 2),
        15 => ("rect.dat", 0),
        _ => return None,
    })
}

pub fn rectifier(doc: &PartDoc, sel: &Selection, p: &RectifierParams) -> Result<OpResult, OpError> {
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let mut w = Welder::new(1e-6);
    let mut facets: Vec<Facet> = Vec::new();
    // Lines of type 2 and 5 by their (ordered) end clusters, in file order.
    let (mut lines, mut conds): (Lines, Lines) = Default::default();
    let key = |a: usize, b: usize| if a <= b { (a, b) } else { (b, a) };
    for (id, prim) in doc.prims() {
        match prim {
            Prim::Tri { color, p } => {
                let c = p.iter().map(|q| w.weld(*q)).collect();
                facets.push(Facet { id, color: *color, p: p.to_vec(), c });
            }
            Prim::Quad { color, p } => {
                let c = p.iter().map(|q| w.weld(*q)).collect();
                facets.push(Facet { id, color: *color, p: p.to_vec(), c });
            }
            Prim::Line { p, .. } => lines.entry(key(w.weld(p[0]), w.weld(p[1]))).or_default().push(id),
            Prim::Cond { p, .. } => conds.entry(key(w.weld(p[0]), w.weld(p[1]))).or_default().push(id),
            Prim::Ref { .. } => {}
        }
    }
    // Faces having both ends of a pair of corners (a quad's diagonals count, as in LDPE).
    let mut common: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, f) in facets.iter().enumerate() {
        for a in 0..f.c.len() {
            for b in a + 1..f.c.len() {
                if f.c[a] != f.c[b] {
                    let v = common.entry(key(f.c[a], f.c[b])).or_default();
                    if !v.contains(&i) {
                        v.push(i);
                    }
                }
            }
        }
    }
    let selected: HashSet<u64> = sel.prims.iter().copied().collect();
    let in_scope = |f: &Facet| p.scope == Scope::File || selected.contains(&f.id);

    let mut edit = Edit::default();
    let (mut tris_paired, mut conds_deleted, mut rects, mut lines_deleted) = (0usize, 0usize, 0usize, 0usize);
    let mut ignore: HashSet<usize> = HashSet::new();
    let mut deleted_lines: HashSet<u64> = HashSet::new();
    let mut deleted_conds: HashSet<u64> = HashSet::new();

    for fi in 0..facets.len() {
        let f = &facets[fi];
        if !in_scope(f) || ignore.contains(&fi) {
            continue;
        }
        // The quad this surface is, or becomes: corners, clusters, colour, and the two triangles it replaces.
        let mut quad: Option<(Vec<P3>, Vec<usize>, i32)> = None;
        let mut replaced: Option<(u64, u64)> = None;

        if f.p.len() == 3 && p.pair_triangles {
            let mut best: Option<(usize, usize, f64)> = None; // (other triangle, edge, ratio)
            let mut best_in_selection = false;
            let sides = [(0, 1), (0, 2), (1, 2)];
            for &(a, b) in &sides {
                let Some(cf) = common.get(&key(f.c[a], f.c[b])) else { continue };
                if cf.len() != 2 || cf.iter().any(|&i| facets[i].p.len() != 3 || ignore.contains(&i)) {
                    continue;
                }
                let (t1, t2) = (&facets[cf[0]], &facets[cf[1]]);
                if t1.color != t2.color {
                    continue;
                }
                let shared: Vec<usize> = t1.c.iter().copied().filter(|c| t2.c.contains(c)).collect();
                let only1: Vec<usize> = t1.c.iter().copied().filter(|c| !t2.c.contains(c)).collect();
                let only2: Vec<usize> = t2.c.iter().copied().filter(|c| !t1.c.contains(c)).collect();
                if shared.len() != 2 || only1.len() != 1 || only2.len() != 1 {
                    continue;
                }
                let (n1, n2) = (tri_normal(&t1.p), tri_normal(&t2.p));
                let angle = ang(n1, n2);
                if angle.is_nan() || angle.min(180.0 - angle) > p.max_angle {
                    continue;
                }
                let Some((pts, _)) = make_quad(t1, t2, &shared, only1[0], only2[0]) else { continue };
                if !convex_enough(&pts, p.max_angle) {
                    continue;
                }
                let d1 = sub(pts[0], pts[2]);
                let d2 = sub(pts[1], pts[3]);
                let (m1, m2) = (dot(d1, d1) + 1.0, dot(d2, d2) + 1.0);
                let ratio = if m1 > m2 { m1 / m2 } else { m2 / m1 };
                let both_selected = p.scope == Scope::Selection && selected.contains(&t1.id) && selected.contains(&t2.id);
                let other = if cf[0] == fi { cf[1] } else { cf[0] };
                if both_selected && (!best_in_selection || best.is_none_or(|b| ratio < b.2)) {
                    best = Some((other, a * 3 + b, ratio));
                    best_in_selection = true;
                } else if !best_in_selection && best.is_none_or(|b| ratio < b.2) {
                    best = Some((other, a * 3 + b, ratio));
                }
            }
            if let Some((other, _, _)) = best {
                let (t1, t2) = if other > fi { (fi, other) } else { (other, fi) };
                let (t1, t2) = (&facets[t1], &facets[t2]);
                let shared: Vec<usize> = t1.c.iter().copied().filter(|c| t2.c.contains(c)).collect();
                let only1 = t1.c.iter().copied().find(|c| !t2.c.contains(c)).unwrap();
                let only2 = t2.c.iter().copied().find(|c| !t1.c.contains(c)).unwrap();
                if let Some((pts, cl)) = make_quad(t1, t2, &shared, only1, only2) {
                    // Conditional lines on the diagonal that disappears (and on the other one).
                    for pair in [key(cl[1], cl[3]), key(cl[0], cl[2])] {
                        for &c in conds.get(&pair).into_iter().flatten() {
                            if deleted_conds.insert(c) {
                                edit.remove(c);
                                conds_deleted += 1;
                            }
                        }
                    }
                    quad = Some((pts, cl, if p.colourise { 14 } else { t1.color }));
                    replaced = Some((t1.id, t2.id));
                    ignore.insert(facets.iter().position(|x| x.id == t1.id).unwrap());
                    ignore.insert(facets.iter().position(|x| x.id == t2.id).unwrap());
                    tris_paired += 2;
                }
            }
        }
        if quad.is_none() && f.p.len() == 4 {
            quad = Some((f.p.clone(), f.c.clone(), f.color));
        }
        let Some((pts, cl, color)) = quad else { continue };

        // The quad stays a quad, unless it can be a rect.
        let mut result: Option<Prim> = None;
        if p.to_rect {
            result = to_rect(p, &pts, &cl, color, &lines, &conds, &mut deleted_lines, key);
        }
        match (replaced, result) {
            (Some((t1, t2)), Some(r)) => {
                edit.replace(t1, vec![r]).remove(t2);
                rects += 1;
            }
            (Some((t1, t2)), None) => {
                edit.replace(t1, vec![Prim::Quad { color, p: [pts[0], pts[1], pts[2], pts[3]] }]).remove(t2);
            }
            (None, Some(r)) => {
                edit.replace(f.id, vec![r]);
                rects += 1;
            }
            (None, None) => {}
        }
    }
    for &l in &deleted_lines {
        edit.remove(l);
        lines_deleted += 1;
    }
    Ok(OpResult { edit, report: Report { key: "op.rectifier.done", counts: vec![tris_paired, conds_deleted, rects, lines_deleted] } })
}

/// The quad (first, second, third, fourth) of two triangles sharing an edge: `first` is the corner
/// of `t1` off the edge, `second` the shared corner after it in `t1`'s order, `third` the corner of
/// `t2` off the edge, `fourth` the other shared one. The winding of `t1` is kept.
fn make_quad(t1: &Facet, t2: &Facet, shared: &[usize], only1: usize, only2: usize) -> Option<(Vec<P3>, Vec<usize>)> {
    let pos = |t: &Facet, c: usize| t.p[t.c.iter().position(|x| *x == c).unwrap()];
    let i = t1.c.iter().position(|c| *c == only1)?;
    let second = (1..3).map(|k| t1.c[(i + k) % 3]).find(|c| shared.contains(c)).unwrap_or(t1.c[0]);
    let fourth = *t1.c.iter().rev().find(|c| shared.contains(c) && **c != second)?;
    let cl = vec![only1, second, only2, fourth];
    Some((vec![pos(t1, only1), pos(t1, second), pos(t2, only2), pos(t1, fourth)], cl))
}

/// LDPE's tests on the quad of two triangles: convex, flat, and no corner near 0 or 180 degrees.
fn convex_enough(q: &[P3], max_angle: f64) -> bool {
    let (a, b, c, d) = (q[0], q[1], q[2], q[3]);
    let lv = [sub(b, a), sub(c, b), sub(d, c), sub(a, d)];
    let n: Vec<P3> = (0..4).map(|k| cross(lv[k], lv[(k + 1) % 4])).collect();
    let against = (0..4).filter(|&k| dot(n[0], n[k]) < 0.0).count();
    if against == 1 || against == 3 {
        return false; // concave
    }
    let flat = ang(n[0], n[2]);
    if flat.is_nan() || flat > max_angle {
        return false;
    }
    let (ab, bc, dc, da) = (sub(b, a), sub(b, c), sub(d, c), sub(d, a));
    let neg = |v: P3| [-v[0], -v[1], -v[2]];
    let (at_a, at_c, at_b) = (ang(ab, da), ang(bc, dc), ang(neg(ab), neg(bc)));
    if !(corner_ok(at_a) && corner_ok(at_c) && corner_ok(at_b)) {
        return false;
    }
    corner_ok(360.0 - (at_a + at_c + at_b))
}

#[allow(clippy::too_many_arguments)]
fn to_rect(
    p: &RectifierParams,
    pts: &[P3],
    cl: &[usize],
    color: i32,
    lines: &Lines,
    conds: &Lines,
    deleted: &mut HashSet<u64>,
    key: impl Fn(usize, usize) -> (usize, usize),
) -> Option<Prim> {
    // A parallelogram: the diagonals share a middle.
    let (m1, m2) = ((0..3).map(|k| (pts[0][k] + pts[2][k]) / 2.0).collect::<Vec<_>>(), (0..3).map(|k| (pts[1][k] + pts[3][k]) / 2.0).collect::<Vec<_>>());
    if (0..3).any(|k| (m1[k] - m2[k]).abs() > 1e-6) {
        return None;
    }
    let side = |i: usize| key(cl[i], cl[(i + 1) % 4]);
    let has_cond = |i: usize| conds.contains_key(&side(i));
    // `noAdjacentCondlines && cond(0-1) || cond(1-2) || cond(2-3) || cond(3-0)`, as LDPE parses it.
    if (p.no_rect_on_adjacent_condlines && has_cond(0)) || has_cond(1) || has_cond(2) || has_cond(3) {
        return None;
    }
    let edge: Vec<Option<u64>> = (0..4).map(|i| lines.get(&side(i)).and_then(|v| v.first().copied()).filter(|l| !deleted.contains(l))).collect();
    let flags = edge.iter().enumerate().fold(0u8, |a, (i, e)| a | (u8::from(e.is_some()) << i));
    let (name, turns) = rect_for(flags)?;
    let mut v: Vec<P3> = pts.to_vec();
    v.rotate_left(turns);
    let (a, b, d) = (v[0], v[1], v[3]);
    let (x, z) = (sub(b, a), sub(d, a));
    let y = cross(z, x);
    let h = |v: P3| [v[0] / 2.0, v[1] / 2.0, v[2] / 2.0];
    let (px, py, pz) = (h(x), h(y), h(z));
    let origin = [m1[0], m1[1], m1[2]];
    let mut m: Mat = [px[0], py[0], pz[0], origin[0], px[1], py[1], pz[1], origin[1], px[2], py[2], pz[2], origin[2]];
    repair(&mut m);
    let cols = [[m[0], m[4], m[8]], [m[1], m[5], m[9]], [m[2], m[6], m[10]]];
    let axes: Vec<Option<usize>> = cols.iter().map(|c| axis(*c)).collect();
    let orthogonal_permutation = axes.iter().all(Option::is_some) && axes[0] != axes[1] && axes[1] != axes[2] && axes[0] != axes[2];
    let decimals = [m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]].iter().any(|v| text(*v).contains('.'));
    if p.no_decimals_in_rect && !orthogonal_permutation && decimals {
        return None;
    }
    for e in edge.into_iter().flatten() {
        deleted.insert(e);
    }
    Some(Prim::Ref { color: if p.colourise { 1 } else { color }, matrix: m, file: name.to_string() })
}
