//! Moving and turning placements, and going from one frame of coordinates to another.
//!
//! A [`Mat`] places a part: it takes the part's own coordinates to those of whatever holds it. All
//! of them are LDraw's (LDU, Y pointing down) unless a [`Frame`] says otherwise.
//!
//! ```
//! use tessera_core::math::IDENTITY;
//! use tessera_core::transform::{rotate, translate, Axis, Constraint, Frame, Pivot};
//!
//! // a quarter turn about the vertical as seen on screen, around a point of the part
//! let turned = rotate(&IDENTITY, Axis::Y.in_frame(Frame::Screen), 90.0, Pivot::Local([10.0, 0.0, 0.0]));
//! // then a drag held on the part's own X axis, by whole half studs
//! let moved = translate(&turned, [3.0, 7.0, 26.0], Constraint::Axis(Axis::X.in_frame(Frame::Local(turned))), Some(10.0));
//! // the turn put the origin at z = -10; 26 along the part's X, now the world's Z, snaps to 30
//! assert_eq!([moved[3], moved[7], moved[11]], [10.0, 0.0, 20.0]);
//! ```

use crate::math::{apply, apply_dir, inverse, mul, Mat};
use glam::{DMat3, DVec3};

/// From the axes seen on screen (X right, Y up, Z toward the viewer) to LDraw's: half a turn about
/// X. It is its own inverse.
const SCREEN: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0];

/// The coordinates something is expressed in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Frame {
    /// The model's: LDraw axes.
    World,
    /// The world as seen on screen: Y up.
    Screen,
    /// Those of a part or a sub-model placed in the world by this matrix.
    Local(Mat),
}

impl Frame {
    /// The matrix taking these coordinates to the world's.
    pub fn to_world(self) -> Mat {
        match self {
            Frame::World => crate::math::IDENTITY,
            Frame::Screen => SCREEN,
            Frame::Local(m) => m,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Axis {
    X,
    Y,
    Z,
    /// Any direction; its length does not matter.
    Along([f64; 3]),
}

impl Axis {
    /// 0, 1, 2 are X, Y, Z (anything else is Z).
    pub fn from_index(i: usize) -> Axis {
        match i {
            0 => Axis::X,
            1 => Axis::Y,
            _ => Axis::Z,
        }
    }

    fn vector(self) -> [f64; 3] {
        match self {
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => [0.0, 1.0, 0.0],
            Axis::Z => [0.0, 0.0, 1.0],
            Axis::Along(v) => v,
        }
    }

    pub fn in_frame(self, frame: Frame) -> Direction {
        Direction { axis: self, frame }
    }
}

/// An axis of a given frame. A bare [`Axis`] is one of the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Direction {
    pub axis: Axis,
    pub frame: Frame,
}

impl From<Axis> for Direction {
    fn from(axis: Axis) -> Direction {
        axis.in_frame(Frame::World)
    }
}

impl Direction {
    /// The unit vector it points along in the world; `None` when it has no length.
    pub fn vector(self) -> Option<[f64; 3]> {
        DVec3::from(apply_dir(&self.frame.to_world(), self.axis.vector())).try_normalize().map(|v| v.to_array())
    }
}

/// The point a turn goes through.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pivot {
    /// The origin of what is turned.
    Origin,
    /// A point of the world.
    Point([f64; 3]),
    /// A point of what is turned, in its own coordinates (a stud, a hole, a corner).
    Local([f64; 3]),
}

/// How a move is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Constraint {
    Free,
    /// Along this axis only.
    Axis(Direction),
    /// In the plane this axis is square to (`Y`: the plane of the two other axes of its frame).
    Plane(Direction),
}

/// `p`, given in `from`, as seen in `to`. `None` when `to` is flattened and cannot be gone back into.
pub fn convert_point(p: [f64; 3], from: Frame, to: Frame) -> Option<[f64; 3]> {
    convert_points(&[p], from, to).map(|v| v[0])
}

