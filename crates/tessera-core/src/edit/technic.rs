//! Technic connections of the parts of one file: a pin or an axle that goes (or should go) into the hole of
//! another part. Only what the connectors can say for sure: a pin in a cross hole, an axle turned against the
//! cross hole it sits in, a shaft that nearly lines up with a hole and is a few LDU off. A shaft that meets no
//! hole is not reported (a pin can end in a stud, a clip, a hollow the connectors do not describe).

use crate::connect::{Connector, ConnectorKind};
use crate::math::{dot, norm, sub, Mat};

pub struct Item<'a> {
    pub id: u64,
    pub line: usize,
    pub part: &'a str,
    pub matrix: Mat,
    /// The connectors of the part in its own frame.
    pub connectors: &'a [Connector],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A pin in a cross hole.
    PinInCross,
    /// An axle in a cross hole, turned from it (not by a quarter turn).
    AxleTurned,
    /// A shaft nearly in line with a hole, a few LDU off.
    HoleOffset,
    /// Two shafts on the same line, one inside the other along part of their length.
    ShaftsOverlap,
}

pub struct Finding {
    pub id: u64,
    pub line: usize,
    pub other: usize,
    pub kind: Kind,
    /// LDU (the offset) or degrees (the turn).
    pub score: f64,
    /// The move of `id` that lines it up.
    pub nudge: Option<[f64; 3]>,
}

/// A shaft too far off to be meant for the hole.
const TOO_FAR: f64 = 3.0;
/// Below this the axes are the same line.
const SAME: f64 = 0.5;
/// Two parallel shafts closer than this (axis to axis) are inside one another: a shaft is about 4 LDU wide.
const SHAFT_WIDTH: f64 = 3.0;
/// Two shafts that share more than this of their length (LDU) run into each other; end to end is fine.
const SHAFT_SHARED: f64 = 2.0;

/// The ordered pairs of parts whose connectors are within [`TOO_FAR`] of each other, found by
/// sweeping along X: the rest cannot meet.
fn neighbours(placed: &[Vec<Connector>]) -> Vec<(usize, usize)> {
    let mut boxes: Vec<(usize, [f64; 3], [f64; 3])> = placed
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.is_empty())
        .map(|(i, list)| {
            let points = list.iter().flat_map(|c| [c.from, c.to]);
            let (min, max) = points.fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), p| ([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))));
            (i, min, max)
        })
        .collect();
    boxes.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let mut out = Vec::new();
    for (n, &(a, min_a, max_a)) in boxes.iter().enumerate() {
        for &(b, min_b, max_b) in boxes[n + 1..].iter().take_while(|o| o.1[0] <= max_a[0] + TOO_FAR) {
            if (1..3).all(|k| min_b[k] <= max_a[k] + TOO_FAR && min_a[k] <= max_b[k] + TOO_FAR) {
                out.push((a, b));
                out.push((b, a));
            }
        }
    }
    // the same order whatever the sweep: of two findings for a pair, the same one is kept
    out.sort_unstable();
    out
}

/// A ball in a socket: the centres closer than this are one joint.
const BALL_FIT: f64 = 1.0;

