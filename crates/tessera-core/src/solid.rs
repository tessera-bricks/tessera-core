//! The room a part takes, finer than its box: for a part with hollows or several levels (a cockpit,
//! a slope, a wedge), columns that follow its top, so that other parts can go into them.

use crate::geometry::PartGeometry;
use std::collections::HashMap;

/// The side of a column, in LDU: half a stud, which the faces of LDraw parts fall on.
const CELL: f64 = 10.0;
/// Above this many columns a part keeps its box (a very large baseplate).
const MAX_COLUMNS: usize = 6000;
/// A stud is 4 LDU high and 6 in radius: what rises of it is not part of the body.
const STUD_HEIGHT: f64 = 4.5;
const STUD_RADIUS: f64 = 6.5;

/// Boxes (min, max) in the part's own space (Y down) filling it from its top surface to its bottom.
/// Empty when one box says as much: a part flat on top and filling its footprint.
pub fn columns(g: &PartGeometry) -> Vec<([f64; 3], [f64; 3])> {
    let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
    for group in g.faces.iter().chain(&g.edges) {
        for (i, v) in group.positions.iter().enumerate() {
            min[i % 3] = min[i % 3].min(*v as f64);
            max[i % 3] = max[i % 3].max(*v as f64);
        }
    }
    if min[0] > max[0] {
        return Vec::new();
    }
    // a hair over a face is not one more column
    let first = [(min[0] + 0.5) / CELL, (min[2] + 0.5) / CELL].map(|v| v.floor() as i64);
    let last = [(max[0] - 0.5) / CELL, (max[2] - 0.5) / CELL].map(|v| v.floor() as i64);
    let (nx, nz) = ((last[0] - first[0] + 1).max(1) as usize, (last[1] - first[1] + 1).max(1) as usize);
    if nx.saturating_mul(nz) > MAX_COLUMNS {
        return Vec::new();
    }

    let mut studs: HashMap<(i64, i64), Vec<[f64; 3]>> = HashMap::new();
    let bucket = |x: f64, z: f64| ((x / 20.0).floor() as i64, (z / 20.0).floor() as i64);
    for s in &g.studs {
        let s = s.map(f64::from);
        studs.entry(bucket(s[0], s[2])).or_default().push(s);
    }
    // the top of the body under a point of the surface: a stud's own top is its base
    let body = |x: f64, y: f64, z: f64| {
        let (bx, bz) = bucket(x, z);
        for i in -1..=1 {
            for k in -1..=1 {
                for s in studs.get(&(bx + i, bz + k)).into_iter().flatten() {
                    if (s[0] - x).hypot(s[2] - z) < STUD_RADIUS && y < s[1] && y > s[1] - STUD_HEIGHT {
                        return s[1];
                    }
                }
            }
        }
        y
    };

    // each column is looked at in three places each way, so that a thin wall is seen
    const AT: [f64; 3] = [1.7, 5.1, 8.3];
    let mut top = vec![f64::MAX; nx * nz];
    let mut bottom = vec![f64::MIN; nx * nz];
    for group in &g.faces {
        for t in group.positions.as_chunks::<9>().0 {
            let p: [[f64; 3]; 3] = [0, 1, 2].map(|i| [t[3 * i], t[3 * i + 1], t[3 * i + 2]].map(f64::from));
            let area = (p[1][0] - p[0][0]) * (p[2][2] - p[0][2]) - (p[2][0] - p[0][0]) * (p[1][2] - p[0][2]);
            if area.abs() < 1e-6 {
                continue; // upright: seen from above it is a line
            }
            let range = |axis: usize, first: i64, n: usize| {
                let lo = p.iter().map(|v| v[axis]).fold(f64::MAX, f64::min);
                let hi = p.iter().map(|v| v[axis]).fold(f64::MIN, f64::max);
                let a = ((lo / CELL).floor() as i64 - first).max(0) as usize;
                let b = ((hi / CELL).floor() as i64 - first).clamp(-1, n as i64 - 1);
                a..(b + 1).max(0) as usize
            };
            for i in range(0, first[0], nx) {
                for k in range(2, first[1], nz) {
                    for ax in AT {
                        for az in AT {
                            let x = (first[0] + i as i64) as f64 * CELL + ax;
                            let z = (first[1] + k as i64) as f64 * CELL + az;
                            let u = ((x - p[0][0]) * (p[2][2] - p[0][2]) - (p[2][0] - p[0][0]) * (z - p[0][2])) / area;
                            let v = ((p[1][0] - p[0][0]) * (z - p[0][2]) - (x - p[0][0]) * (p[1][2] - p[0][2])) / area;
                            if u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 {
                                let surface = p[0][1] + u * (p[1][1] - p[0][1]) + v * (p[2][1] - p[0][1]);
                                bottom[i * nz + k] = bottom[i * nz + k].max(surface);
                                let y = body(x, surface, z);
                                let t = &mut top[i * nz + k];
                                *t = t.min(y);
                            }
                        }
                    }
                }
            }
        }
    }

    close_hollows(&mut bottom, nx, nz);
    let full = top.iter().all(|&t| t < f64::MAX);
    let highest = top.iter().copied().fold(f64::MAX, f64::min);
    let lowest = top.iter().copied().filter(|&t| t < f64::MAX).fold(f64::MIN, f64::max);
    let flat_under = bottom.iter().all(|&b| b == f64::MIN || max[1] - b <= STUD_HEIGHT);
    if highest == f64::MAX || (full && flat_under && lowest - highest <= STUD_HEIGHT) {
        return Vec::new();
    }

    // neighbours of one height make one box: runs along Z, then the same run on the next X
    let mut out: Vec<([f64; 3], [f64; 3])> = Vec::new();
    let mut open: HashMap<(usize, usize, i64, i64), usize> = HashMap::new();
    for i in 0..nx {
        let mut next = HashMap::new();
        let mut k = 0;
        while k < nz {
            let (t, b) = (top[i * nz + k], bottom[i * nz + k]);
            let mut end = k + 1;
            while end < nz && (top[i * nz + end] - t).abs() < 0.5 && (bottom[i * nz + end] - b).abs() < 0.5 {
                end += 1;
            }
            if t < f64::MAX && t < b - 0.5 {
                let key = (k, end, (t * 2.0).round() as i64, (b * 2.0).round() as i64);
                let x1 = ((first[0] + i as i64 + 1) as f64 * CELL).min(max[0]);
                let at = *open.get(&key).unwrap_or(&out.len());
                if at == out.len() {
                    let x0 = ((first[0] + i as i64) as f64 * CELL).max(min[0]);
                    let (z0, z1) = (((first[1] + k as i64) as f64 * CELL).max(min[2]), ((first[1] + end as i64) as f64 * CELL).min(max[2]));
                    out.push(([x0, t, z0], [x1, b, z1]));
                } else {
                    out[at].1[0] = x1;
                }
                next.insert(key, at);
            }
            k = end;
        }
        open = next;
    }
    out
}

