//! Where a part connects with Technic pins and axles: its round holes, cross holes, pins and axles,
//! read from the geometry. LDraw builds these from a few primitives (`peghole`, `axlehole`,
//! `confric`, `connect`, `axleend`, `bush`…), so their places and directions come with the library.
//!
//! What it cannot see: a hole drawn with plain polygons, and pins or axles made without those
//! primitives. The parts known to be so are described by hand ([`described`]). Primitives drawn at another size (hinges, small bars) are
//! not Technic connections and are left out.

use crate::limits::{MAX_DEPTH, MAX_PART_FLOATS, MAX_VISITS};
use crate::math::{add, apply, apply_dir, dot, from_ldraw, mul, norm, scale, sub, Mat, IDENTITY};
use crate::parse::normalize_file_name;
use crate::resolver::{FileResolver, Source};
use crate::types::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConnectorKind {
    /// Takes a pin, or an axle that turns freely in it.
    RoundHole,
    /// Takes an axle, which cannot turn in it.
    CrossHole,
    Pin,
    Axle,
    /// A ball of 8 units radius (a towball, a Joint-8 ball). Not a stretch but a point: `from` is the middle
    /// of the ball and `to` lies [`BALL_REACH`] from it toward the stem (`to == from` when the way is not known).
    Ball,
    /// What takes a ball (a Joint-8 socket): `from` is the middle of the ball it holds and `to` lies [`BALL_REACH`]
    /// from it toward the opening (`to == from` when the socket opens on both sides: `side` is then the axis of the
    /// opening, which a ball may enter either way).
    BallSocket,
}

impl ConnectorKind {
    /// Whether this one goes into `hole`.
    pub fn fits(self, hole: ConnectorKind) -> bool {
        use ConnectorKind::*;
        matches!((self, hole), (Pin, RoundHole) | (Axle, RoundHole) | (Axle, CrossHole) | (Ball, BallSocket))
    }
}

/// The length given to a [`ConnectorKind::Ball`] or [`ConnectorKind::BallSocket`] to show which way it faces.
pub const BALL_REACH: f64 = 10.0;

/// The radius of the balls that fit the sockets: a towball and a Joint-8 ball.
const BALL_RADIUS: f64 = 8.0;

/// A straight stretch of the part that connects: the axis of a hole or of a shaft, from one end to
/// the other, in the part's coordinates (LDraw units, Y down). Which end is which means nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Connector {
    pub kind: ConnectorKind,
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// For an axle or a cross hole, a unit vector across the axis along one arm of the cross (the
    /// others are quarter turns from it). Zero for round holes and pins.
    pub side: [f64; 3],
}

impl Connector {
    pub fn length(&self) -> f64 {
        norm(sub(self.to, self.from))
    }

    /// The unit vector from `from` to `to`.
    pub fn direction(&self) -> [f64; 3] {
        scale(sub(self.to, self.from), 1.0 / self.length().max(1e-12))
    }

    /// The same connector of a part placed by `m`.
    pub fn placed(&self, m: &Mat) -> Connector {
        let at = |p: [f64; 3]| apply(m, p[0], p[1], p[2]);
        let side = apply_dir(m, self.side);
        let side = if norm(side) > 1e-9 { scale(side, 1.0 / norm(side)) } else { side };
        Connector { kind: self.kind, from: at(self.from), to: at(self.to), side }
    }
}

/// The depth given to a hole that is open on one side only: nothing says how far it goes.
const BLIND_DEPTH: f64 = 10.0;