pub fn convert_points(points: &[[f64; 3]], from: Frame, to: Frame) -> Option<Vec<[f64; 3]>> {
    let m = mul(&inverse(&to.to_world())?, &from.to_world());
    Some(points.iter().map(|p| apply(&m, p[0], p[1], p[2])).collect())
}

/// A movement or a direction, which has no position.
pub fn convert_vector(v: [f64; 3], from: Frame, to: Frame) -> Option<[f64; 3]> {
    Some(apply_dir(&mul(&inverse(&to.to_world())?, &from.to_world()), v))
}

/// A placement held by `from`, as one held by `to` (what a part moved into a sub-model needs).
pub fn convert_placement(m: &Mat, from: Frame, to: Frame) -> Option<Mat> {
    Some(mul(&inverse(&to.to_world())?, &mul(&from.to_world(), m)))
}

/// Turns a placement by `degrees` about `about`, through `pivot`. A positive turn is
/// counter-clockwise seen from the end the axis points to. Quarter turns are exact. A placement
/// whose axes were square stays so, whatever rounding it came with. Unchanged when the axis has no
/// length or the angle is not a number.
pub fn rotate(m: &Mat, about: impl Into<Direction>, degrees: f64, pivot: Pivot) -> Mat {
    let Some(u) = about.into().vector() else { return *m };
    if !degrees.is_finite() {
        return *m;
    }
    let origin = [m[3], m[7], m[11]];
    let pivot = DVec3::from(match pivot {
        Pivot::Origin => origin,
        Pivot::Point(p) => p,
        Pivot::Local(p) => apply(m, p[0], p[1], p[2]),
    });
    let r = rotation(DVec3::from(u), degrees);
    let linear = r * linear_of(m);
    let t = pivot + r * (DVec3::from(origin) - pivot);
    cleaned(&squared(&assemble(linear, t)))
}

/// What is left of a movement `delta` (world) once held by `constraint`, by whole `step`s when there
/// is one: along the axis, or along each axis of the plane's frame.
pub fn constrain(delta: [f64; 3], constraint: Constraint, step: Option<f64>) -> [f64; 3] {
    let step = step.filter(|s| *s > 0.0);
    let snap = |v: f64| step.map_or(v, |s| (v / s).round() * s);
    let snapped = |v: DVec3| DVec3::new(snap(v.x), snap(v.y), snap(v.z));
    let d = DVec3::from(delta);
    let out = match constraint {
        Constraint::Free => snapped(d),
        Constraint::Axis(a) => a.vector().map_or(DVec3::ZERO, |u| DVec3::from(u) * snap(d.dot(DVec3::from(u)))),
        Constraint::Plane(normal) => {
            let index = match normal.axis {
                Axis::X => Some(0),
                Axis::Y => Some(1),
                Axis::Z => Some(2),
                Axis::Along(_) => None,
            };
            let held = index.and_then(|i| {
                let mut own = convert_vector(delta, Frame::World, normal.frame)?;
                own[i] = 0.0;
                convert_vector(snapped(DVec3::from(own)).to_array(), normal.frame, Frame::World)
            });
            match (held, normal.vector()) {
                (Some(v), _) => DVec3::from(v),
                (None, Some(n)) => {
                    let flat = |v: DVec3| v - DVec3::from(n) * v.dot(DVec3::from(n));
                    flat(snapped(flat(d)))
                }
                (None, None) => DVec3::ZERO,
            }
        }
    };
    out.to_array()
}

/// Moves a placement by what `constraint` and `step` leave of `delta` (world).
pub fn translate(m: &Mat, delta: [f64; 3], constraint: Constraint, step: Option<f64>) -> Mat {
    let d = constrain(delta, constraint, step);
    let mut out = *m;
    out[3] += d[0];
    out[7] += d[1];
    out[11] += d[2];
    cleaned(&out)
}

