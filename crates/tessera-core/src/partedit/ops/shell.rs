//! A second skin at a given distance from faces: the inside of a hollow part drawn from its
//! outside, or the outside from the inside. Each corner goes where the planes of the faces that
//! meet there, moved by the thickness, cross; a side left open stays in its plane. Sub-files and
//! lines are not moved.

use super::{OpError, OpResult, Report, Scope};
use crate::partedit::adjacency::{key, Mesh};
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellParams {
    /// Distance between the two skins, in LDU.
    pub thickness: f64,
    /// The new skin goes inside, else outside.
    pub inward: bool,
    pub scope: Scope,
    /// Faces joining the two skins along the open sides.
    pub close_rim: bool,
    /// The inner skin, new or old, is turned to face the hollow.
    pub flip_inner: bool,
}

impl Default for ShellParams {
    fn default() -> Self {
        ShellParams { thickness: 4.0, inward: true, scope: Scope::File, close_rim: true, flip_inner: true }
    }
}

fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Twice the area of the polygon, along its normal (Newell).
fn area_vector(p: &[P3]) -> P3 {
    (0..p.len()).fold([0.0; 3], |sum, i| {
        let c = cross(p[i], p[(i + 1) % p.len()]);
        std::array::from_fn(|k| sum[k] + c[k])
    })
}

fn centre(p: &[P3]) -> P3 {
    std::array::from_fn(|k| p.iter().map(|q| q[k]).sum::<f64>() / p.len() as f64)
}

/// The move that takes a corner `by` along each of these unit normals: the shortest one that does,
/// or the closest to doing it.
fn solve(normals: &[P3], by: f64) -> P3 {
    // least squares with a trace of damping, which also picks the shortest move
    let mut m = [[0.0; 4]; 3];
    for n in normals {
        for r in 0..3 {
            for c in 0..3 {
                m[r][c] += n[r] * n[c];
            }
            m[r][3] += n[r] * by;
        }
    }
    for (r, row) in m.iter_mut().enumerate() {
        row[r] += 1e-9;
    }
    for col in 0..3 {
        let pivot = (col..3).max_by(|a, b| m[*a][col].abs().total_cmp(&m[*b][col].abs())).unwrap_or(col);
        m.swap(col, pivot);
        for row in 0..3 {
            if row != col {
                let f = m[row][col] / m[col][col];
                for k in col..4 {
                    m[row][k] -= f * m[col][k];
                }
            }
        }
    }
    std::array::from_fn(|k| m[k][3] / m[k][k])
}

struct Face {
    id: u64,
    prim: Prim,
    points: Vec<P3>,
    /// The corners are read the other way round to face the same way as its neighbours, outwards.
    turned: bool,
}

/// Makes neighbouring faces face the same way, then each connected surface face outwards: away
/// from its own middle. A flat surface keeps the side its first face shows.
fn orient(faces: &mut [Face]) {
    let ends = |f: &Face, i: usize| (key(f.points[i], Mesh::EPS), key(f.points[(i + 1) % f.points.len()], Mesh::EPS));
    let mut sides: HashMap<_, Vec<(usize, bool)>> = HashMap::new();
    for (n, f) in faces.iter().enumerate() {
        for i in 0..f.points.len() {
            let (a, b) = ends(f, i);
            let forward = a <= b;
            sides.entry(if forward { (a, b) } else { (b, a) }).or_default().push((n, forward));
        }
    }
    let mut seen = vec![false; faces.len()];
    for start in 0..faces.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut group = vec![start];
        let mut next = 0;
        while next < group.len() {
            let n = group[next];
            next += 1;
            for i in 0..faces[n].points.len() {
                let (a, b) = ends(&faces[n], i);
                let forward = a <= b;
                let shared = &sides[&if forward { (a, b) } else { (b, a) }];
                for &(other, theirs) in shared {
                    if !seen[other] {
                        seen[other] = true;
                        // two faces that agree run along their shared side in opposite directions
                        faces[other].turned = faces[n].turned ^ (theirs == forward);
                        group.push(other);
                    }
                }
            }
        }
        let corners: Vec<P3> = group.iter().flat_map(|n| faces[*n].points.clone()).collect();
        let middle = centre(&corners);
        let outward: f64 = group
            .iter()
            .map(|n| {
                let f = &faces[*n];
                let v = dot(area_vector(&f.points), sub(centre(&f.points), middle));
                if f.turned { -v } else { v }
            })
            .sum();
        if outward < -1e-6 {
            group.iter().for_each(|n| faces[*n].turned = !faces[*n].turned);
        }
    }
}