/// The ids of the parts that hold a neighbour: a shaft right in a hole of the right shape, a ball in its socket.
pub fn connected(items: &[Item]) -> std::collections::HashSet<u64> {
    let placed: Vec<Vec<Connector>> = items.iter().map(|it| it.connectors.iter().map(|c| c.placed(&it.matrix)).collect()).collect();
    let mut out = std::collections::HashSet::new();
    for (a, b) in neighbours(&placed) {
        for s in &placed[a] {
            for h in &placed[b] {
                let held = match (s.kind, h.kind) {
                    (ConnectorKind::Pin, ConnectorKind::RoundHole) | (ConnectorKind::Axle, ConnectorKind::CrossHole | ConnectorKind::RoundHole) => {
                        let (ds, dh) = (s.direction(), h.direction());
                        let t = |p: [f64; 3]| dot(sub(p, h.from), dh);
                        let (s0, s1) = (t(s.from).min(t(s.to)), t(s.from).max(t(s.to)));
                        let c = sub(s.from, h.from);
                        let lateral = sub(c, [dh[0] * dot(c, dh), dh[1] * dot(c, dh), dh[2] * dot(c, dh)]);
                        dot(ds, dh).abs() >= 0.999 && s1.min(h.length()) - s0.max(0.0) >= 2.0 && norm(lateral) < SAME
                    }
                    (ConnectorKind::Ball, ConnectorKind::BallSocket) => norm(sub(s.from, h.from)) < BALL_FIT,
                    _ => false,
                };
                if held {
                    out.insert(items[a].id);
                    out.insert(items[b].id);
                }
            }
        }
    }
    out
}