/// The rotation about the unit vector `u`, with an exact sine and cosine for quarter turns.
fn rotation(u: DVec3, degrees: f64) -> DMat3 {
    let quarters = degrees / 90.0;
    let (s, c) = if (quarters - quarters.round()).abs() < 1e-9 {
        match (quarters.round() as i64).rem_euclid(4) {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        }
    } else {
        degrees.to_radians().sin_cos()
    };
    let k = u * (1.0 - c);
    DMat3::from_cols(
        DVec3::new(c + k.x * u.x, k.x * u.y + s * u.z, k.x * u.z - s * u.y),
        DVec3::new(k.y * u.x - s * u.z, c + k.y * u.y, k.y * u.z + s * u.x),
        DVec3::new(k.z * u.x + s * u.y, k.z * u.y - s * u.x, c + k.z * u.z),
    )
}

fn linear_of(m: &Mat) -> DMat3 {
    DMat3::from_cols(DVec3::new(m[0], m[4], m[8]), DVec3::new(m[1], m[5], m[9]), DVec3::new(m[2], m[6], m[10]))
}

fn assemble(l: DMat3, t: DVec3) -> Mat {
    let (a, b, c) = (l.x_axis, l.y_axis, l.z_axis);
    [a.x, b.x, c.x, t.x, a.y, b.y, c.y, t.y, a.z, b.z, c.z, t.z]
}

/// Puts the axes of a placement back at right angles when they nearly are (the rounding of a file
/// adds up turn after turn), and their lengths back to 1 when they nearly are. A sheared placement
/// is left as it is.
fn squared(m: &Mat) -> Mat {
    let l = linear_of(m);
    let axes = [l.x_axis, l.y_axis, l.z_axis];
    let long = axes.map(DVec3::length);
    let nearly_square = long.iter().all(|&v| v > 1e-6) && [(0, 1), (0, 2), (1, 2)].iter().all(|&(a, b)| axes[a].dot(axes[b]).abs() < 1e-3 * long[a] * long[b]);
    if !nearly_square {
        return *m;
    }
    let x = axes[0].normalize();
    let y = (axes[1] - x * axes[1].dot(x)).normalize();
    // on the side the third axis was: a mirrored part stays mirrored
    let z = x.cross(y) * x.cross(y).dot(axes[2]).signum();
    let length = |v: f64| if (v - 1.0).abs() < 2e-4 { 1.0 } else { v };
    assemble(DMat3::from_cols(x * length(long[0]), y * length(long[1]), z * length(long[2])), DVec3::new(m[3], m[7], m[11]))
}