/// The primitives that say where something connects.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Marker {
    /// The rim of a round hole: its axis (+Y) points into the hole.
    Opening,
    /// A stretch of the cross profile, from the origin to +Y: an axle or a cross hole.
    Profile,
    /// The end of an axle: 2.5 units along +Y.
    AxleEnd,
    /// A 20 unit stretch of axle along -Y.
    Axle20,
    /// A bush: a cross hole 20 long, along its Z.
    Bush,
    /// A pin shaft, along -Y.
    Pin,
    /// A Joint-8 ball: its middle is the origin, its stem goes along +Z.
    BallJoint,
    /// A full sphere of the size of a ball (a towball made without the Joint-8 primitive).
    Sphere,
    /// A Joint-8 socket: the middle of the ball it holds is the origin, it opens toward -Z.
    Socket { both_ways: bool },
}

fn marker(file: &str) -> Option<Marker> {
    let name = file.rsplit('/').next()?.strip_suffix(".dat")?;
    let numbered = |prefix: &str| name.strip_prefix(prefix).is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit()));
    Some(if numbered("peghole") {
        Marker::Opening
    } else if name == "axleend20" {
        Marker::Axle20
    } else if numbered("axleend") {
        Marker::AxleEnd
    } else if name.starts_with("axl") && (name.contains("hol") || name.contains("ho1")) && !name.starts_with("axleend") {
        Marker::Profile
    } else if name == "bush" || name == "bush0" {
        Marker::Bush
    } else if numbered("confric") || numbered("connect") {
        Marker::Pin
    } else if name == "joint8ball" {
        Marker::BallJoint
    } else if name == "8-8sphe" {
        Marker::Sphere
    } else if name == "joint8socket1" || name == "joint8socket3" {
        Marker::Socket { both_ways: false }
    } else if name == "joint8socket2" {
        // the square socket, drawn open on two sides
        Marker::Socket { both_ways: true }
    } else {
        return None;
    })
}

/// The connectors of the parts whose holes are drawn with plain polygons, in their own
/// coordinates, measured on their geometry.
fn described(file: &str) -> Vec<Connector> {
    // a hole through a part one stud thick, along Z
    let through = |kind, x: f64, y: f64, side| Connector { kind, from: [x, y, -10.0], to: [x, y, 10.0], side };
    match file.rsplit('/').next() {
        // Technic gear 24 tooth: the axle hole, and a pin hole in each quarter
        Some("3648b.dat") => {
            let pins = [(-10.0, -10.0), (-10.0, 10.0), (10.0, -10.0), (10.0, 10.0)];
            std::iter::once(through(ConnectorKind::CrossHole, 0.0, 0.0, [1.0, 0.0, 0.0]))
                .chain(pins.map(|(x, y)| through(ConnectorKind::RoundHole, x, y, [0.0; 3])))
                .collect()
        }
        // the slotted pin without friction: only its tips are marked, the ridges between are not; it is the
        // pin with friction (32556) in every other way: 20 of pin each side of a collar
        Some("32556b.dat") => [(-30.0, -10.0), (10.0, 30.0)].map(|(a, b)| Connector { kind: ConnectorKind::Pin, from: [a, 0.0, 0.0], to: [b, 0.0, 0.0], side: [0.0; 3] }).to_vec(),
        // the towball socket of the steering links: a hole of 8 radius along Y, the ball sits at the origin and goes in
        // from either side
        // the ball socket at the end of the suspension arms: the sphere of its cavity is 20 along the arm and 3 up
        // from the origin of the sub-part; it is shut on the up side (a disc at y = -8) and opens toward +Y (its rim
        // at y = 7): the ball comes in from below only
        Some("57515s01.dat") => vec![Connector { kind: ConnectorKind::BallSocket, from: [0.0, -3.0, -20.0], to: [0.0, -3.0 + BALL_REACH, -20.0], side: [0.0; 3] }],
        Some("2739as01.dat" | "32005s01.dat") => vec![Connector { kind: ConnectorKind::BallSocket, from: [0.0; 3], to: [0.0; 3], side: [0.0, 1.0, 0.0] }],
        _ => Vec::new(),
    }
}

