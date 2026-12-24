//! Picking: which part of a model is under a ray, and which sub-model that makes the click mean.
//!
//! The ray is in the model's LDraw space (Y down), as origin and direction. A part is hit when the
//! ray crosses one of its triangles: the part's box (cheap) only orders and discards candidates, so
//! a click beside a part, inside its box, does not take it.

use crate::edit::{Aabb, PartInfo};
use crate::geometry::{GeometryBuilder, PartGeometry};
use crate::math::{apply, apply_dir, cross, dot, inverse, sub, Mat};
use crate::model::ModelData;
use crate::resolver::Source;
use std::collections::HashMap;
use std::sync::Arc;

struct Item {
    id: u32,
    step: u32,
    part: String,
    bounds: Aabb,
    /// Inverse of the placement: takes a ray into the part's own space.
    inverse: Mat,
}

/// The boxes of every part of a model, made once (needs each part's geometry) and reused for every
/// click.
pub struct PickIndex {
    items: Vec<Item>,
}

/// Distance along the ray at which it enters the box, if it does (slab method).
pub fn ray_aabb(origin: [f64; 3], dir: [f64; 3], min: [f64; 3], max: [f64; 3]) -> Option<f64> {
    let (mut t0, mut t1) = (0.0_f64, f64::INFINITY);
    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if origin[i] < min[i] || origin[i] > max[i] {
                return None;
            }
        } else {
            let (a, b) = ((min[i] - origin[i]) / dir[i], (max[i] - origin[i]) / dir[i]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
            if t0 > t1 {
                return None;
            }
        }
    }
    Some(t0)
}

/// Where a ray crosses the horizontal plane `y = height`, if it does in front of the origin.
pub fn ray_plane_y(origin: [f64; 3], dir: [f64; 3], height: f64) -> Option<[f64; 3]> {
    if dir[1].abs() < 1e-12 {
        return None;
    }
    let t = (height - origin[1]) / dir[1];
    (t > 0.0).then(|| [origin[0] + dir[0] * t, height, origin[2] + dir[2] * t])
}

/// Möller-Trumbore, both sides. Returns the ray parameter of the hit.
fn ray_triangle(o: [f64; 3], d: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<f64> {
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, a);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(e2, q) * inv;
    (t > 1e-9).then_some(t)
}

/// Nearest crossing of the ray (already in the part's space) with the part's triangles.
fn hit_triangles(g: &PartGeometry, o: [f64; 3], d: [f64; 3]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for group in &g.faces {
        for tri in group.positions.as_chunks::<9>().0 {
            let v = |i: usize| [tri[i] as f64, tri[i + 1] as f64, tri[i + 2] as f64];
            if let Some(t) = ray_triangle(o, d, v(0), v(3), v(6)) {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        }
    }
    best
}

impl PickIndex {
    /// Boxes of every part of `model`. A part with no geometry cannot be picked.
    pub fn build<S: Source>(builder: &mut GeometryBuilder<S>, model: &ModelData) -> PickIndex {
        let mut infos: HashMap<&str, Option<PartInfo>> = HashMap::new();
        let mut items = Vec::with_capacity(model.instances.len());
        for inst in &model.instances {
            let info = infos.entry(inst.part.as_str()).or_insert_with(|| builder.build(&inst.part).ok().and_then(|g| PartInfo::from_geometry(&g)));
            let (Some(info), Some(inverse)) = (info.as_ref(), inverse(&inst.matrix)) else { continue };
            items.push(Item { id: inst.id, step: inst.step, part: inst.part.clone(), bounds: Aabb::of(info, &inst.matrix), inverse });
        }
        PickIndex { items }
    }

    /// The nearest part the ray crosses, as (instance id, distance along the ray). `max_step`: only
    /// parts built by that step count (what the viewer shows).
    pub fn pick<S: Source>(&self, builder: &mut GeometryBuilder<S>, origin: [f64; 3], dir: [f64; 3], max_step: Option<u32>) -> Option<(u32, f64)> {
        let mut candidates: Vec<(f64, &Item)> = self
            .items
            .iter()
            .filter(|i| max_step.is_none_or(|s| i.step <= s))
            .filter_map(|i| ray_aabb(origin, dir, i.bounds.min, i.bounds.max).map(|t| (t, i)))
            .collect();
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut geometry: HashMap<&str, Option<Arc<PartGeometry>>> = HashMap::new();
        let mut best: Option<(u32, f64)> = None;
        for (t_box, item) in candidates {
            // Boxes are in order: once one starts beyond a real hit, nothing later can be nearer.
            if best.is_some_and(|(_, t)| t_box > t) {
                break;
            }
            let g = geometry.entry(item.part.as_str()).or_insert_with(|| builder.build(&item.part).ok());
            let Some(g) = g else { continue };
            // The same parameter t, measured in the part's space (the matrix is affine).
            let (o, d) = (apply(&item.inverse, origin[0], origin[1], origin[2]), apply_dir(&item.inverse, dir));
            if let Some(t) = hit_triangles(g, o, d) {
                if best.is_none_or(|(_, b)| t < b) {
                    best = Some((item.id, t));
                }
            }
        }
        best
    }
}

/// What is selected in a model: one part, or a sub-model with everything inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    /// A part, by instance id.
    Part(u32),
    /// A sub-model placement (a node of the model tree, never the model itself).
    Node(usize),
}

