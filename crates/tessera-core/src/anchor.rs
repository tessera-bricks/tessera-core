//! The points, lines and faces of a part that others can be put against: studs and what takes them,
//! holes and shafts, corners, edges and faces. [`anchors`] finds them in a part's own coordinates;
//! [`Anchor::placed`] puts them where the part is; [`snap`] finds the move that brings two together.
//!
//! The same anchors serve as pivots ([`crate::transform::Pivot`]) and to line parts up.

use crate::connect::{Connector, ConnectorKind};
use crate::edit::{grid_faces, PartInfo, STUD_PITCH};
use crate::geometry::PartGeometry;
use crate::math::{add, apply, apply_dir, cross, dot, norm, scale, sub, Mat, IDENTITY};
use crate::transform::{constrain, rotate, Axis, Constraint, Pivot};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorKind {
    /// The base of a stud; `dir` is the way it points.
    Stud,
    /// Where a stud goes in, on the underside; `dir` points out of the part.
    Socket,
    /// The middle of a hole (`cross`: for an axle); `dir` is its axis.
    Hole { cross: bool },
    /// The middle of a pin or an axle.
    Shaft { cross: bool },
    /// The middle of a ball (a towball, a Joint-8 ball); `dir` is the way its stem goes, or zero.
    Ball,
    /// The middle of the ball a socket holds; `dir` points out of its opening, or is zero.
    BallSocket,
    /// A corner of the part's shape, where straight edges end.
    Corner,
    /// A straight edge of the shape; `dir` runs along it.
    Edge,
    /// A corner, an edge or a face of the body's box (studs left out). They are there for every
    /// part, round ones included.
    BoxCorner,
    BoxEdge,
    /// The middle of a face; `dir` points out of it.
    Face,
}

/// A place of a part. A line (edge, hole, shaft) goes `half` each way from `at` along `dir`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub kind: AnchorKind,
    pub at: [f64; 3],
    /// A unit vector, or zero for a corner.
    pub dir: [f64; 3],
    pub half: f64,
}

impl Anchor {
    fn point(kind: AnchorKind, at: [f64; 3], dir: [f64; 3]) -> Anchor {
        Anchor { kind, at, dir, half: 0.0 }
    }

    fn line(kind: AnchorKind, from: [f64; 3], to: [f64; 3]) -> Anchor {
        let v = sub(to, from);
        let long = norm(v);
        Anchor { kind, at: scale(add(from, to), 0.5), dir: scale(v, 1.0 / long.max(1e-12)), half: long / 2.0 }
    }

    /// The two ends (the same point twice when it is not a line).
    pub fn ends(&self) -> [[f64; 3]; 2] {
        [-1.0, 1.0].map(|way| add(self.at, scale(self.dir, way * self.half)))
    }

    /// The same anchor of a part placed by `m`.
    pub fn placed(&self, m: &Mat) -> Anchor {
        let dir = apply_dir(m, self.dir);
        let long = norm(dir);
        let unit = if long > 1e-9 { scale(dir, 1.0 / long) } else { dir };
        Anchor { kind: self.kind, at: apply(m, self.at[0], self.at[1], self.at[2]), dir: unit, half: self.half * long }
    }
}

/// The anchors of a part, in its own coordinates. `connectors` are those of [`crate::connect`].
pub fn anchors(g: &PartGeometry, connectors: &[Connector]) -> Vec<Anchor> {
    let Some(info) = PartInfo::from_geometry(g) else { return Vec::new() };
    let mut out = Vec::new();
    let studs: Vec<([f64; 3], [f64; 3])> = info.studs.iter().zip(&info.stud_axes).map(|(s, a)| (s.map(f64::from), a.map(f64::from))).collect();
    out.extend(studs.iter().map(|&(at, dir)| Anchor::point(AnchorKind::Stud, at, dir)));
    out.extend(sockets(&info));
    for c in connectors {
        if matches!(c.kind, ConnectorKind::Ball | ConnectorKind::BallSocket) {
            let v = sub(c.to, c.from);
            let long = norm(v);
            let dir = if long > 1e-9 { scale(v, 1.0 / long) } else { [0.0; 3] };
            out.push(Anchor::point(if c.kind == ConnectorKind::Ball { AnchorKind::Ball } else { AnchorKind::BallSocket }, c.from, dir));
            continue;
        }
        let cross = matches!(c.kind, ConnectorKind::CrossHole | ConnectorKind::Axle);
        let kind = match c.kind {
            ConnectorKind::RoundHole | ConnectorKind::CrossHole => AnchorKind::Hole { cross },
            ConnectorKind::Pin | ConnectorKind::Axle => AnchorKind::Shaft { cross },
            ConnectorKind::Ball | ConnectorKind::BallSocket => continue,
        };
        out.push(Anchor::line(kind, c.from, c.to));
    }
    let edges = straight_edges(g, &studs);
    let mut corners = HashSet::new();
    for &(from, to) in &edges {
        out.push(Anchor::line(AnchorKind::Edge, from, to));
        for p in [from, to] {
            if corners.insert(key(p)) {
                out.push(Anchor::point(AnchorKind::Corner, p, [0.0; 3]));
            }
        }
    }
    out.extend(box_anchors(&info));
    out
}