/// Takes off the dust of the arithmetic: what is a hair from a whole number is that number.
fn cleaned(m: &Mat) -> Mat {
    m.map(|v| if (v - v.round()).abs() < 1e-9 { v.round() + 0.0 } else { v })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{det, IDENTITY};

    fn near(a: &[f64], b: &[f64]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
    }

    #[test]
    fn a_turn_goes_about_the_axis_of_the_frame_asked_for() {
        // a part laid on its side: its own Y is the world's X
        let lying = rotate(&IDENTITY, Axis::Z, -90.0, Pivot::Origin);
        assert!(near(&Axis::Y.in_frame(Frame::Local(lying)).vector().unwrap(), &[1.0, 0.0, 0.0]));
        let spun = rotate(&lying, Axis::Y.in_frame(Frame::Local(lying)), 90.0, Pivot::Origin);
        assert_eq!(spun, rotate(&lying, Axis::X, 90.0, Pivot::Origin));
        // the screen's Y is LDraw's -Y
        assert_eq!(rotate(&IDENTITY, Axis::Y.in_frame(Frame::Screen), 90.0, Pivot::Origin), rotate(&IDENTITY, Axis::Y, -90.0, Pivot::Origin));
        // a third of a turn about a diagonal takes X to Y, exactly once cleaned
        let third = rotate(&IDENTITY, Axis::Along([1.0, 1.0, 1.0]), 120.0, Pivot::Origin);
        assert_eq!(third, [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(rotate(&IDENTITY, Axis::Along([0.0; 3]), 90.0, Pivot::Origin), IDENTITY);
    }

    #[test]
    fn the_pivot_stays_where_it_is() {
        let m: Mat = [1.0, 0.0, 0.0, 40.0, 0.0, 1.0, 0.0, -24.0, 0.0, 0.0, 1.0, 20.0];
        let stud = [10.0, 0.0, -10.0];
        let at = apply(&m, stud[0], stud[1], stud[2]);
        let turned = rotate(&m, Axis::Y, 37.0, Pivot::Local(stud));
        assert!(near(&apply(&turned, stud[0], stud[1], stud[2]), &at));
        let origin = rotate(&m, Axis::Y, 37.0, Pivot::Origin);
        assert_eq!([origin[3], origin[7], origin[11]], [40.0, -24.0, 20.0]);
    }

    #[test]
    fn rounding_does_not_add_up_and_a_mirror_stays_one() {
        // 30 degrees as a file writes it with 4 decimals, mirrored
        let mut m: Mat = [-0.866, 0.0, 0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 0.0, 0.866, 0.0];
        for _ in 0..12 {
            m = rotate(&m, Axis::Y, 30.0, Pivot::Origin);
        }
        let l = linear_of(&m);
        assert!(near(&[l.x_axis.length(), l.y_axis.length(), l.z_axis.length(), l.x_axis.dot(l.z_axis)], &[1.0, 1.0, 1.0, 0.0]), "{m:?}");
        assert!(det(&m) < 0.0);
        // a sheared one is not squared
        let sheared: Mat = [1.0, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        assert_eq!(rotate(&sheared, Axis::Y, 360.0, Pivot::Origin), sheared);
    }

    #[test]
    fn a_move_is_held_and_snapped() {
        let d = [13.0, 18.0, -26.0];
        assert_eq!(constrain(d, Constraint::Free, Some(10.0)), [10.0, 20.0, -30.0]);
        assert_eq!(constrain(d, Constraint::Axis(Axis::Y.into()), Some(8.0)), [0.0, 16.0, 0.0]);
        assert_eq!(constrain(d, Constraint::Plane(Axis::Y.into()), Some(20.0)), [20.0, 0.0, -20.0]);
        let flat = constrain(d, Constraint::Plane(Axis::Along([1.0, 1.0, 0.0]).into()), None);
        assert!((flat[0] + flat[1]).abs() < 1e-9);
        // along the axis of a part turned by 45 degrees: the step is a length on that axis
        let turned = rotate(&IDENTITY, Axis::Y, 45.0, Pivot::Origin);
        let along = constrain([20.0, 0.0, -20.0], Constraint::Axis(Axis::X.in_frame(Frame::Local(turned))), Some(10.0));
        assert!((DVec3::from(along).length() - 30.0).abs() < 1e-9, "{along:?}");
    }

    #[test]
    fn coordinates_go_to_a_frame_and_back() {
        let part = rotate(&[1.0, 0.0, 0.0, 40.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], Axis::Y, 90.0, Pivot::Origin);
        let local = Frame::Local(part);
        let p = convert_point([10.0, -4.0, 0.0], local, Frame::World).unwrap();
        assert!(near(&p, &[40.0, -4.0, -10.0]), "{p:?}");
        assert!(near(&convert_point(p, Frame::World, local).unwrap(), &[10.0, -4.0, 0.0]));
        assert_eq!(convert_vector([0.0, 1.0, 0.0], Frame::Screen, Frame::World), Some([0.0, -1.0, 0.0]));
        assert_eq!(convert_placement(&part, Frame::World, local), Some(IDENTITY));
        assert_eq!(convert_point(p, Frame::World, Frame::Local([0.0; 12])), None);
    }
}
