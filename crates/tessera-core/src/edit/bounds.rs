//! The room a part takes: its measurements, and its box once placed.

use crate::geometry::PartGeometry;
use crate::math::{apply, Mat};

/// Part-local measurements an editor needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PartInfo {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub studs: Vec<[f32; 3]>,
    /// The way each stud of `studs` points.
    pub stud_axes: Vec<[f32; 3]>,
    pub tubes: Vec<[f32; 3]>,
    /// Columns following the top of a part with hollows or levels (see [`crate::solid`]); empty
    /// when its box says as much.
    pub columns: Vec<([f64; 3], [f64; 3])>,
}

impl PartInfo {
    /// `None` for a part with no geometry at all.
    pub fn from_geometry(g: &PartGeometry) -> Option<PartInfo> {
        let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
        for gr in g.faces.iter().chain(&g.edges) {
            for (i, v) in gr.positions.iter().enumerate() {
                min[i % 3] = min[i % 3].min(*v as f64);
                max[i % 3] = max[i % 3].max(*v as f64);
            }
        }
        (min[0] <= max[0]).then(|| PartInfo { min, max, studs: g.studs.clone(), stud_axes: g.stud_axes.clone(), tubes: g.tubes.clone(), columns: crate::solid::columns(g) })
    }
}

/// Axis-aligned box in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// World Y of the surface another part would rest on (smallest Y of the body: the studs'
    /// base when the part has studs, the box top otherwise).
    pub top: f64,
}

impl Aabb {
    pub fn of(info: &PartInfo, m: &Mat) -> Aabb {
        let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
        for c in 0..8 {
            let p = apply(
                m,
                if c & 1 == 1 { info.max[0] } else { info.min[0] },
                if c & 2 == 2 { info.max[1] } else { info.min[1] },
                if c & 4 == 4 { info.max[2] } else { info.min[2] },
            );
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        let stud_y = info.studs.iter().map(|s| apply(m, s[0] as f64, s[1] as f64, s[2] as f64)[1]).fold(f64::MAX, f64::min);
        let top = if stud_y == f64::MAX { min[1] } else { stud_y };
        Aabb { min, max, top }
    }

    /// The room the part takes, so placed: one box, or its columns when it has some and stands
    /// upright (turned on its side, its hollows are taken as full).
    pub fn solids(info: &PartInfo, m: &Mat) -> Vec<Aabb> {
        let upright = m[5] > 0.999 && m[4].abs() < 0.01 && m[6].abs() < 0.01;
        if info.columns.is_empty() || !upright {
            return vec![Aabb::of(info, m)];
        }
        info.columns
            .iter()
            .map(|&(lo, hi)| {
                let cell = PartInfo { min: lo, max: hi, studs: Vec::new(), stud_axes: Vec::new(), tubes: Vec::new(), columns: Vec::new() };
                Aabb::of(&cell, m)
            })
            .collect()
    }

    /// Do the two bodies occupy a common volume (more than `eps` deep on every axis)?
    ///
    /// The body leaves out the studs: they plug into the tubes of the part above, so a brick on
    /// another one overlaps its studs but not its body. Parts that only touch do not collide.
    pub fn collides(&self, o: &Aabb, eps: f64) -> bool {
        self.overlaps_xz(o, eps) && self.top + eps < o.max[1] && o.top + eps < self.max[1]
    }

    /// The smallest move (world axes) that gets `self` out of `o` with `eps` to spare, `None` when
    /// they do not collide. The body is read as in [`Aabb::collides`]: studs left out.
    pub fn push_out(&self, o: &Aabb, eps: f64) -> Option<[f64; 3]> {
        if !self.collides(o, eps) {
            return None;
        }
        // for each axis, the way out on each side: (distance, signed move)
        let ways = |lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64| {
            let (up, down) = (hi_a - lo_b, hi_b - lo_a);
            if up <= down { (up, -(up + eps)) } else { (down, down + eps) }
        };
        let w = [
            ways(self.min[0], self.max[0], o.min[0], o.max[0]),
            ways(self.top, self.max[1], o.top, o.max[1]),
            ways(self.min[2], self.max[2], o.min[2], o.max[2]),
        ];
        let k = (0..3).min_by(|&i, &j| w[i].0.total_cmp(&w[j].0))?;
        let mut v = [0.0; 3];
        v[k] = w[k].1;
        Some(v)
    }

    /// Do the footprints (XZ) overlap by more than `eps`?
    pub fn overlaps_xz(&self, o: &Aabb, eps: f64) -> bool {
        self.min[0] + eps < o.max[0] && o.min[0] + eps < self.max[0] && self.min[2] + eps < o.max[2] && o.min[2] + eps < self.max[2]
    }
}
