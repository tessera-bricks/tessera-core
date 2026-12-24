//! Faces pulled out of edges: each edge sweeps a face in a direction, or carries on the plane of
//! the face it borders. The faces wind like their neighbours, edge lines follow the new shape, and
//! a closed loop may be capped at its far end.
//!
//! An edge is given by its two ends: a side of a face or an edge line alike.

use super::{OpError, OpResult, Report};
use crate::partedit::edit::Edit;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::{HashMap, HashSet};

pub type Edge = [P3; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    X,
    Y,
    Z,
    /// In the plane of the face each edge borders, away from it.
    Extend,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExtrudeParams {
    pub edges: Vec<Edge>,
    pub direction: Direction,
    /// In LDU. Along an axis the sign says which way (Y runs down); extending, positive is outward.
    pub distance: f64,
    /// Edge lines along the new shape.
    pub lines: bool,
    /// A face over the far end of each closed loop.
    pub cap: bool,
}

impl Default for ExtrudeParams {
    fn default() -> Self {
        ExtrudeParams { edges: Vec::new(), direction: Direction::Y, distance: -24.0, lines: true, cap: false }
    }
}

type Key = [i64; 3];

fn key(p: P3) -> Key {
    p.map(|v| (v * 1000.0).round() as i64)
}

fn pair(a: P3, b: P3) -> (Key, Key) {
    let (a, b) = (key(a), key(b));
    if a <= b { (a, b) } else { (b, a) }
}

fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn add(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] + b[k])
}

fn scale(a: P3, s: f64) -> P3 {
    a.map(|v| v * s)
}

fn dot(a: P3, b: P3) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: P3) -> Option<P3> {
    let n = dot(a, a).sqrt();
    (n > 1e-9).then(|| scale(a, 1.0 / n))
}

/// Coordinates as written in a file.
fn tidy(p: P3) -> P3 {
    p.map(|v| (v * 10_000.0).round() / 10_000.0 + 0.0)
}

fn corners(p: &Prim) -> Option<(&[P3], i32)> {
    match p {
        Prim::Tri { color, p } => Some((p, *color)),
        Prim::Quad { color, p } => Some((p, *color)),
        _ => None,
    }
}

/// The face an edge borders: its corners, colour, and whether it runs through the edge from the
/// first end to the second.
struct Beside {
    corners: Vec<P3>,
    color: i32,
    forward: bool,
}

fn beside(doc: &PartDoc, edge: Edge) -> Option<Beside> {
    let (a, b) = (key(edge[0]), key(edge[1]));
    doc.prims().find_map(|(_, prim)| {
        let (pts, color) = corners(prim)?;
        (0..pts.len()).find_map(|i| {
            let side = (key(pts[i]), key(pts[(i + 1) % pts.len()]));
            (side == (a, b) || side == (b, a)).then(|| Beside { corners: pts.to_vec(), color, forward: side == (a, b) })
        })
    })
}

/// One edge to sweep, oriented so that the face made of `[b, a, far_a, far_b]` winds like the face
/// beside it (which goes a → b).
struct Sweep {
    a: P3,
    b: P3,
    color: i32,
    beside: Option<Beside>,
}

struct Plan {
    sweeps: Vec<Sweep>,
    /// Where each end goes.
    far: HashMap<Key, P3>,
}