#[derive(Default)]
struct Found {
    /// What is [`described`] by hand, already placed.
    described: Vec<Connector>,
    markers: Vec<(Marker, Mat, String)>,
    /// Every surface of the part, to tell an axle from a hole of the same profile.
    faces: Vec<[[f64; 3]; 3]>,
    /// Lines read so far (see [`MAX_VISITS`]).
    visits: usize,
}

/// Reads `name` placed by `m`: the markers (not those inside a marker) and the surfaces.
/// `above` holds the files that lead here: one that places itself is not entered again.
fn walk<S: Source>(r: &mut FileResolver<S>, name: &str, m: &Mat, inside_marker: bool, above: &mut Vec<String>, out: &mut Found) -> Result<(), String> {
    let key = normalize_file_name(name);
    if above.contains(&key) || above.len() >= MAX_DEPTH {
        return Ok(());
    }
    let Some(file) = r.resolve(name)? else { return Ok(()) };
    above.push(key);
    // also when another part is made of it (an old number, a printed one)
    out.described.extend(described(&normalize_file_name(name)).iter().map(|c| c.placed(m)));
    for command in &file.commands {
        out.visits += 1;
        if out.visits > MAX_VISITS || out.faces.len() > MAX_PART_FLOATS / 9 {
            return Err(format!("{name}: too much geometry once its sub-files are expanded"));
        }
        let point = |p: &[f32]| apply(m, p[0] as f64, p[1] as f64, p[2] as f64);
        match command {
            Command::SubFile { matrix, file, .. } => {
                let child = mul(m, &from_ldraw(matrix));
                let found = if inside_marker { None } else { marker(&normalize_file_name(file)) };
                if let Some(kind) = found {
                    out.markers.push((kind, child, file.clone()));
                }
                walk(r, file, &child, inside_marker || found.is_some(), above, out)?;
            }
            Command::Triangle { points, .. } => out.faces.push([point(&points[0..]), point(&points[3..]), point(&points[6..])]),
            Command::Quad { points, .. } => {
                let q = [point(&points[0..]), point(&points[3..]), point(&points[6..]), point(&points[9..])];
                out.faces.push([q[0], q[1], q[2]]);
                out.faces.push([q[0], q[2], q[3]]);
            }
            _ => {}
        }
    }
    above.pop();
    Ok(())
}

/// The surfaces of a primitive, in its own coordinates.
fn own_faces<S: Source>(r: &mut FileResolver<S>, file: &str) -> Result<Vec<[[f64; 3]; 3]>, String> {
    let mut own = Found::default();
    walk(r, file, &IDENTITY, true, &mut Vec::new(), &mut own)?;
    Ok(own.faces)
}

/// A stretch of a line, before the pieces that follow each other are joined.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    from: [f64; 3],
    to: [f64; 3],
    side: [f64; 3],
}

/// Where each point of a face is from a stretch: how far along it, and how far from its axis.
fn around(face: &[[f64; 3]; 3], from: [f64; 3], d: [f64; 3]) -> [(f64, f64); 3] {
    face.map(|p| {
        let v = sub(p, from);
        let t = dot(v, d);
        (t, norm(sub(v, scale(d, t))))
    })
}

/// Whether a round wall lines most of the axis between two rims, `length` apart: without it they
/// are the mouths of two holes with air in between (the two sides of a frame).
fn bored(faces: &[[[f64; 3]; 3]], from: [f64; 3], d: [f64; 3], length: f64) -> bool {
    // the rims themselves take 2 at each end
    let (a, b) = (2.0, length - 2.0);
    if b - a <= 0.5 {
        return true;
    }
    let mut spans: Vec<(f64, f64)> = faces
        .iter()
        .filter_map(|f| {
            let local = around(f, from, d);
            local.iter().all(|p| p.1 > 4.5 && p.1 < 7.0).then(|| {
                let low = local.iter().map(|p| p.0).fold(f64::MAX, f64::min);
                let high = local.iter().map(|p| p.0).fold(f64::MIN, f64::max);
                (low.max(a), high.min(b))
            })
        })
        .filter(|s| s.1 > s.0)
        .collect();
    spans.sort_by(|x, y| x.0.total_cmp(&y.0));
    let (mut covered, mut end) = (0.0, a);
    for (low, high) in spans {
        covered += (high - low.max(end)).max(0.0);
        end = end.max(high);
    }
    covered > (b - a) * 0.6
}