/// The top of the body: the base of the studs that point up, else the top of the box.
fn body_top(info: &PartInfo) -> f64 {
    let up = info.studs.iter().zip(&info.stud_axes).filter(|(_, a)| a[1] < -0.99);
    let base = up.map(|(s, _)| f64::from(s[1])).fold(f64::MAX, f64::min);
    if base == f64::MAX { info.min[1] } else { base }
}

/// One socket per grid cell of the underside, for the parts that are made to be stacked (they have
/// studs or tubes). Cells that do not reach the bottom (under an arch) have none.
fn sockets(info: &PartInfo) -> Vec<Anchor> {
    if info.studs.is_empty() && info.tubes.is_empty() {
        return Vec::new();
    }
    let faces = grid_faces(info, &IDENTITY);
    let bottom = info.max[1];
    let reaches = |x: f64, z: f64| info.columns.is_empty() || info.columns.iter().any(|(lo, hi)| x >= lo[0] && x <= hi[0] && z >= lo[2] && z <= hi[2] && hi[1] > bottom - 0.5);
    // the centres of the cells that lie within the box
    let along = |axis: usize, face: f64| {
        let first = ((info.min[axis] - face) / STUD_PITCH - 0.01).ceil() as i64;
        let last = ((info.max[axis] - face) / STUD_PITCH + 0.01).floor() as i64;
        (first..last).map(move |i| face + (i as f64 + 0.5) * STUD_PITCH)
    };
    let mut out = Vec::new();
    for x in along(0, faces[0]) {
        for z in along(2, faces[1]).filter(|&z| reaches(x, z)) {
            out.push(Anchor::point(AnchorKind::Socket, [x, bottom, z], [0.0, 1.0, 0.0]));
        }
    }
    out
}

fn box_anchors(info: &PartInfo) -> Vec<Anchor> {
    let (lo, hi) = ([info.min[0], body_top(info), info.min[2]], info.max);
    let corner = |bits: usize| [0, 1, 2].map(|k| if bits >> k & 1 == 1 { hi[k] } else { lo[k] });
    let mut out: Vec<Anchor> = (0..8).map(|c| Anchor::point(AnchorKind::BoxCorner, corner(c), [0.0; 3])).collect();
    for c in 0..8 {
        for k in 0..3 {
            if c >> k & 1 == 0 {
                out.push(Anchor::line(AnchorKind::BoxEdge, corner(c), corner(c | 1 << k)));
            }
        }
    }
    for k in 0..3 {
        for (side, way) in [(lo[k], -1.0), (hi[k], 1.0)] {
            let mut at = [0, 1, 2].map(|i| (lo[i] + hi[i]) / 2.0);
            let mut dir = [0.0; 3];
            (at[k], dir[k]) = (side, way);
            out.push(Anchor::point(AnchorKind::Face, at, dir));
        }
    }
    out
}

/// A position as a key: to a hundredth of an LDU.
fn key(p: [f64; 3]) -> [i64; 3] {
    p.map(|v| (v * 100.0).round() as i64)
}

