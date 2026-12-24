//! Alignment help: where the edges and the middle of a dragged box line up with other boxes, and the
//! moves that align or spread a selection. Pure arithmetic on boxes (LDU, the file's frame), no GPU.

use crate::edit::Aabb;

/// A line the dragged box lines up on: along `axis` (0 = X, 2 = Z) at the coordinate `at`, drawn from
/// `from` to `to` along the other horizontal axis, at height `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub axis: usize,
    pub at: f64,
    pub from: f64,
    pub to: f64,
    pub y: f64,
}

/// The nudge that makes a box line up (`delta`, on X and Z) and the lines it then shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snap {
    pub delta: [f64; 2],
    pub guides: Vec<Guide>,
}

fn marks(lo: f64, hi: f64) -> [f64; 3] {
    [lo, (lo + hi) / 2.0, hi]
}

/// The smallest nudge, within `tolerance`, that puts an edge or the middle of `mine` on one of `others`.
/// Then every line the box ends up on is reported (ties included, so a corner shows both its lines).
pub fn snap_guides(mine: &Aabb, others: &[Aabb], tolerance: f64) -> Snap {
    let mut out = Snap::default();
    for (k, axis) in [0usize, 2].into_iter().enumerate() {
        let mut best: Option<f64> = None;
        for o in others {
            for a in marks(mine.min[axis], mine.max[axis]) {
                for b in marks(o.min[axis], o.max[axis]) {
                    let d = b - a;
                    if d.abs() <= tolerance && best.is_none_or(|x| d.abs() < x.abs()) {
                        best = Some(d);
                    }
                }
            }
        }
        let Some(d) = best else { continue };
        out.delta[k] = d;
        let other_axis = 2 - axis;
        for o in others {
            for a in marks(mine.min[axis] + d, mine.max[axis] + d) {
                for b in marks(o.min[axis], o.max[axis]) {
                    if (a - b).abs() < 1e-6 {
                        let (lo, hi) = (mine.min[other_axis].min(o.min[other_axis]), mine.max[other_axis].max(o.max[other_axis]));
                        let g = Guide { axis, at: b, from: lo, to: hi, y: mine.max[1] };
                        if !out.guides.iter().any(|x| x.axis == axis && (x.at - g.at).abs() < 1e-6 && (x.from - g.from).abs() < 1e-6 && (x.to - g.to).abs() < 1e-6) {
                            out.guides.push(g);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Which side of the selection's box the parts line up on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Min,
    Middle,
    Max,
}

/// The move (along `axis`) of each box so that all line up on the `to` side of their common box.
pub fn align(boxes: &[Aabb], axis: usize, to: Align) -> Vec<f64> {
    if boxes.is_empty() {
        return vec![];
    }
    let lo = boxes.iter().map(|b| b.min[axis]).fold(f64::INFINITY, f64::min);
    let hi = boxes.iter().map(|b| b.max[axis]).fold(f64::NEG_INFINITY, f64::max);
    boxes.iter().map(|b| match to {
        Align::Min => lo - b.min[axis],
        Align::Max => hi - b.max[axis],
        Align::Middle => (lo + hi) / 2.0 - (b.min[axis] + b.max[axis]) / 2.0,
    }).collect()
}

/// The move (along `axis`) of each box so that the gaps between neighbours are equal, the two
/// outermost staying put. Needs three boxes or more; otherwise nothing moves.
pub fn distribute(boxes: &[Aabb], axis: usize) -> Vec<f64> {
    let mut moves = vec![0.0; boxes.len()];
    if boxes.len() < 3 {
        return moves;
    }
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| (boxes[a].min[axis] + boxes[a].max[axis]).total_cmp(&(boxes[b].min[axis] + boxes[b].max[axis])));
    let (first, last) = (boxes[order[0]], boxes[*order.last().unwrap()]);
    let inner: f64 = order[1..order.len() - 1].iter().map(|&i| boxes[i].max[axis] - boxes[i].min[axis]).sum();
    let gap = ((last.min[axis] - first.max[axis]) - inner) / (order.len() - 1) as f64;
    let mut at = first.max[axis] + gap;
    for &i in &order[1..order.len() - 1] {
        moves[i] = at - boxes[i].min[axis];
        at += boxes[i].max[axis] - boxes[i].min[axis] + gap;
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: f64, z: f64, w: f64, d: f64) -> Aabb {
        Aabb { min: [x, 0.0, z], max: [x + w, 8.0, z + d], top: 0.0 }
    }

    #[test]
    fn a_box_near_an_edge_is_caught_by_it() {
        let others = [b(0.0, 0.0, 40.0, 20.0)];
        let s = snap_guides(&b(43.0, 100.0, 20.0, 20.0), &others, 6.0);
        assert_eq!(s.delta[0], -3.0, "its left edge goes to the other's right edge");
        assert!(s.guides.iter().any(|g| g.axis == 0 && g.at == 40.0));
    }

    #[test]
    fn nothing_is_caught_beyond_the_tolerance() {
        let s = snap_guides(&b(52.0, 100.0, 20.0, 20.0), &[b(0.0, 0.0, 40.0, 20.0)], 6.0);
        assert_eq!(s, Snap::default());
    }

    #[test]
    fn the_middle_lines_up_too_and_a_corner_shows_both_lines() {
        let others = [b(0.0, 0.0, 40.0, 40.0)];
        // middle in X (20) and top edge in Z both within reach
        let s = snap_guides(&b(12.0, 41.0, 16.0, 20.0), &others, 6.0);
        assert_eq!(s.delta, [0.0, -1.0]);
        assert_eq!(s.guides.iter().filter(|g| g.axis == 0).count(), 1);
        assert_eq!(s.guides.iter().filter(|g| g.axis == 2).count(), 1);
    }

    #[test]
    fn align_puts_every_box_on_the_same_side() {
        let boxes = [b(0.0, 0.0, 20.0, 20.0), b(30.0, 0.0, 40.0, 20.0)];
        assert_eq!(align(&boxes, 0, Align::Min), vec![0.0, -30.0]);
        assert_eq!(align(&boxes, 0, Align::Max), vec![50.0, 0.0]);
        assert_eq!(align(&boxes, 0, Align::Middle), vec![25.0, -15.0]);
    }

    #[test]
    fn distribute_makes_the_gaps_equal_and_keeps_the_ends() {
        let boxes = [b(0.0, 0.0, 20.0, 20.0), b(30.0, 0.0, 20.0, 20.0), b(100.0, 0.0, 20.0, 20.0)];
        let m = distribute(&boxes, 0);
        assert_eq!(m, vec![0.0, 20.0, 0.0], "gaps of 30 on both sides");
        assert_eq!(distribute(&boxes[..2], 0), vec![0.0, 0.0]);
    }
}
