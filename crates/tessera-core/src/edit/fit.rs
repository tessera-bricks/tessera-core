//! How the parts of one file sit against each other: parts that run into one another, studs that do
//! not line up with what they plug into, a part that rests above its neighbour without touching it,
//! a part that touches nothing. Boxes and stud positions only (LDU, the file's frame), no GPU.
//!
//! Prudent by design: a part that is not turned by quarter turns is left out (a box says nothing about
//! it), and every finding is a hint to look at, not a verdict (hinges, flexible parts, parts held by a
//! chain or a hollow the box cannot see...).

use crate::edit::{Aabb, PartInfo};
use crate::math::{apply, apply_dir, Mat};

/// A part of the file to look at.
pub struct Item<'a> {
    pub id: u64,
    pub line: usize,
    pub part: &'a str,
    pub matrix: Mat,
    pub info: &'a PartInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The bodies share a volume.
    Overlap,
    /// A stud meets a part whose own studs are not on the same lattice (offset not a multiple of 10 LDU).
    StudOffset,
    /// A part rests above another one, a little off: not seated on its studs.
    NotSeated,
    /// Touches no other part.
    Floating,
}

pub struct Finding {
    /// The part the finding is about, and the other one (when there is one).
    pub id: u64,
    pub line: usize,
    pub other: Option<usize>,
    pub kind: Kind,
    /// LDU: the depth of the overlap, the offset of the studs, the distance above the studs, the distance to the nearest part.
    pub score: f64,
    /// The move of `id` that would put it right (world axes), when there is one.
    pub nudge: Option<[f64; 3]>,
}

/// Each row of the matrix has one entry of ±1 and the others 0: the part is turned by quarter turns.
pub fn quarter_turned(m: &Mat) -> bool {
    [0, 4, 8].iter().all(|&r| {
        let row = &m[r..r + 3];
        row.iter().filter(|v| (v.abs() - 1.0).abs() < 0.01).count() == 1 && row.iter().filter(|v| v.abs() < 0.01).count() == 2
    })
}

#[derive(Clone, Copy, Default)]
struct Meet {
    seated: Option<(f64, [f64; 3], usize)>,
    above: Option<(f64, usize)>,
}

/// The height of a stud above the body.
const STUD_HEIGHT: f64 = 4.5;
const NEAR: f64 = 24.0;
/// A box closer than this is touching (the stud height of a part plugged in is inside).
const TOUCH: f64 = 1.0;
/// Overlaps and offsets smaller than this are not reported.
const MIN_DEPTH: f64 = 1.0;

fn world(m: &Mat, s: [f32; 3]) -> [f64; 3] {
    apply(m, s[0] as f64, s[1] as f64, s[2] as f64)
}