/// The straight edges of a part, from its edge lines (type 2): the facets of round shapes and the
/// studs are left out, and pieces of one line that touch are joined.
fn straight_edges(g: &PartGeometry, studs: &[([f64; 3], [f64; 3])]) -> Vec<([f64; 3], [f64; 3])> {
    let segments: Vec<([f64; 3], [f64; 3])> = g
        .edges
        .iter()
        .flat_map(|group| group.positions.as_chunks::<6>().0)
        .map(|s| ([s[0], s[1], s[2]].map(f64::from), [s[3], s[4], s[5]].map(f64::from)))
        .filter(|(a, b)| norm(sub(*b, *a)) > 0.01)
        .collect();
    let mut meeting: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, (a, b)) in segments.iter().enumerate() {
        meeting.entry(key(*a)).or_default().push(i);
        meeting.entry(key(*b)).or_default().push(i);
    }
    let direction = |i: usize| {
        let v = sub(segments[i].1, segments[i].0);
        scale(v, 1.0 / norm(v))
    };
    // another segment goes on from this end at a slight angle: a facet of a curve
    let curves_on = |i: usize, end: [f64; 3]| {
        meeting[&key(end)].iter().any(|&j| {
            let cos = dot(direction(i), direction(j)).abs();
            j != i && cos < 0.9998 && cos > 0.85
        })
    };
    // a stud is 4 high and 6 in radius
    let of_a_stud = |p: [f64; 3]| {
        studs.iter().any(|&(base, axis)| {
            let v = sub(p, base);
            let up = dot(v, axis);
            (-0.5..=4.5).contains(&up) && norm(sub(v, scale(axis, up))) < 6.5
        })
    };
    // the pieces of each line, by the direction of the line and its point nearest the origin
    struct Line {
        dir: [f64; 3],
        foot: [f64; 3],
        pieces: Vec<(f64, f64)>,
    }
    let mut lines: HashMap<([i64; 3], [i64; 3]), Line> = HashMap::new();
    for (i, &(a, b)) in segments.iter().enumerate() {
        let (at_a, at_b) = (curves_on(i, a), curves_on(i, b));
        if (at_a && at_b) || ((at_a || at_b) && norm(sub(b, a)) < 8.0) || (of_a_stud(a) && of_a_stud(b)) {
            continue;
        }
        let mut d = direction(i);
        if d.iter().find(|c| c.abs() > 1e-6).is_some_and(|c| *c < 0.0) {
            d = scale(d, -1.0);
        }
        let foot = sub(a, scale(d, dot(a, d)));
        let (s, t) = (dot(a, d), dot(b, d));
        lines.entry((key(d), foot.map(|v| (v * 10.0).round() as i64))).or_insert_with(|| Line { dir: d, foot, pieces: Vec::new() }).pieces.push((s.min(t), s.max(t)));
    }
    let mut sorted: Vec<_> = lines.into_iter().collect();
    sorted.sort_by_key(|(k, _)| *k);
    let mut out = Vec::new();
    for (_, Line { dir: d, foot, mut pieces }) in sorted {
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (a, b) in pieces {
            match joined.last_mut() {
                Some(last) if a <= last.1 + 0.05 => last.1 = last.1.max(b),
                _ => joined.push((a, b)),
            }
        }
        out.extend(joined.into_iter().map(|(a, b)| (add(foot, scale(d, a)), add(foot, scale(d, b)))));
    }
    out
}

/// The move that brings anchor `a` to anchor `b`, both placed, when someone has chosen the two:
/// as [`snap`] does for a pair that means something, else a point goes onto an edge or into the
/// plane of a face, a face or an edge takes a point, and anything else goes middle to middle.
pub fn bring(a: &Anchor, b: &Anchor) -> [f64; 3] {
    use AnchorKind::*;
    if let Some((delta, _)) = between(a, b) {
        return delta;
    }
    let to = sub(b.at, a.at);
    match (a.kind, b.kind) {
        (_, Face) => scale(b.dir, dot(to, b.dir)),
        (Face, _) => scale(a.dir, dot(to, a.dir)),
        (_, Edge | BoxEdge) => {
            let t = dot(sub(a.at, b.at), b.dir).clamp(-b.half, b.half);
            sub(add(b.at, scale(b.dir, t)), a.at)
        }
        (Edge | BoxEdge, _) => sub(to, scale(a.dir, dot(to, a.dir))),
        _ => to,
    }
}

/// A move that brings an anchor of what is moved onto one of what stays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    pub delta: [f64; 3],
    /// Indices in `moving` and in `targets`.
    pub moving: usize,
    pub target: usize,
    /// Whether the two connect (stud and socket, shaft and hole) and not only line up.
    pub connects: bool,
}