/// A hollow (the underside of a brick) is closed down to the rim around it, so that nothing small
/// slips inside; what is open to the side (under an arch, over the edge of a plate) stays free.
/// `bottom` holds the lowest surface of each column, `f64::MIN` for an empty one.
fn close_hollows(bottom: &mut [f64], nx: usize, nz: usize) {
    // like water under the part: each column goes as deep as the shallowest way out allows
    let own = bottom.to_vec();
    for (b, &o) in bottom.iter_mut().zip(&own) {
        if o > f64::MIN {
            *b = f64::MAX;
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for i in 0..nx {
            for k in 0..nz {
                let at = i * nz + k;
                if own[at] == f64::MIN {
                    continue;
                }
                let around = [
                    (i > 0).then(|| bottom[at - nz]),
                    (i + 1 < nx).then(|| bottom[at + nz]),
                    (k > 0).then(|| bottom[at - 1]),
                    (k + 1 < nz).then(|| bottom[at + 1]),
                ];
                let out = around.into_iter().map(|n| n.unwrap_or(f64::MIN)).fold(f64::MAX, f64::min);
                let level = own[at].max(out);
                if level < bottom[at] {
                    bottom[at] = level;
                    changed = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::close_hollows;

    #[test]
    fn a_hollow_is_closed_and_an_overhang_is_not() {
        // 4 x 3 columns: a rim at 8 around a ceiling at 4, then a tongue reaching 24
        #[rustfmt::skip]
        let mut b = vec![
            8.0, 8.0, 8.0,
            8.0, 4.0, 8.0,
            8.0, 8.0, 8.0,
            24.0, 24.0, 24.0,
        ];
        close_hollows(&mut b, 4, 3);
        assert_eq!(b, vec![8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 24.0, 24.0, 24.0]);
    }
}