fn plan(doc: &PartDoc, params: &ExtrudeParams) -> Plan {
    let mut seen = HashSet::new();
    let mut sweeps: Vec<Sweep> = Vec::new();
    for edge in &params.edges {
        if key(edge[0]) == key(edge[1]) || !seen.insert(pair(edge[0], edge[1])) {
            continue;
        }
        let beside = beside(doc, *edge);
        let (a, b) = if beside.as_ref().is_some_and(|f| !f.forward) { (edge[1], edge[0]) } else { (edge[0], edge[1]) };
        sweeps.push(Sweep { a, b, color: beside.as_ref().map_or(16, |f| f.color), beside });
    }
    // lines with no face run head to tail with their neighbours, so that the new faces agree
    let mut settled: Vec<bool> = sweeps.iter().map(|s| s.beside.is_some()).collect();
    while let Some(next) = settled.iter().position(|s| !s) {
        let turn = (0..sweeps.len()).filter(|&i| settled[i]).find_map(|i| {
            let (a, b) = (key(sweeps[i].a), key(sweeps[i].b));
            (0..sweeps.len()).filter(|&j| !settled[j]).find_map(|j| {
                let (c, d) = (key(sweeps[j].a), key(sweeps[j].b));
                if c == b || d == a {
                    Some((j, false))
                } else {
                    (c == a || d == b).then_some((j, true))
                }
            })
        });
        match turn {
            Some((j, true)) => {
                let s = &mut sweeps[j];
                std::mem::swap(&mut s.a, &mut s.b);
                settled[j] = true;
            }
            Some((j, false)) => settled[j] = true,
            None => settled[next] = true,
        }
    }

    // how far each end goes: along the axis, or the mitre of the planes that meet there
    let mut ways: HashMap<Key, (P3, Vec<P3>)> = HashMap::new();
    for s in &sweeps {
        let way = match params.direction {
            Direction::X => Some([1.0, 0.0, 0.0]),
            Direction::Y => Some([0.0, 1.0, 0.0]),
            Direction::Z => Some([0.0, 0.0, 1.0]),
            Direction::Extend => s.beside.as_ref().and_then(|f| outward(s.a, s.b, &f.corners)),
        };
        let Some(way) = way else { continue };
        for p in [s.a, s.b] {
            let at = ways.entry(key(p)).or_insert_with(|| (p, Vec::new()));
            if !at.1.iter().any(|w| dot(*w, way) > 1.0 - 1e-6) {
                at.1.push(way);
            }
        }
    }
    let far = ways
        .into_iter()
        .map(|(k, (p, ways))| {
            let sum = ways.iter().fold([0.0; 3], |s, w| add(s, *w));
            let by = match ways[..] {
                [w] => w,
                // the corner where two offset sides cross; a fold too sharp takes the average
                [u, v] if 1.0 + dot(u, v) > 0.1 => scale(sum, 1.0 / (1.0 + dot(u, v))),
                _ => scale(sum, 1.0 / ways.len() as f64),
            };
            (k, tidy(add(p, scale(by, params.distance))))
        })
        .collect();
    Plan { sweeps, far }
}

/// The direction in the plane of the face, across the side `a`-`b`, away from the face.
fn outward(a: P3, b: P3, face: &[P3]) -> Option<P3> {
    let along = unit(sub(b, a))?;
    let middle = scale(face.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / face.len() as f64);
    let inside = sub(middle, a);
    let across = unit(sub(inside, scale(along, dot(inside, along))))?;
    Some(scale(across, -1.0))
}

/// The face swept by one edge, if it has any surface.
fn swept(s: &Sweep, plan: &Plan) -> Option<Vec<Prim>> {
    let (&fa, &fb) = (plan.far.get(&key(s.a))?, plan.far.get(&key(s.b))?);
    let along = sub(s.b, s.a);
    let out = sub(fa, s.a);
    let n = cross(along, out);
    let flat = cross(along, sub(fb, s.b));
    if dot(n, n).max(dot(flat, flat)) < 1e-9 {
        return None;
    }
    let (color, p) = (s.color, [s.b, s.a, fa, fb]);
    let off = unit(cross(sub(p[1], p[0]), sub(p[2], p[0]))).map_or(0.0, |n| dot(n, sub(p[3], p[0])).abs());
    Some(if off > 0.01 {
        vec![Prim::Tri { color, p: [p[0], p[1], p[2]] }, Prim::Tri { color, p: [p[0], p[2], p[3]] }]
    } else {
        vec![Prim::Quad { color, p }]
    })
}

/// The edges at the far end of what [`extrude`] would make, to carry on from there.
pub fn extruded_edges(doc: &PartDoc, params: &ExtrudeParams) -> Vec<Edge> {
    if params.distance.abs() < 1e-6 {
        return Vec::new();
    }
    let plan = plan(doc, params);
    plan.sweeps.iter().filter(|s| swept(s, &plan).is_some()).filter_map(|s| Some([*plan.far.get(&key(s.a))?, *plan.far.get(&key(s.b))?])).collect()
}