/// How much a pair says, most first: two things that connect, then two corners of the outline, other
/// corners (the outline says more than the hollow under a brick), edges, faces.
const CONNECTS: u8 = 4;
const OUTLINE: u8 = 3;
const CORNERS: u8 = 2;
const LINES: u8 = 1;
const PLANES: u8 = 0;

/// The shortest move from `a` to `b` for the pairs that mean something, and their rank.
fn between(a: &Anchor, b: &Anchor) -> Option<([f64; 3], u8)> {
    use AnchorKind::*;
    let parallel = || dot(a.dir, b.dir).abs() > 0.999;
    let to = sub(b.at, a.at);
    // square to the line of `b`
    let onto_line = |v: [f64; 3]| sub(v, scale(b.dir, dot(v, b.dir)));
    let is_corner = |k| matches!(k, Corner | BoxCorner);
    let is_edge = |k| matches!(k, Edge | BoxEdge);
    match (a.kind, b.kind) {
        (Stud, Socket) | (Socket, Stud) => (dot(a.dir, b.dir) < -0.999).then_some((to, CONNECTS)),
        (Shaft { cross: axle }, Hole { cross }) | (Hole { cross }, Shaft { cross: axle }) => (parallel() && (axle || !cross)).then_some((to, CONNECTS)),
        // a ball sits in its socket whichever way it faces: only the middles must meet
        (Ball, BallSocket) | (BallSocket, Ball) => Some((to, CONNECTS)),
        (BoxCorner, BoxCorner) => Some((to, OUTLINE)),
        (x, y) if is_corner(x) && is_corner(y) => Some((to, CORNERS)),
        // a corner slides onto the nearest point of an edge
        (x, y) if is_corner(x) && is_edge(y) => {
            let t = dot(sub(a.at, b.at), b.dir).clamp(-b.half, b.half);
            Some((sub(add(b.at, scale(b.dir, t)), a.at), LINES))
        }
        // two parallel edges onto one line, without sliding along it
        (x, y) if is_edge(x) && is_edge(y) && parallel() => Some((onto_line(to), LINES)),
        // two faces into one plane
        (Face, Face) if parallel() => Some((scale(b.dir, dot(to, b.dir)), PLANES)),
        _ => None,
    }
}

/// The best snap of `moving` onto `targets` (both placed, in the world; give the parts around, not
/// the whole model), moving by no more than `tolerance`: the pair that says the most, then the
/// shortest move. With a `constraint` the move is held by it, which lines parts up along one axis or
/// in one plane, however far apart they are on the others.
pub fn snap(moving: &[Anchor], targets: &[Anchor], tolerance: f64, constraint: Constraint) -> Option<Snap> {
    let mut best: Option<(u8, f64, Snap)> = None;
    for (i, a) in moving.iter().enumerate() {
        for (j, b) in targets.iter().enumerate() {
            let Some((delta, rank)) = between(a, b) else { continue };
            // what connects must really meet: holding the move must not leave it apart
            let held = constrain(delta, constraint, None);
            let connects = rank == CONNECTS;
            let far = norm(held);
            if far > tolerance || (connects && norm(sub(delta, held)) > 0.5) {
                continue;
            }
            if best.is_none_or(|(r, d, _)| rank > r || (rank == r && far < d - 1e-9)) {
                best = Some((rank, far, Snap { delta: held, moving: i, target: j, connects }));
            }
        }
    }
    best.map(|b| b.2)
}

/// Turns a placement about `pivot` so that its direction `from` comes to `to`, by the shortest way
/// (an edge made parallel to another, a face turned against a face).
pub fn turn_onto(m: &Mat, from: [f64; 3], to: [f64; 3], pivot: Pivot) -> Mat {
    let (a, b) = (scale(from, 1.0 / norm(from).max(1e-12)), scale(to, 1.0 / norm(to).max(1e-12)));
    let mut axis = cross(a, b);
    if norm(axis) < 1e-9 {
        if dot(a, b) > 0.0 {
            return *m;
        }
        // opposite: any axis square to them
        axis = cross(a, if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
    }
    rotate(m, Axis::Along(axis), dot(a, b).clamp(-1.0, 1.0).acos().to_degrees(), pivot)
}