impl ModelData {
    /// The ids of the parts a selection covers.
    pub fn selection_instances(&self, s: Selection) -> Vec<u32> {
        match s {
            Selection::Part(id) => self.instances.iter().filter(|i| i.id == id).map(|i| i.id).collect(),
            Selection::Node(n) => self.subtree_instances(n),
        }
    }

    /// A node that means "the whole model": the model itself, or a sub-model holding every part
    /// (a model whose main file only places one assembly). Selecting it would light everything.
    fn is_whole(&self, node: usize) -> bool {
        node == 0 || self.nodes.get(node).is_none_or(|n| n.parts >= self.instances.len())
    }

    /// What a click selects. `hit` is the part under the cursor (`None`: the click missed
    /// everything) and `current` the selection so far.
    ///
    /// A click takes the sub-model the part sits in directly. Clicking again inside it goes one level
    /// up (the assembly it belongs to), until nothing is left, which clears the selection. Sub-models
    /// that hold the whole model are skipped; a part that has none around it is selected itself, and
    /// clicking it again goes to the sub-model that holds it, if any, else clears. A click on nothing
    /// clears.
    pub fn select_for_click(&self, hit: Option<u32>, current: Option<Selection>) -> Option<Selection> {
        let hit = hit?;
        let node = self.instances.iter().find(|i| i.id == hit)?.node;
        let mut chain = Vec::new();
        let mut cur = Some(node);
        while let Some(n) = cur {
            if !self.is_whole(n) {
                chain.push(n);
            }
            cur = self.nodes.get(n).and_then(|x| x.parent);
        }
        match current {
            // Inside the selected sub-model: one level up (or clear at the top).
            Some(Selection::Node(s)) if chain.contains(&s) => {
                let i = chain.iter().position(|n| *n == s)?;
                chain.get(i + 1).map(|n| Selection::Node(*n))
            }
            // The selected part again: the sub-model around it, if there is one.
            Some(Selection::Part(p)) if p == hit => chain.first().map(|n| Selection::Node(*n)),
            _ => chain.first().map(|n| Selection::Node(*n)).or(Some(Selection::Part(hit))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_undoes_a_placement() {
        let m: Mat = [0.0, -1.0, 0.0, 5.0, 1.0, 0.0, 0.0, -3.0, 0.0, 0.0, 2.0, 7.0];
        let inv = inverse(&m).unwrap();
        let p = [4.0, 5.0, 6.0];
        let q = apply(&m, p[0], p[1], p[2]);
        let back = apply(&inv, q[0], q[1], q[2]);
        for i in 0..3 {
            assert!((back[i] - p[i]).abs() < 1e-9, "{back:?}");
        }
        assert!(inverse(&[0.0; 12]).is_none());
    }

    #[test]
    fn a_ray_crosses_a_triangle_on_both_sides_and_misses_outside() {
        let (a, b, c) = ([0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [0.0, 0.0, 20.0]);
        assert_eq!(ray_triangle([5.0, -10.0, 5.0], [0.0, 1.0, 0.0], a, b, c), Some(10.0));
        assert_eq!(ray_triangle([5.0, 10.0, 5.0], [0.0, -1.0, 0.0], a, b, c), Some(10.0));
        assert_eq!(ray_triangle([15.0, -10.0, 15.0], [0.0, 1.0, 0.0], a, b, c), None, "inside the box, outside the triangle");
        assert_eq!(ray_triangle([5.0, -10.0, 5.0], [0.0, -1.0, 0.0], a, b, c), None, "pointing away");
    }
}