/// Whether the part has something beside the stretch, farther from its axis than a shaft reaches:
/// the cross profile is then a hole in that material.
fn surrounded(faces: &[[[f64; 3]; 3]], s: &Stretch) -> bool {
    let length = norm(sub(s.to, s.from));
    let d = scale(sub(s.to, s.from), 1.0 / length);
    faces.iter().any(|f| {
        let local = around(f, s.from, d);
        let low = local.iter().map(|p| p.0).fold(f64::MAX, f64::min);
        let high = local.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        // beside it: overlapping its inside (end caps and collars do not), close by and outside it
        let beside = high > 1.0 && low < length - 1.0 && high - low > 0.5;
        beside && local.iter().all(|p| p.1 > 7.0 && p.1 < 40.0)
    })
}

/// A cross hole whose profile stops a little short of the face it opens on (a round collar of 1 or so
/// between the profile and the face, as on some angle connectors): the stretch is taken out to that face, which
/// is where a shaft meets the part. A flat ring face across the axis, hugging the hole, tells it.
fn rimmed(faces: &[[[f64; 3]; 3]], s: Stretch) -> Stretch {
    let length = norm(sub(s.to, s.from));
    if length < 1.0 {
        return s;
    }
    let d = scale(sub(s.to, s.from), 1.0 / length);
    // the distance along the axis of the nearest flat ring beyond `at`, in direction `way` (+1 / -1)
    let ring = |at: f64, way: f64| -> Option<f64> {
        faces
            .iter()
            .filter_map(|f| {
                let local = around(f, s.from, d);
                let t = local[0].0;
                let flat = local.iter().all(|p| (p.0 - t).abs() < 0.01);
                let hugging = local.iter().all(|p| p.1 > 4.5 && p.1 < 9.0);
                let ahead = (t - at) * way;
                (flat && hugging && ahead > 0.5 && ahead <= 1.5).then_some(ahead)
            })
            .min_by(|a, b| a.total_cmp(b))
    };
    let (low, high) = (ring(0.0, -1.0), ring(length, 1.0));
    let (a, b) = (-low.unwrap_or(0.0), length + high.unwrap_or(0.0));
    Stretch { from: add(s.from, scale(d, a)), to: add(s.from, scale(d, b)), side: s.side }
}

/// One line the stretches lie on: its direction, the point of it nearest the origin, and what is on it.
struct Line {
    dir: [f64; 3],
    foot: [f64; 3],
    side: [f64; 3],
    intervals: Vec<(f64, f64)>,
}

/// Joins the stretches that lie on one line and are no farther than `gap` apart.
fn join(stretches: &[Stretch], gap: f64) -> Vec<Stretch> {
    let mut lines: Vec<Line> = Vec::new();
    for s in stretches {
        let v = sub(s.to, s.from);
        let mut d = scale(v, 1.0 / norm(v).max(1e-12));
        if d.iter().find(|c| c.abs() > 1e-6).is_some_and(|c| *c < 0.0) {
            d = scale(d, -1.0);
        }
        let foot = sub(s.from, scale(d, dot(s.from, d)));
        let (a, b) = (dot(s.from, d), dot(s.to, d));
        let interval = (a.min(b), a.max(b));
        match lines.iter_mut().find(|l| dot(l.dir, d) > 0.9999 && norm(sub(l.foot, foot)) < 0.5) {
            Some(l) => l.intervals.push(interval),
            None => lines.push(Line { dir: d, foot, side: s.side, intervals: vec![interval] }),
        }
    }
    let mut out = Vec::new();
    for Line { dir: d, foot, side, mut intervals } in lines {
        intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for (a, b) in intervals {
            match joined.last_mut() {
                Some(last) if a <= last.1 + gap => last.1 = last.1.max(b),
                _ => joined.push((a, b)),
            }
        }
        out.extend(joined.into_iter().map(|(a, b)| Stretch { from: add(foot, scale(d, a)), to: add(foot, scale(d, b)), side }));
    }
    out
}