fn gap(a: &Aabb, b: &Aabb) -> f64 {
    let d = |i: usize| (a.min[i] - b.max[i]).max(b.min[i] - a.max[i]).max(0.0);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// How far `x` is from the nearest multiple of `step`.
fn off_lattice(x: f64, step: f64) -> f64 {
    let r = x.rem_euclid(step);
    r.min(step - r)
}

pub fn check(items: &[Item]) -> Vec<Finding> {
    analyse(items).0
}

/// The findings, and the ids of the parts that are seated on (or take) a stud of a neighbour, on its lattice.
pub fn analyse(items: &[Item]) -> (Vec<Finding>, std::collections::HashSet<u64>) {
    let usable: Vec<usize> = (0..items.len()).filter(|&i| quarter_turned(&items[i].matrix)).collect();
    let boxes: Vec<Aabb> = items.iter().map(|it| Aabb::of(it.info, &it.matrix)).collect();
    let solids: Vec<Vec<Aabb>> = items.iter().map(|it| Aabb::solids(it.info, &it.matrix)).collect();
    // the lattice the studs and tubes of each part define, seen from outside
    let lattice: Vec<Vec<[f64; 3]>> = items.iter().map(|it| it.info.studs.iter().chain(&it.info.tubes).map(|s| world(&it.matrix, *s)).collect()).collect();
    let studs: Vec<Vec<([f64; 3], [f64; 3])>> = items
        .iter()
        .map(|it| {
            it.info
                .studs
                .iter()
                .zip(&it.info.stud_axes)
                .map(|(s, a)| {
                    let p = world(&it.matrix, *s);
                    (p, apply_dir(&it.matrix, a.map(f64::from)))
                })
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    let mut nearest = vec![f64::MAX; items.len()];
    // what each stud of each part meets: the best seated neighbour (offset, nudge, part) and the nearest part resting above it
    let mut meets: Vec<Vec<Meet>> = studs.iter().map(|v| vec![Meet::default(); v.len()]).collect();
    // sweep along X: only boxes that come within NEAR of each other are looked at
    let mut order = usable.clone();
    order.sort_by(|&a, &b| boxes[a].min[0].total_cmp(&boxes[b].min[0]));
    for (n, &i) in order.iter().enumerate() {
        for &j in &order[n + 1..] {
            if boxes[j].min[0] > boxes[i].max[0] + NEAR {
                break;
            }
            let d = gap(&boxes[i], &boxes[j]);
            if d > NEAR {
                continue;
            }
            nearest[i] = nearest[i].min(d);
            nearest[j] = nearest[j].min(d);
            // bodies that run into one another: only for parts whose body is a block of studs and tubes; a Technic
            // pin, an axle or a liftarm goes through the holes of the next one, and a box cannot tell
            let solid = |k: usize| !items[k].info.studs.is_empty() || !items[k].info.tubes.is_empty();
            let both_solid = solid(i) && solid(j);
            let depth = solids[i]
                .iter()
                .flat_map(|a| solids[j].iter().map(move |b| (a, b)))
                .filter(|(a, b)| both_solid && a.collides(b, MIN_DEPTH * 0.5))
                .map(|(a, b)| {
                    let d = |lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64| hi_a.min(hi_b) - lo_a.max(lo_b);
                    let (dx, dy, dz) = (d(a.min[0], a.max[0], b.min[0], b.max[0]), d(a.min[1], a.max[1], b.min[1], b.max[1]), d(a.min[2], a.max[2], b.min[2], b.max[2]));
                    // a stud in its tube, on whatever side it points: the boxes meet over the height of a stud, that is not a collision
                    let least = dx.min(dy).min(dz);
                    if least <= STUD_HEIGHT { 0.0 } else { least }
                })
                .fold(0.0_f64, f64::max);
            if depth >= MIN_DEPTH {
                // said once, on the part that comes later in the file
                let (me, other) = if items[i].line > items[j].line { (i, j) } else { (j, i) };
                out.push(Finding { id: items[me].id, line: items[me].line, other: Some(other), kind: Kind::Overlap, score: depth, nudge: None });
                continue;
            }
            // studs that plug into the other part: what each stud meets, kept per stud
            for (a, b) in [(i, j), (j, i)] {
                if lattice[b].is_empty() {
                    continue;
                }
                for (n, (p, axis)) in studs[a].iter().enumerate() {
                    // vertical studs only
                    if axis[1].abs() < 0.99 {
                        continue;
                    }
                    let toward = axis[1].signum(); // -1: up (Y is down), the part that takes it is above
                    // the box of B under which the stud is (B's columns when it has hollows or levels), its face on the
                    // side of the studs, and how far that is from their base
                    let hit = solids[b]
                        .iter()
                        .filter(|bx| p[0] > bx.min[0] + 1.0 && p[0] < bx.max[0] - 1.0 && p[2] > bx.min[2] + 1.0 && p[2] < bx.max[2] - 1.0)
                        .map(|bx| if toward < 0.0 { bx.max[1] } else { bx.min[1] } - p[1])
                        .filter(|dy| dy * toward >= -TOUCH && dy.abs() <= 8.0)
                        .min_by(|u, v| u.abs().total_cmp(&v.abs()));
                    let Some(dy) = hit else { continue };
                    let state = &mut meets[a][n];
                    if dy.abs() <= TOUCH {
                        // seated: how far the stud is from B's lattice (a multiple of 10 on both axes is a fit: 20, and the half step of a jumper)
                        let site = lattice[b].iter().min_by(|u, v| ((u[0] - p[0]).powi(2) + (u[2] - p[2]).powi(2)).total_cmp(&((v[0] - p[0]).powi(2) + (v[2] - p[2]).powi(2)))).copied().unwrap();
                        let (rx, rz) = (p[0] - site[0], p[2] - site[2]);
                        let off = (off_lattice(rx, 10.0).powi(2) + off_lattice(rz, 10.0).powi(2)).sqrt();
                        let snap = |r: f64| (r / 10.0).round() * 10.0 - r;
                        let nudge = [snap(rx), 0.0, snap(rz)];
                        if state.seated.is_none_or(|(o, _, _)| off < o) {
                            state.seated = Some((off, nudge, b));
                        }
                    } else if state.above.is_none_or(|(d, _)| dy.abs() < d.abs()) {
                        state.above = Some((dy, b));
                    }
                }
            }
        }
    }
    // a stud that nothing seats on, with a part right above it: that part is not seated
    for a in 0..items.len() {
        let mut off: Option<(f64, [f64; 3], usize)> = None;
        let mut above: Option<(f64, usize)> = None;
        for st in &meets[a] {
            match (st.seated, st.above) {
                (Some((o, nudge, b)), _) => {
                    if o >= MIN_DEPTH && off.is_none_or(|x| o < x.0) {
                        off = Some((o, nudge, b));
                    }
                }
                (None, Some((dy, b))) if above.is_none_or(|x| dy.abs() < x.0.abs()) => above = Some((dy, b)),
                _ => {}
            }
        }
        if let Some((o, nudge, b)) = off {
            out.push(Finding { id: items[a].id, line: items[a].line, other: Some(b), kind: Kind::StudOffset, score: o, nudge: Some(nudge) });
        } else if let Some((dy, b)) = above {
            // the part above rests off the studs: the fix moves it down onto them
            out.push(Finding { id: items[b].id, line: items[b].line, other: Some(a), kind: Kind::NotSeated, score: dy.abs(), nudge: Some([0.0, -dy, 0.0]) });
        }
    }
    if usable.len() > 1 {
        for &i in &usable {
            if nearest[i] > TOUCH {
                out.push(Finding { id: items[i].id, line: items[i].line, other: None, kind: Kind::Floating, score: nearest[i].min(NEAR), nudge: None });
            }
        }
    }
    // a stud seated on a neighbour's lattice joins the two parts
    let mut joined = std::collections::HashSet::new();
    for a in 0..items.len() {
        for st in &meets[a] {
            if let Some((o, _, b)) = st.seated {
                if o < MIN_DEPTH {
                    joined.insert(items[a].id);
                    joined.insert(items[b].id);
                }
            }
        }
    }
    // one finding of each kind per part and neighbour
    out.sort_by_key(|f| (f.line, f.kind as u8, f.other));
    out.dedup_by(|a, b| a.id == b.id && a.kind == b.kind && a.other == b.other);
    (out, joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brick() -> PartInfo {
        // a 1x1 brick: 20 wide, 24 high, and a stud 4 high on top
        PartInfo { min: [-10.0, -28.0, -10.0], max: [10.0, 0.0, 10.0], studs: vec![[0.0, -24.0, 0.0]], stud_axes: vec![[0.0, -1.0, 0.0]], tubes: vec![], columns: vec![] }
    }

    fn at(id: u64, line: usize, x: f64, y: f64, z: f64, info: &PartInfo) -> Item<'_> {
        Item { id, line, part: "3005.dat", matrix: [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., z], info }
    }

    #[test]
    fn a_stack_is_clean_and_each_fault_is_found() {
        let b = brick();
        let kinds = |items: &[Item]| check(items).iter().map(|f| f.kind).collect::<Vec<_>>();
        assert!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 0.0, -24.0, 0.0, &b)]).is_empty(), "seated on the stud");
        assert_eq!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 5.0, -24.0, 0.0, &b)]), vec![Kind::StudOffset], "5 LDU off");
        assert_eq!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 0.0, -28.0, 0.0, &b)]), vec![Kind::NotSeated], "4 LDU above");
        assert_eq!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 0.0, -10.0, 0.0, &b)]), vec![Kind::Overlap], "inside the brick");
        assert!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 200.0, 0.0, 0.0, &b)]).iter().all(|k| *k == Kind::Floating), "far away");
        assert!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 20.0, 0.0, 0.0, &b)]).is_empty(), "side by side, touching");
        assert!(kinds(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 10.0, -24.0, 0.0, &b)]).is_empty(), "half a stud off is a jumper: allowed");
    }

    #[test]
    fn the_nudge_puts_the_part_back() {
        let b = brick();
        let f = check(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 5.0, -24.0, 0.0, &b)]);
        let nudge = f[0].nudge.unwrap();
        assert!((nudge[0].abs() - 5.0).abs() < 1e-9);
        let f = check(&[at(1, 1, 0.0, 0.0, 0.0, &b), at(2, 2, 0.0, -28.0, 0.0, &b)]);
        assert_eq!(f[0].id, 2);
        assert!((f[0].nudge.unwrap()[1] - 4.0).abs() < 1e-9, "down by 4");
    }

    #[test]
    fn a_tilted_part_is_left_alone() {
        let b = brick();
        let tilted = Item { id: 2, line: 2, part: "3005.dat", matrix: [0.9, 0.4, 0., 0., -0.4, 0.9, 0., -10., 0., 0., 1., 0.], info: &b };
        assert!(check(&[at(1, 1, 0.0, 0.0, 0.0, &b), tilted]).is_empty());
    }
}