pub fn extrude(doc: &PartDoc, params: &ExtrudeParams) -> Result<OpResult, OpError> {
    if params.edges.is_empty() {
        return Err(OpError::NothingSelected);
    }
    if params.distance.abs() < 1e-6 {
        return Err(OpError::BadParam("distance"));
    }
    let plan = plan(doc, params);
    let mut edit = Edit::default();
    let mut faces = 0;
    let mut made = Vec::new();
    for s in &plan.sweeps {
        let Some(prims) = swept(s, &plan) else { continue };
        faces += prims.len();
        prims.into_iter().for_each(|p| {
            edit.add(p);
        });
        made.push(s);
    }
    if made.is_empty() {
        return Ok(OpResult { edit, report: Report { key: "op.nothing", counts: Vec::new() } });
    }
    let far = |p: P3| plan.far[&key(p)];
    if params.cap {
        for ring in loops(&made) {
            let points: Vec<P3> = ring.iter().map(|p| far(*p)).collect();
            let color = made[0].color;
            for p in cap(&points, color) {
                faces += 1;
                edit.add(p);
            }
        }
    }
    let mut lines = 0;
    if params.lines {
        let mut have: HashSet<(Key, Key)> = doc.prims().filter_map(|(_, p)| match p {
            Prim::Line { p, .. } => Some(pair(p[0], p[1])),
            _ => None,
        }).collect();
        for s in &made {
            for [a, b] in [[s.a, s.b], [far(s.a), far(s.b)], [s.a, far(s.a)], [s.b, far(s.b)]] {
                if key(a) != key(b) && have.insert(pair(a, b)) {
                    edit.add(Prim::Line { color: 24, p: [a, b] });
                    lines += 1;
                }
            }
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.extrude.done", counts: vec![faces, lines] } })
}

/// The closed loops among the edges swept, each listed backwards: the way a cap has to go round.
fn loops(made: &[&Sweep]) -> Vec<Vec<P3>> {
    let mut next: HashMap<Key, (P3, Key)> = made.iter().map(|s| (key(s.a), (s.a, key(s.b)))).collect();
    let mut out = Vec::new();
    while let Some(&start) = next.keys().min() {
        let mut ring = Vec::new();
        let mut at = start;
        while let Some((p, to)) = next.remove(&at) {
            ring.push(p);
            at = to;
        }
        if at == start && ring.len() > 2 {
            ring.reverse();
            out.push(ring);
        }
    }
    out
}

/// Faces covering a flat polygon: a triangle, a quad, else ears cut one after the other.
fn cap(points: &[P3], color: i32) -> Vec<Prim> {
    if let [a, b, c] = *points {
        return vec![Prim::Tri { color, p: [a, b, c] }];
    }
    // the normal of the whole ring (Newell)
    let normal = (0..points.len()).fold([0.0; 3], |n, i| add(n, cross(points[i], points[(i + 1) % points.len()])));
    let turn = |a: P3, b: P3, c: P3| dot(cross(sub(b, a), sub(c, b)), normal);
    if let [a, b, c, d] = *points {
        if [turn(a, b, c), turn(b, c, d), turn(c, d, a), turn(d, a, b)].iter().all(|t| *t > 0.0) {
            return vec![Prim::Quad { color, p: [a, b, c, d] }];
        }
    }
    let mut rest = points.to_vec();
    let mut out = Vec::new();
    while rest.len() > 2 {
        let n = rest.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]);
            turn(a, b, c) > 0.0
                && rest.iter().all(|&q| [a, b, c].contains(&q) || [turn(a, b, q), turn(b, c, q), turn(c, a, q)].iter().any(|t| *t < 0.0))
        });
        // a ring that crosses itself has no ear: leave the rest open
        let Some(i) = ear else { break };
        out.push(Prim::Tri { color, p: [rest[(i + n - 1) % n], rest[i], rest[(i + 1) % n]] });
        rest.remove(i);
    }
    out
}

