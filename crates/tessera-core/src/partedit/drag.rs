//! What moves when corners are dragged. LDraw has no shared vertices: every line repeats its
//! coordinates, so moving a corner of one line alone tears the surface. Linked (the default), every
//! corner of the part standing where a picked one stands moves with it; alone, only the picked ones.

use super::adjacency::{key, Mesh};
use super::edit::Edit;
use super::{PartDoc, Prim, P3};
use std::collections::{BTreeMap, HashSet};

/// The corners of a line that move, a bit for each (a sub-file moves whole).
pub type Corners = u8;
pub const ALL: Corners = 0b1111;

/// A line taking part in a drag, as it was when the drag began.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub id: u64,
    pub prim: Prim,
    pub corners: Corners,
    /// Picked by the user, not merely following.
    pub picked: bool,
}

/// The lines a drag of `picked` moves, in the order of the file. Linked, the others follow by the
/// corners they share, the control points of conditional lines too; sub-files never follow.
pub fn held(doc: &PartDoc, picked: &[(u64, Corners)], linked: bool) -> Vec<Held> {
    let own: BTreeMap<u64, Corners> = picked.iter().copied().collect();
    let mut places = HashSet::new();
    if linked {
        for (id, mask) in &own {
            let Some(prim) = doc.get(*id).filter(|p| !matches!(p, Prim::Ref { .. })) else { continue };
            for (i, p) in prim.points().into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    places.insert(key(p, Mesh::EPS));
                }
            }
        }
    }
    doc.prims()
        .filter_map(|(id, prim)| {
            let mut corners = own.get(&id).copied().unwrap_or(0);
            let picked = own.contains_key(&id);
            if !places.is_empty() && !matches!(prim, Prim::Ref { .. }) {
                for (i, p) in prim.points().into_iter().enumerate() {
                    if places.contains(&key(p, Mesh::EPS)) {
                        corners |= 1 << i;
                    }
                }
            }
            (corners != 0).then(|| Held { id, prim: prim.clone(), corners, picked })
        })
        .collect()
}

/// `held` with its moving corners sent by `to`, a sub-file by `matrix`.
pub fn moved(held: &Held, to: impl Fn(P3) -> P3, matrix: impl Fn(&crate::math::Mat) -> crate::math::Mat) -> Prim {
    let mut out = held.prim.clone();
    let points: &mut [P3] = match &mut out {
        Prim::Ref { matrix: m, .. } => {
            *m = matrix(m);
            return out;
        }
        Prim::Line { p, .. } => p,
        Prim::Tri { p, .. } => p,
        Prim::Quad { p, .. } => p,
        Prim::Cond { p, .. } => p,
    };
    for (i, q) in points.iter_mut().enumerate() {
        if held.corners & (1 << i) != 0 {
            *q = to(*q);
        }
    }
    out
}

/// The edit that sends every held corner by `to` and every held sub-file by `matrix`.
pub fn edit(held: &[Held], to: impl Fn(P3) -> P3, matrix: impl Fn(&crate::math::Mat) -> crate::math::Mat) -> Edit {
    let mut e = Edit::default();
    for h in held {
        e.set(h.id, moved(h, &to, &matrix));
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two quads side by side, the line between them, a conditional line whose control point is a
    /// corner of the second, and a sub-file at that corner.
    fn doc() -> PartDoc {
        PartDoc::from_text(
            "4 16 0 0 0 10 0 0 10 0 10 0 0 10\n\
             4 16 10 0 0 20 0 0 20 0 10 10 0 10\n\
             2 24 10 0 0 10 0 10\n\
             5 24 0 0 0 0 0 10 10 0 0 -5 0 0\n\
             1 16 10 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n",
        )
    }

    fn summary(h: &[Held]) -> Vec<(u64, Corners, bool)> {
        h.iter().map(|h| (h.id, h.corners, h.picked)).collect()
    }

    #[test]
    fn linked_a_corner_takes_every_line_standing_there() {
        // corner 1 of the first quad, at 10 0 0
        let h = held(&doc(), &[(0, 0b0010)], true);
        // the second quad, the edge and the control point of the conditional line follow
        assert_eq!(summary(&h), vec![(0, 0b0010, true), (1, 0b0001, false), (2, 0b0001, false), (3, 0b0100, false)]);
    }

    #[test]
    fn alone_only_what_is_picked_moves() {
        let h = held(&doc(), &[(0, 0b0010)], false);
        assert_eq!(summary(&h), vec![(0, 0b0010, true)]);
    }

    #[test]
    fn a_side_takes_the_neighbour_and_the_line_between() {
        // side 1 of the first quad: corners 1 and 2
        let h = held(&doc(), &[(0, 0b0110)], true);
        assert_eq!(summary(&h)[1..3], [(1, 0b1001, false), (2, 0b0011, false)]);
    }

    #[test]
    fn the_surface_stays_closed_and_the_sub_file_stays_put() {
        let mut d = doc();
        let e = edit(&held(&d, &[(0, 0b0010)], true), |p| [p[0], p[1] - 4.0, p[2]], |m| *m);
        d.apply(&e);
        assert_eq!(d.get(0).unwrap().points()[1], [10.0, -4.0, 0.0]);
        assert_eq!(d.get(1).unwrap().points()[0], [10.0, -4.0, 0.0]);
        assert_eq!(d.get(2).unwrap().points()[0], [10.0, -4.0, 0.0]);
        assert_eq!(d.get(4).unwrap().points(), doc().get(4).unwrap().points());
    }

    #[test]
    fn a_picked_sub_file_moves_whole_and_pulls_nothing() {
        let h = held(&doc(), &[(4, ALL)], true);
        assert_eq!(summary(&h), vec![(4, ALL, true)]);
    }
}