pub fn check(items: &[Item]) -> Vec<Finding> {
    let placed: Vec<Vec<Connector>> = items.iter().map(|it| it.connectors.iter().map(|c| c.placed(&it.matrix)).collect()).collect();
    let mut out: Vec<Finding> = Vec::new();
    for (a, b) in neighbours(&placed) {
        {
            let (mine, theirs) = (&placed[a], &placed[b]);
            let is_shaft = |c: &&Connector| matches!(c.kind, ConnectorKind::Pin | ConnectorKind::Axle);
            for s in mine.iter().filter(is_shaft) {
                for o in theirs.iter().filter(is_shaft) {
                    let ds = s.direction();
                    if norm(ds) < 0.5 || dot(ds, o.direction()).abs() < 0.999 {
                        continue;
                    }
                    let t = |p: [f64; 3]| dot(sub(p, s.from), ds);
                    let (o0, o1) = (t(o.from).min(t(o.to)), t(o.from).max(t(o.to)));
                    let shared = o1.min(s.length()) - o0.max(0.0);
                    let c = sub(o.from, s.from);
                    let lateral = norm(sub(c, [ds[0] * dot(c, ds), ds[1] * dot(c, ds), ds[2] * dot(c, ds)]));
                    if shared > SHAFT_SHARED && lateral < SHAFT_WIDTH {
                        // said once, on the part that comes later in the file
                        let (me, other) = if items[a].line > items[b].line { (a, b) } else { (b, a) };
                        out.push(Finding { id: items[me].id, line: items[me].line, other, kind: Kind::ShaftsOverlap, score: shared, nudge: None });
                    }
                }
            }
            for s in mine.iter().filter(|c| matches!(c.kind, ConnectorKind::Pin | ConnectorKind::Axle)) {
                for h in theirs.iter().filter(|c| matches!(c.kind, ConnectorKind::RoundHole | ConnectorKind::CrossHole)) {
                    let (ds, dh) = (s.direction(), h.direction());
                    if dot(ds, dh).abs() < 0.999 {
                        continue;
                    }
                    // how much of the hole the shaft covers, along the axis
                    let t = |p: [f64; 3]| dot(sub(p, h.from), dh);
                    let (s0, s1) = (t(s.from).min(t(s.to)), t(s.from).max(t(s.to)));
                    let covered = s1.min(h.length()) - s0.max(0.0);
                    if covered < 2.0 {
                        continue;
                    }
                    // the lateral gap between the two axes
                    let c = sub(s.from, h.from);
                    let lateral = sub(c, [dh[0] * dot(c, dh), dh[1] * dot(c, dh), dh[2] * dot(c, dh)]);
                    let d = norm(lateral);
                    if d > TOO_FAR {
                        continue;
                    }
                    let (id, line) = (items[a].id, items[a].line);
                    if d >= SAME {
                        // nearly in line: the shaft moves onto the axis of the hole
                        out.push(Finding { id, line, other: b, kind: Kind::HoleOffset, score: d, nudge: Some([-lateral[0], -lateral[1], -lateral[2]]) });
                    } else if s.kind == ConnectorKind::Pin && h.kind == ConnectorKind::CrossHole {
                        out.push(Finding { id, line, other: b, kind: Kind::PinInCross, score: 0.0, nudge: None });
                    } else if s.kind == ConnectorKind::Axle && h.kind == ConnectorKind::CrossHole && norm(s.side) > 0.5 && norm(h.side) > 0.5 {
                        // the cross repeats every quarter turn
                        let cos = dot(s.side, h.side).abs().min(1.0);
                        let off = cos.acos().to_degrees();
                        let turned = off.min((90.0 - off).abs());
                        if turned > 2.0 {
                            out.push(Finding { id, line, other: b, kind: Kind::AxleTurned, score: turned, nudge: None });
                        }
                    }
                }
            }
        }
    }
    out.sort_by_key(|f| (f.line, f.kind as u8, f.other));
    out.dedup_by(|x, y| x.id == y.id && x.kind == y.kind && x.other == y.other);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn(kind: ConnectorKind, from: [f64; 3], to: [f64; 3], side: [f64; 3]) -> Connector {
        Connector { kind, from, to, side }
    }

    fn item<'a>(id: u64, line: usize, x: f64, connectors: &'a [Connector]) -> Item<'a> {
        Item { id, line, part: "x.dat", matrix: [1., 0., 0., x, 0., 1., 0., 0., 0., 0., 1., 0.], connectors }
    }

    #[test]
    fn shafts_and_holes() {
        let pin = [conn(ConnectorKind::Pin, [0.0, 0.0, 0.0], [0.0, 0.0, 20.0], [0.0; 3])];
        let axle = [conn(ConnectorKind::Axle, [0.0, 0.0, 0.0], [0.0, 0.0, 20.0], [1.0, 0.0, 0.0])];
        let round = [conn(ConnectorKind::RoundHole, [0.0, 0.0, 0.0], [0.0, 0.0, 20.0], [0.0; 3])];
        let cross = [conn(ConnectorKind::CrossHole, [0.0, 0.0, 0.0], [0.0, 0.0, 20.0], [1.0, 0.0, 0.0])];
        let kinds = |a: &[Connector], b: &[Connector], dx: f64| check(&[item(1, 1, dx, a), item(2, 2, 0.0, b)]).iter().map(|f| f.kind).collect::<Vec<_>>();
        assert!(kinds(&pin, &round, 0.0).is_empty(), "a pin in a round hole fits");
        assert!(kinds(&axle, &cross, 0.0).is_empty(), "an axle in a cross hole fits");
        assert_eq!(kinds(&pin, &cross, 0.0), vec![Kind::PinInCross]);
        assert_eq!(kinds(&pin, &round, 2.0), vec![Kind::HoleOffset], "2 LDU off");
        assert!(kinds(&pin, &round, 10.0).is_empty(), "a neighbouring hole is not this one");
        let turned = [conn(ConnectorKind::Axle, [0.0, 0.0, 0.0], [0.0, 0.0, 20.0], [std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2, 0.0])];
        assert_eq!(kinds(&turned, &cross, 0.0), vec![Kind::AxleTurned], "45 degrees against the cross");
    }

    #[test]
    fn two_shafts_on_one_line_must_not_share_their_length() {
        let axle = [conn(ConnectorKind::Axle, [0.0, 0.0, 0.0], [0.0, 0.0, 40.0], [1.0, 0.0, 0.0])];
        let along = |dz: f64| {
            let b = Item { id: 2, line: 2, part: "x.dat", matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., dz], connectors: &axle };
            check(&[item(1, 1, 0.0, &axle), b]).iter().map(|f| f.kind).collect::<Vec<_>>()
        };
        assert_eq!(along(20.0), vec![Kind::ShaftsOverlap], "half a length shared");
        assert!(along(40.0).is_empty(), "end to end");
        assert!(along(60.0).is_empty(), "apart");
    }
}