/// The loop an edge belongs to: the open sides of the faces (those only one face has) and the edge
/// lines that hang together with it.
pub fn loop_of(doc: &PartDoc, hidden: &HashSet<u64>, edge: Edge) -> Vec<Edge> {
    let mut sides: HashMap<(Key, Key), (Edge, usize)> = HashMap::new();
    let mut lines: Vec<Edge> = Vec::new();
    for (_, prim) in doc.prims().filter(|(id, _)| !hidden.contains(id)) {
        if let Some((pts, _)) = corners(prim) {
            for i in 0..pts.len() {
                let e = [pts[i], pts[(i + 1) % pts.len()]];
                sides.entry(pair(e[0], e[1])).or_insert((e, 0)).1 += 1;
            }
        } else if let Prim::Line { p, .. } = prim {
            lines.push(*p);
        }
    }
    let mut pool: Vec<Edge> = sides.values().filter(|(_, n)| *n == 1).map(|(e, _)| *e).collect();
    // an edge line counts where no face has that side
    pool.extend(lines.into_iter().filter(|e| !sides.contains_key(&pair(e[0], e[1]))));
    pool.sort_by_key(|e| pair(e[0], e[1]));
    pool.retain(|e| pair(e[0], e[1]) != pair(edge[0], edge[1]));
    let mut out = vec![edge];
    let mut ends: HashSet<Key> = edge.iter().map(|p| key(*p)).collect();
    while let Some(i) = pool.iter().position(|e| e.iter().any(|p| ends.contains(&key(*p)))) {
        let e = pool.swap_remove(i);
        ends.extend(e.iter().map(|p| key(*p)));
        out.push(e);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: &str = "4 16 -40 0 -20 40 0 -20 40 0 20 -40 0 20\n";

    fn sides(n: usize) -> Vec<Edge> {
        let c = [[-40.0, 0.0, -20.0], [40.0, 0.0, -20.0], [40.0, 0.0, 20.0], [-40.0, 0.0, 20.0]];
        (0..n).map(|i| [c[i], c[(i + 1) % 4]]).collect()
    }

    fn run(text: &str, p: ExtrudeParams) -> (PartDoc, Vec<usize>) {
        let mut doc = PartDoc::from_text(text);
        let r = extrude(&doc, &p).unwrap();
        doc.apply(&r.edit);
        (doc, r.report.counts)
    }

    fn normal(p: &[P3]) -> P3 {
        unit(cross(sub(p[1], p[0]), sub(p[2], p[0]))).unwrap()
    }

    #[test]
    fn three_sides_make_three_walls_and_their_lines() {
        let (_, counts) = run(FLOOR, ExtrudeParams { edges: sides(3), ..Default::default() });
        assert_eq!(counts, [3, 10], "three walls; the three base sides had no line yet");
    }

    #[test]
    fn walls_wind_like_the_face_they_grow_from() {
        // whichever way the edge is given, the shared side is run through the other way
        for flip in [false, true] {
            let mut e = sides(1)[0];
            if flip {
                e.swap(0, 1);
            }
            let (doc, _) = run(FLOOR, ExtrudeParams { edges: vec![e], lines: false, ..Default::default() });
            let wall = doc.prims().nth(1).unwrap().1.points();
            assert_eq!(&wall[..2], &[[40.0, 0.0, -20.0], [-40.0, 0.0, -20.0]]);
            assert_eq!(wall[2], [-40.0, -24.0, -20.0]);
        }
    }

    #[test]
    fn a_closed_loop_can_be_capped_facing_the_right_way() {
        let (doc, counts) = run(FLOOR, ExtrudeParams { edges: sides(4), cap: true, lines: false, ..Default::default() });
        assert_eq!(counts, [5, 0]);
        let faces: Vec<Vec<P3>> = doc.prims().map(|(_, p)| p.points()).collect();
        // the floor winds one way; seen as one closed box, the cap winds the opposite way
        assert!(dot(normal(&faces[0]), normal(&faces[5])) < -0.99);
    }

    #[test]
    fn extending_carries_the_plane_on_with_a_mitred_corner() {
        let p = ExtrudeParams { edges: sides(2), direction: Direction::Extend, distance: 10.0, lines: false, ..Default::default() };
        let doc = PartDoc::from_text(FLOOR);
        let far = extruded_edges(&doc, &p);
        let has = |q: P3| far.iter().flatten().any(|f| key(*f) == key(q));
        assert!(has([50.0, 0.0, -30.0]), "{far:?}");
        assert!(has([-40.0, 0.0, -30.0]) && has([50.0, 0.0, 20.0]), "{far:?}");
    }

    #[test]
    fn an_edge_along_the_direction_sweeps_nothing() {
        let (_, counts) = run(FLOOR, ExtrudeParams { edges: sides(2), direction: Direction::X, lines: false, ..Default::default() });
        assert_eq!(counts, [1, 0]);
        assert_eq!(extrude(&PartDoc::from_text(FLOOR), &ExtrudeParams::default()), Err(OpError::NothingSelected));
    }

    #[test]
    fn a_double_click_takes_the_open_sides_of_the_whole_sheet() {
        let doc = PartDoc::from_text("4 16 0 0 0 10 0 0 10 0 10 0 0 10\n4 16 10 0 0 20 0 0 20 0 10 10 0 10\n2 24 100 0 0 110 0 0\n");
        let found = loop_of(&doc, &HashSet::new(), [[0.0; 3], [10.0, 0.0, 0.0]]);
        assert_eq!(found.len(), 6, "not the side the two faces share, nor the line apart: {found:?}");
    }
}