fn with_points(prim: &Prim, points: &[P3], reversed: bool) -> Prim {
    let mut out = prim.clone();
    let order: Vec<usize> = if reversed { std::iter::once(0).chain((1..points.len()).rev()).collect() } else { (0..points.len()).collect() };
    out.points_mut().into_iter().zip(order).for_each(|(q, i)| *q = points[i]);
    out
}

pub fn shell(doc: &PartDoc, sel: &Selection, p: &ShellParams) -> Result<OpResult, OpError> {
    if !(p.thickness > 0.0 && p.thickness.is_finite()) {
        return Err(OpError::BadParam("thickness"));
    }
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let chosen = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, Mesh::EPS));
    let mut faces: Vec<Face> = doc
        .prims()
        .filter(|(id, prim)| matches!(prim, Prim::Tri { .. } | Prim::Quad { .. }) && chosen.as_ref().is_none_or(|c| c.contains(id)))
        .map(|(id, prim)| Face { id, prim: prim.clone(), points: prim.points(), turned: false })
        .filter(|f| dot(area_vector(&f.points), area_vector(&f.points)) > 1e-12)
        .collect();
    orient(&mut faces);
    let normals: Vec<P3> = faces
        .iter()
        .map(|f| {
            let a = area_vector(&f.points);
            let l = dot(a, a).sqrt() * if f.turned { -1.0 } else { 1.0 };
            a.map(|v| v / l)
        })
        .collect();
    let mut at: HashMap<_, Vec<P3>> = HashMap::new();
    for (f, n) in faces.iter().zip(&normals) {
        for q in &f.points {
            let list = at.entry(key(*q, Mesh::EPS)).or_default();
            if list.iter().all(|m| dot(*m, *n) < 0.9999) {
                list.push(*n);
            }
        }
    }
    let by = if p.inward { -p.thickness } else { p.thickness };
    let shifts: HashMap<_, P3> = at.iter().map(|(k, list)| (k.clone(), solve(list, by))).collect();
    let moved = |q: P3| -> P3 {
        let d = shifts[&key(q, Mesh::EPS)];
        std::array::from_fn(|k| ((q[k] + d[k]) * 1e4).round() / 1e4 + 0.0)
    };

    let mut edit = Edit::default();
    let mut rim = Vec::new();
    // how many chosen faces use each side
    let mut used: HashMap<_, usize> = HashMap::new();
    let side_key = |a: P3, b: P3| {
        let (a, b) = (key(a, Mesh::EPS), key(b, Mesh::EPS));
        if a <= b { (a, b) } else { (b, a) }
    };
    for f in &faces {
        for i in 0..f.points.len() {
            *used.entry(side_key(f.points[i], f.points[(i + 1) % f.points.len()])).or_default() += 1;
        }
    }
    for (f, n) in faces.iter().zip(&normals) {
        let new: Vec<P3> = f.points.iter().map(|q| moved(*q)).collect();
        let count = new.len();
        // too thick: a side shrinks to nothing or comes out the other way
        if (0..count).any(|i| dot(sub(new[(i + 1) % count], new[i]), sub(f.points[(i + 1) % count], f.points[i])) <= 1e-9) {
            return Err(OpError::BadParam("thickness"));
        }
        // the new skin faces the hollow when it is the inner one, else out, like the faces it copies
        let reversed = if p.inward { f.turned ^ p.flip_inner } else { f.turned };
        edit.add(with_points(&f.prim, &new, reversed));
        // made thicker, the old faces are the inner skin
        if !p.inward && p.flip_inner && !f.turned {
            edit.replace(f.id, vec![with_points(&f.prim, &f.points, true)]);
        }
        for i in 0..count {
            let j = (i + 1) % count;
            let (a, b) = (f.points[i], f.points[j]);
            if !p.close_rim || used[&side_key(a, b)] != 1 {
                continue;
            }
            let mut quad = [a, b, new[j], new[i]];
            // the rim looks out of the opening: away from the face it borders
            let away = sub(centre(&[a, b]), centre(&f.points));
            let along = sub(b, a);
            let mut out = cross(along, *n);
            if dot(out, away) < 0.0 {
                out = out.map(|v| -v);
            }
            if dot(area_vector(&quad), out) < 0.0 {
                quad.swap(1, 3);
            }
            let color = match f.prim {
                Prim::Tri { color, .. } | Prim::Quad { color, .. } => color,
                _ => 16,
            };
            rim.push(Prim::Quad { color, p: quad });
        }
    }
    let counts = vec![faces.len(), rim.len()];
    for q in rim {
        edit.add(q);
    }
    Ok(OpResult { edit, report: Report { key: "op.shell.done", counts } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::partedit::History;

    /// A 2 x 4 brick's outside, open below, its faces wound any way.
    fn outside() -> PartDoc {
        PartDoc::from_text(
            "4 16 -40 0 -20 40 0 -20 40 0 20 -40 0 20\n\
             4 16 -40 0 -20 40 0 -20 40 24 -20 -40 24 -20\n\
             4 16 -40 24 20 40 24 20 40 0 20 -40 0 20\n\
             4 16 -40 0 -20 -40 0 20 -40 24 20 -40 24 -20\n\
             4 16 40 0 20 40 0 -20 40 24 -20 40 24 20\n",
        )
    }

    fn corners(p: &Prim) -> Vec<String> {
        let mut c: Vec<String> = p.points().iter().map(|q| format!("{} {} {}", q[0], q[1], q[2])).collect();
        c.sort();
        c
    }

    #[test]
    fn the_inside_of_a_brick_comes_from_its_outside() {
        let mut h = History::new(outside());
        let r = shell(&h.doc, &Selection::default(), &ShellParams::default()).unwrap();
        assert_eq!(r.report.counts, [5, 4]);
        h.edit(|d| d.apply(&r.edit));
        let all: Vec<Prim> = h.doc.prims().map(|(_, p)| p.clone()).collect();
        assert_eq!(all.len(), 14);
        let has = |text: &str| {
            let want = corners(&PartDoc::from_text(text).prims().next().unwrap().1.clone());
            all.iter().any(|p| corners(p) == want)
        };
        // the ceiling, a wall down to the open side, a piece of the rim
        assert!(has("4 16 -36 4 -16 36 4 -16 36 4 16 -36 4 16"));
        assert!(has("4 16 -36 4 -16 36 4 -16 36 24 -16 -36 24 -16"));
        assert!(has("4 16 -40 24 -20 40 24 -20 36 24 -16 -36 24 -16"));
        // the inner faces look into the hollow, the rim looks down
        let middle = [0.0, 14.0, 0.0];
        for p in &all[5..10] {
            let q = p.points();
            assert!(dot(area_vector(&q), sub(middle, centre(&q))) > 0.0, "{p:?}");
        }
        for p in &all[10..] {
            assert!(area_vector(&p.points())[1] > 0.0, "{p:?}");
        }
    }

    #[test]
    fn too_thick_is_refused_and_one_face_goes_behind_itself() {
        let thick = ShellParams { thickness: 25.0, ..Default::default() };
        assert_eq!(shell(&outside(), &Selection::default(), &thick), Err(OpError::BadParam("thickness")));
        let one = PartDoc::from_text("4 16 0 0 0 10 0 0 10 0 10 0 0 10\n");
        let r = shell(&one, &Selection::default(), &ShellParams { close_rim: false, ..Default::default() }).unwrap();
        assert_eq!(r.report.counts, [1, 0]);
    }
}