/// Round holes from their rims: two rims on one line facing each other, with a wall between them, are
/// the ends of one hole.
fn holes(openings: &[([f64; 3], [f64; 3])], faces: &[[[f64; 3]; 3]]) -> Vec<Stretch> {
    let mut used = vec![false; openings.len()];
    let mut out = Vec::new();
    for (i, &(p, d)) in openings.iter().enumerate() {
        // the nearest rim ahead that looks back
        let other = openings
            .iter()
            .enumerate()
            .filter(|&(j, &(_, e))| j != i && !used[j] && dot(d, e) < -0.999)
            .filter_map(|(j, &(q, _))| {
                let v = sub(q, p);
                let t = dot(v, d);
                (t > 0.5 && norm(sub(v, scale(d, t))) < 0.5 && bored(faces, p, d, t)).then_some((j, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if used[i] {
            continue;
        }
        if let Some((j, t)) = other {
            used[i] = true;
            used[j] = true;
            out.push(Stretch { from: p, to: add(p, scale(d, t)), side: [0.0; 3] });
        }
    }
    let lonely = openings.iter().zip(&used).filter(|(_, used)| !**used);
    out.extend(lonely.map(|(&(p, d), _)| Stretch { from: p, to: add(p, scale(d, BLIND_DEPTH)), side: [0.0; 3] }));
    out
}

/// Whether this pin primitive starts with a collar, which stops it at the mouth of a hole.
fn collared(file: &str) -> bool {
    let name = normalize_file_name(file);
    let name = name.rsplit('/').next().and_then(|n| n.strip_suffix(".dat")).unwrap_or_default();
    ["confric", "confric3", "confric4", "confric5", "confric8", "confric9", "confric10", "confric11", "connect", "connect2", "connect3", "connect5", "connect6", "connect7", "connect8"].contains(&name)
}

/// The sides of the pins of a part that start at a collar: each a [`ConnectorKind::Pin`] from the
/// collar to the end of the pin (or to the next collar). A part with a hole stops against the collar
/// and can sit anywhere between it and the end.
pub fn pin_sides<S: Source>(resolver: &mut FileResolver<S>, part: &str) -> Result<Vec<Connector>, String> {
    let mut found = Found::default();
    walk(resolver, part, &IDENTITY, false, &mut Vec::new(), &mut found)?;
    // a part described by hand: its pins stop against the collar, the end nearer its middle
    let by_hand: Vec<Connector> = found
        .described
        .iter()
        .filter(|c| c.kind == ConnectorKind::Pin)
        .map(|c| if norm(c.from) <= norm(c.to) { *c } else { Connector { from: c.to, to: c.from, ..*c } })
        .collect();
    if !by_hand.is_empty() {
        // between two collars facing each other, the stretch of pin that joins them is a side too: a part sits on it
        // against either collar
        let mut out = by_hand.clone();
        for a in &by_hand {
            for b in &by_hand {
                if norm(sub(a.from, b.from)) > 1.0 {
                    out.push(Connector { from: a.from, to: b.from, ..*a });
                }
            }
        }
        return Ok(out);
    }
    let collars: Vec<([f64; 3], [f64; 3])> = found
        .markers
        .iter()
        .filter(|(kind, m, file)| {
            let unit = |v: [f64; 3]| (norm(v) - 1.0).abs() < 0.01;
            *kind == Marker::Pin && collared(file) && unit(apply_dir(m, [1.0, 0.0, 0.0])) && unit(apply_dir(m, [0.0, 0.0, 1.0]))
        })
        .map(|(_, m, _)| {
            let down = apply_dir(m, [0.0, -1.0, 0.0]);
            (apply(m, 0.0, 0.0, 0.0), scale(down, 1.0 / norm(down).max(1e-12)))
        })
        .collect();
    let pins: Vec<Connector> = connectors(resolver, part)?.into_iter().filter(|c| c.kind == ConnectorKind::Pin).collect();
    let mut out = Vec::new();
    for &(at, d) in &collars {
        let along = |p: [f64; 3]| dot(sub(p, at), d);
        let on_line = |p: [f64; 3]| norm(sub(sub(p, at), scale(d, along(p)))) < 0.5;
        // the far end of the pin this collar belongs to, toward the tip
        let Some(mut end) = pins.iter().filter(|c| on_line(c.from) && along(c.from).min(along(c.to)) < 0.5).map(|c| along(c.from).max(along(c.to))).find(|end| *end > 0.5) else { continue };
        for &(other, _) in &collars {
            if on_line(other) && along(other) > 0.5 && along(other) < end {
                end = along(other);
            }
        }
        out.push(Connector { kind: ConnectorKind::Pin, from: at, to: add(at, scale(d, end)), side: [0.0; 3] });
    }
    Ok(out)
}

/// The way the stem of a ball leaves it: from its middle toward the surfaces around it that are not the ball's own.
/// Zero when nothing is there, or when it is all around.
fn stem_of(faces: &[[[f64; 3]; 3]], centre: [f64; 3]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for f in faces {
        let far = f.map(|p| norm(sub(p, centre)));
        // the ball's own facets lie on its surface; the stem starts just outside it
        let own = far.iter().all(|d| (d - BALL_RADIUS).abs() < 0.3);
        let near = far.iter().all(|d| *d < 1.5 * BALL_RADIUS);
        if own || !near {
            continue;
        }
        let middle = scale(add(add(f[0], f[1]), f[2]), 1.0 / 3.0);
        let v = sub(middle, centre);
        sum = add(sum, scale(v, 1.0 / norm(v).max(1e-12)));
    }
    let long = norm(sum);
    if long < 1.0 {
        return [0.0; 3];
    }
    scale(sum, 1.0 / long)
}

/// The connectors of a part, in its own coordinates, sorted by kind.
pub fn connectors<S: Source>(resolver: &mut FileResolver<S>, part: &str) -> Result<Vec<Connector>, String> {
    let mut found = Found::default();
    walk(resolver, part, &IDENTITY, false, &mut Vec::new(), &mut found)?;

    let mut openings = Vec::new();
    let (mut profiles, mut ends, mut axles, mut bushes, mut pins) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut spheres, mut balls): (Vec<Connector>, Vec<[f64; 3]>) = (Vec::new(), Vec::new());
    for (kind, m, file) in &found.markers {
        let (across, up, depth) = (apply_dir(m, [1.0, 0.0, 0.0]), apply_dir(m, [0.0, 1.0, 0.0]), apply_dir(m, [0.0, 0.0, 1.0]));
        let origin = apply(m, 0.0, 0.0, 0.0);
        let unit = |v: [f64; 3]| (norm(v) - 1.0).abs() < 0.01;
        // balls and sockets are points, and only of one size, unstretched
        let sized = |v: [f64; 3], size: f64| (norm(v) - size).abs() < 0.01 * size;
        match kind {
            Marker::BallJoint | Marker::Socket { .. } if unit(across) && unit(up) && unit(depth) => {
                let way = if *kind == Marker::BallJoint { depth } else { scale(depth, -1.0) };
                let both = matches!(kind, Marker::Socket { both_ways: true });
                let kind = if *kind == Marker::BallJoint { ConnectorKind::Ball } else { ConnectorKind::BallSocket };
                spheres.push(Connector { kind, from: origin, to: if both { origin } else { add(origin, scale(way, BALL_REACH)) }, side: [0.0; 3] });
                continue;
            }
            Marker::Sphere if sized(across, BALL_RADIUS) && sized(up, BALL_RADIUS) && sized(depth, BALL_RADIUS) => {
                balls.push(origin);
                continue;
            }
            Marker::BallJoint | Marker::Socket { .. } | Marker::Sphere => continue,
            _ => {}
        }
        // the section must be the Technic one; the length (along the primitive's axis) may be scaled
        let full_size = if *kind == Marker::Bush { unit(across) && unit(up) } else { unit(across) && unit(depth) };
        if !full_size || norm(up) < 1e-9 {
            continue;
        }
        let arm = if matches!(kind, Marker::Opening | Marker::Pin) { [0.0; 3] } else { scale(across, 1.0 / norm(across)) };
        let along = |v: [f64; 3], length: f64| Stretch { from: origin, to: add(origin, scale(v, length)), side: arm };
        match kind {
            Marker::Opening => openings.push((origin, scale(up, 1.0 / norm(up)))),
            // some of these primitives are only lines, and reach past the surfaces they edge
            Marker::Profile => {
                if !own_faces(resolver, file)?.is_empty() {
                    profiles.push(along(up, 1.0));
                }
            }
            Marker::AxleEnd => ends.push(along(up, 2.5 / norm(up))),
            Marker::Axle20 => axles.push(along(up, -20.0 / norm(up))),
            Marker::Bush => bushes.push(Stretch { from: apply(m, 0.0, 0.0, -10.0), to: apply(m, 0.0, 0.0, 10.0), side: arm }),
            Marker::BallJoint | Marker::Sphere | Marker::Socket { .. } => {}
            Marker::Pin => {
                // as long as the primitive reaches below its origin
                let reach = own_faces(resolver, file)?.iter().flatten().map(|p| -p[1]).fold(0.0, f64::max);
                if reach > 1.0 {
                    pins.push(along(up, -reach));
                }
            }
        }
    }

    // A profile is an axle when an axle end finishes it, or when nothing of the part is around it.
    let near = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 4.5;
    let mut cross = bushes;
    for s in join(&profiles, 4.5) {
        let ended = ends.iter().chain(&axles).any(|e| [e.from, e.to].iter().any(|p| near(*p, s.from) || near(*p, s.to)));
        if ended || !surrounded(&found.faces, &s) {
            axles.push(s);
        } else {
            cross.push(s);
        }
    }
    axles.extend(ends);

    let cross: Vec<Stretch> = join(&cross, 0.5).into_iter().map(|s| rimmed(&found.faces, s)).collect();
    // what is described by hand says better than the markers of the same part
    let pins = if found.described.iter().any(|c| c.kind == ConnectorKind::Pin) { Vec::new() } else { pins };
    let groups = [
        (ConnectorKind::RoundHole, join(&holes(&openings, &found.faces), 0.1)),
        (ConnectorKind::CrossHole, cross),
        (ConnectorKind::Pin, join(&pins, 0.5)),
        // notches interrupt the profile
        (ConnectorKind::Axle, join(&axles, 4.5)),
    ];
    let mut out: Vec<Connector> = groups.into_iter().flat_map(|(kind, list)| list.into_iter().map(move |s| Connector { kind, from: s.from, to: s.to, side: s.side })).collect();
    out.extend(found.described.iter().copied());
    // a ball made of a sphere only: its stem is where the rest of the part leaves it
    for centre in balls {
        let way = stem_of(&found.faces, centre);
        out.push(Connector { kind: ConnectorKind::Ball, from: centre, to: add(centre, scale(way, BALL_REACH)), side: [0.0; 3] });
    }
    out.extend(spheres);
    out.sort_by(|a, b| (a.kind, a.from.map(|v| v.round() as i64)).cmp(&(b.kind, b.from.map(|v| v.round() as i64))));
    Ok(out)
}
