//! Putting parts where they go: grid snapping, resting on the part below, turning.

use super::{Aabb, PartInfo, MAX_CLIMB, STUD_PITCH};
use crate::math::{apply, Mat, IDENTITY};
use crate::transform::{rotate, Axis, Frame, Pivot};

/// Rounds a movement to whole steps of `step`.
pub fn snap_delta(d: f64, step: f64) -> f64 {
    (d / step).round() * step
}

/// Vertical movement that makes `moving` rest on the highest surface below its footprint.
///
/// Only parts that are not entirely above `moving` count: a part sitting on it (or a bridge over
/// it) is not a floor, and taking it for one made a part climb onto what it carries. Among the
/// rest, only surfaces at most [`MAX_CLIMB`] above its current bottom count (so a part can step
/// onto a stack but does not jump onto a ceiling), and anything below is fair game: it falls.
/// With no surface under it, it falls to the ground.
pub fn rest_dy(moving: &Aabb, others: &[Aabb]) -> f64 {
    const TOUCH: f64 = 0.5;
    let floor = others
        .iter()
        // `max[1]` is the other part's bottom: at or above the top of `moving` = it is over it.
        .filter(|o| o.max[1] > moving.top + TOUCH)
        .filter(|o| o.overlaps_xz(moving, 1.0) && o.top >= moving.max[1] - MAX_CLIMB)
        .map(|o| o.top)
        .fold(0.0_f64, f64::min); // the ground (0) unless a part reaches higher (smaller Y)
    floor - moving.max[1]
}

pub fn translated(m: &Mat, dx: f64, dy: f64, dz: f64) -> Mat {
    let mut r = *m;
    r[3] += dx;
    r[7] += dy;
    r[11] += dz;
    r
}

/// Exact rotation about the vertical by `quarters` quarter turns, about the world origin. A positive
/// turn is counter-clockwise seen from above on screen.
pub fn rot_y_quarters(quarters: i32) -> Mat {
    turn_world(&IDENTITY, 1, quarters, [0.0; 3])
}

/// Turns a placement by `quarters` quarter turns about an axis of the world as seen on screen
/// (`axis` 0, 1, 2), through `pivot`: [`rotate`] in [`Frame::Screen`]. The Y ring of a gizmo turns
/// like `rotate_part(.., 1)`.
pub fn turn_world(m: &Mat, axis: usize, quarters: i32, pivot: [f64; 3]) -> Mat {
    turn_world_degrees(m, axis, 90.0 * f64::from(quarters), pivot)
}

/// [`turn_world`] by any angle, in degrees.
pub fn turn_world_degrees(m: &Mat, axis: usize, degrees: f64, pivot: [f64; 3]) -> Mat {
    rotate(m, Axis::from_index(axis).in_frame(Frame::Screen), degrees, Pivot::Point(pivot))
}

/// The point a quarter turn about the vertical goes through, so that what is turned stays where it
/// is and on its grid: the point nearest `centre` that is a corner of the grid cells, or the middle
/// of one (`faces`: where the cell faces fall along X and Z, see [`grid_faces`]). When several are
/// as near (a 2 x 3 plate) the choice is made in the frame of `m`, the part turned, so that it is
/// the same point of the part at every turn: four turns bring it back exactly.
pub fn spin_pivot(centre: [f64; 3], m: &Mat, faces: [f64; 2]) -> [f64; 3] {
    const HALF: f64 = STUD_PITCH / 2.0;
    let first = [0, 1].map(|k| ((centre[2 * k] - faces[k]) / HALF).round() as i64);
    let mut best: Option<(f64, [f64; 2], [f64; 3])> = None;
    for i in first[0] - 2..=first[0] + 2 {
        for k in first[1] - 2..=first[1] + 2 {
            if (i - k).rem_euclid(2) != 0 {
                continue;
            }
            let at = [faces[0] + i as f64 * HALF, centre[1], faces[1] + k as f64 * HALF];
            let d = [at[0] - centre[0], at[2] - centre[2]];
            let far = d[0].hypot(d[1]);
            // the way from the centre, as the part sees it
            let own = [m[0] * d[0] + m[8] * d[1], m[2] * d[0] + m[10] * d[1]];
            let better = best.is_none_or(|b| far < b.0 - 1e-3 || (far < b.0 + 1e-3 && (own[0] < b.1[0] - 1e-3 || (own[0] < b.1[0] + 1e-3 && own[1] < b.1[1] - 1e-3))));
            if better {
                best = Some((far, own, at));
            }
        }
    }
    best.map_or(centre, |b| b.2)
}

/// Turns a placed part by quarter turns about the vertical, where it is and on its grid (see
/// [`spin_pivot`]).
pub fn rotate_part(m: &Mat, info: &PartInfo, quarters: i32) -> Mat {
    let b = Aabb::of(info, m);
    let centre = [0, 1, 2].map(|i| (b.min[i] + b.max[i]) * 0.5);
    turn_world(m, 1, quarters, spin_pivot(centre, m, grid_faces(info, m)))
}

/// Where a face of the part's body falls on the 20 LDU grid, along X and Z of the world: what a part
/// is aligned by, so that its footprint covers whole cells.
///
/// LDraw bodies end a multiple of 10 LDU from the part's origin: when both sides of the box do, a
/// whole number of studs apart, the box says it. Else something sticks out (a side stud, 4 LDU; the
/// arch of a mudguard) and the studs on top say it, when there are several and they agree (those on
/// the sides are lower down, and would not); failing that,
/// the side of the box that does fall on the grid.
pub fn grid_faces(info: &PartInfo, m: &Mat) -> [f64; 2] {
    let b = Aabb::of(info, m);
    let studs: Vec<[f64; 3]> = info.studs.iter().map(|s| apply(m, s[0] as f64, s[1] as f64, s[2] as f64)).collect();
    [(0, m[3]), (2, m[11])].map(|(axis, origin)| {
        let near = |v: f64, step: f64| {
            let r = v.rem_euclid(step);
            r.min(step - r) < 0.01
        };
        let whole = |edge: &f64| near(edge - origin, STUD_PITCH / 2.0);
        let (lo, hi) = (b.min[axis], b.max[axis]);
        let by_box = whole(&lo) && whole(&hi) && near(hi - lo, STUD_PITCH);
        let by_studs = || {
            let highest = studs.iter().map(|s| s[1]).fold(f64::MAX, f64::min);
            let top: Vec<&[f64; 3]> = studs.iter().filter(|s| s[1] < highest + 0.5).collect();
            let first = top.first()?[axis];
            (top.len() > 1 && top.iter().all(|s| near(s[axis] - first, STUD_PITCH))).then_some(first + STUD_PITCH / 2.0)
        };
        // nothing says it: take the part for one cell around its origin
        let face = if by_box { lo } else { by_studs().or_else(|| [lo, hi].into_iter().find(whole)).unwrap_or(origin + STUD_PITCH / 2.0) };
        let phase = face.rem_euclid(STUD_PITCH);
        if STUD_PITCH - phase < 0.01 { 0.0 } else { phase }
    })
}

pub fn identity_at(x: f64, y: f64, z: f64) -> Mat {
    translated(&IDENTITY, x, y, z)
}
