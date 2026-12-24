//! The conditional lines of the three kinds of torus (inside, outside, tube), transcribed from
//! LDPE's `addCondlinesForTorus*` (see `primgen.rs`). The index arithmetic is LDPE's, kept as is:
//! the points are the corners of the quads in the order they were generated, four per quad.
#![allow(unused_assignments, unused_mut, unused_variables, non_snake_case)]

use super::dec;

type Pts = [[f64; 3]];

fn cond(out: &mut String, p: [[f64; 3]; 4]) {
    let q: Vec<String> = p.iter().map(|v| format!("{} {} {}", dec(v[0]), dec(v[1]), dec(v[2]))).collect();
    *out += &format!("5 24 {}\n", q.join(" "));
}

pub(super) fn inside(points: &Pts, num: isize, num5: isize, num8: isize, closed: bool) -> String {
    let at = |i: isize, c: usize| points[i as usize][c];
    let mut out = String::new();
    let (mut p1x, mut p1y, mut p1z, mut p2x, mut p2y, mut p2z, mut p3x, mut p3y, mut p3z, mut p4x, mut p4y, mut p4z) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
        let mut pointIndex: isize = 0;
        for num2 in 0..=num8 {
            p1x = at(pointIndex + 2, 0);
            p1y = at(pointIndex + 2, 1);
            p1z = at(pointIndex + 2, 2);
            p2x = at(pointIndex + 3, 0);
            p2y = at(pointIndex + 3, 1);
            p2z = at(pointIndex + 3, 2);
            p3x = at(pointIndex + 2, 0);
            p3y = at(pointIndex + 1, 1);
            p3z = at(pointIndex + 2, 2);
            p4x = at(pointIndex + 6, 0);
            p4y = at(pointIndex + 6, 1);
            p4z = at(pointIndex + 6, 2);
            pointIndex += 4;
            cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
            let mut num9: isize = num - 1;
            let mut num3: isize = num5;
            while num3 <= num9 {
                if num3 != num9 {
                    p1x = at(pointIndex + 2, 0);
                    p1y = at(pointIndex + 2, 1);
                    p1z = at(pointIndex + 2, 2);
                    p2x = at(pointIndex + 3, 0);
                    p2y = at(pointIndex + 3, 1);
                    p2z = at(pointIndex + 3, 2);
                    p3x = at(pointIndex + 1, 0);
                    p3y = at(pointIndex + 1, 1);
                    p3z = at(pointIndex + 1, 2);
                    p4x = at(pointIndex + 6, 0);
                    p4y = at(pointIndex + 6, 1);
                    p4z = at(pointIndex + 6, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == 0 && !closed {
                    p1x = at(pointIndex, 0);
                    p1y = at(pointIndex, 1);
                    p1z = at(pointIndex, 2);
                    p2x = at(pointIndex + 3, 0);
                    p2y = at(pointIndex + 3, 1);
                    p2z = at(pointIndex + 3, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = -at(pointIndex + 1, 2);
                    p4x = at(pointIndex + 1, 0);
                    p4y = at(pointIndex + 1, 1);
                    p4z = at(pointIndex + 1, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 < num8 {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    p4x = at(pointIndex + (num9 - num5 + 2) * 4 + 2, 0);
                    p4y = at(pointIndex + (num9 - num5 + 2) * 4 + 2, 1);
                    p4z = at(pointIndex + (num9 - num5 + 2) * 4 + 2, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == num8 && !closed {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    // p4 = p1 + p1 x (0, 1, 0), as LDPE does it with BigDecimals (the same sums)
                    p4x = p1x - p1z;
                    p4y = p1y;
                    p4z = p1z + p1x;
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == num8 && closed {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    p4x = at((num3 - num5) * 4 + 2, 0);
                    p4y = at((num3 - num5) * 4 + 2, 1);
                    p4z = at((num3 - num5) * 4 + 2, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                num3 += 1;
                pointIndex += 4;
            }
            p1x = at(pointIndex + 1, 0);
            p1y = at(pointIndex + 1, 1);
            p1z = at(pointIndex + 1, 2);
            p2x = at(pointIndex, 0);
            p2y = at(pointIndex, 1);
            p2z = at(pointIndex, 2);
            p3x = at(pointIndex - 3, 0);
            p3y = at(pointIndex - 3, 1);
            p3z = at(pointIndex - 3, 2);
            p4x = at(pointIndex + 2, 0);
            p4y = at(pointIndex + 1, 1);
            p4z = at(pointIndex + 2, 2);
            cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
            pointIndex += 4;
        }
    out
}

pub(super) fn tube(points: &Pts, num: isize, num5: isize, num8: isize, closed: bool) -> String {
    let at = |i: isize, c: usize| points[i as usize][c];
    let mut out = String::new();
    let (mut p1x, mut p1y, mut p1z, mut p2x, mut p2y, mut p2z, mut p3x, mut p3y, mut p3z, mut p4x, mut p4y, mut p4z) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
        let mut pointIndex: isize = 0;
        for num2 in 0..=num8 {
            let mut num9: isize = num - 1;
            let mut num3: isize = num5;
            let mut ringSize: isize = (num9 - num5 + 1) * 4;
            let mut ringStart: isize = pointIndex;
            while num3 <= num9 {
                p1x = at(pointIndex + 2, 0);
                p1y = at(pointIndex + 2, 1);
                p1z = at(pointIndex + 2, 2);
                p2x = at(pointIndex + 3, 0);
                p2y = at(pointIndex + 3, 1);
                p2z = at(pointIndex + 3, 2);
                p3x = at(pointIndex + 1, 0);
                p3y = at(pointIndex + 1, 1);
                p3z = at(pointIndex + 1, 2);
                p4x = at(ringStart + (pointIndex + 6) % ringSize, 0);
                p4y = at(ringStart + (pointIndex + 6) % ringSize, 1);
                p4z = at(ringStart + (pointIndex + 6) % ringSize, 2);
                cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                if num2 == 0 && !closed {
                    p1x = at(pointIndex, 0);
                    p1y = at(pointIndex, 1);
                    p1z = at(pointIndex, 2);
                    p2x = at(pointIndex + 3, 0);
                    p2y = at(pointIndex + 3, 1);
                    p2z = at(pointIndex + 3, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = -at(pointIndex + 1, 2);
                    p4x = at(pointIndex + 1, 0);
                    p4y = at(pointIndex + 1, 1);
                    p4z = at(pointIndex + 1, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 < num8 {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    p4x = at(ringStart + ringSize + (pointIndex + 1) % ringSize, 0);
                    p4y = at(ringStart + ringSize + (pointIndex + 1) % ringSize, 1);
                    p4z = at(ringStart + ringSize + (pointIndex + 1) % ringSize, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == num8 && !closed {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    // p4 = p1 + p1 x (0, 1, 0), as LDPE does it with BigDecimals (the same sums)
                    p4x = p1x - p1z;
                    p4y = p1y;
                    p4z = p1z + p1x;
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == num8 && closed {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    p4x = at((num3 - num5) * 4 + 1, 0);
                    p4y = at((num3 - num5) * 4 + 1, 1);
                    p4z = at((num3 - num5) * 4 + 1, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                num3 += 1;
                pointIndex += 4;
            }
        }
    out
}

pub(super) fn outside(points: &Pts, num: isize, num5: isize, num8: isize, closed: bool) -> String {
    let at = |i: isize, c: usize| points[i as usize][c];
    let mut out = String::new();
    let (mut p1x, mut p1y, mut p1z, mut p2x, mut p2y, mut p2z, mut p3x, mut p3y, mut p3z, mut p4x, mut p4y, mut p4z) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
        let mut pointIndex: isize = 0;
        for num2 in 0..=num8 {
            p1x = at(pointIndex + 2, 0);
            p1y = at(pointIndex + 2, 1);
            p1z = at(pointIndex + 2, 2);
            p2x = at(pointIndex + 3, 0);
            p2y = at(pointIndex + 3, 1);
            p2z = at(pointIndex + 3, 2);
            p3x = at(pointIndex + 6, 0);
            p3y = at(pointIndex + 6, 1);
            p3z = at(pointIndex + 6, 2);
            p4x = at(pointIndex + 1, 0);
            p4y = at(pointIndex + 3, 1);
            p4z = at(pointIndex + 1, 2);
            pointIndex += 4;
            cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
            let mut num9: isize = num - 1;
            let mut num3: isize = num5;
            while num3 <= num9 {
                if num3 != num9 {
                    p1x = at(pointIndex + 2, 0);
                    p1y = at(pointIndex + 2, 1);
                    p1z = at(pointIndex + 2, 2);
                    p2x = at(pointIndex + 3, 0);
                    p2y = at(pointIndex + 3, 1);
                    p2z = at(pointIndex + 3, 2);
                    p3x = at(pointIndex + 1, 0);
                    p3y = at(pointIndex + 1, 1);
                    p3z = at(pointIndex + 1, 2);
                    p4x = at(pointIndex + 6, 0);
                    p4y = at(pointIndex + 6, 1);
                    p4z = at(pointIndex + 6, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == 0 && !closed {
                    p1x = at(pointIndex, 0);
                    p1y = at(pointIndex, 1);
                    p1z = at(pointIndex, 2);
                    p2x = at(pointIndex + 3, 0);
                    p2y = at(pointIndex + 3, 1);
                    p2z = at(pointIndex + 3, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = -at(pointIndex + 1, 2);
                    p4x = at(pointIndex + 1, 0);
                    p4y = at(pointIndex + 1, 1);
                    p4z = at(pointIndex + 1, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 < num8 {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    p4x = at(pointIndex + (num9 - num5 + 2) * 4 + 2, 0);
                    p4y = at(pointIndex + (num9 - num5 + 2) * 4 + 2, 1);
                    p4z = at(pointIndex + (num9 - num5 + 2) * 4 + 2, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == num8 && !closed {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    // p4 = p1 + p1 x (0, 1, 0), as LDPE does it with BigDecimals (the same sums)
                    p4x = p1x - p1z;
                    p4y = p1y;
                    p4z = p1z + p1x;
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                if num2 == num8 && closed {
                    p1x = at(pointIndex + 1, 0);
                    p1y = at(pointIndex + 1, 1);
                    p1z = at(pointIndex + 1, 2);
                    p2x = at(pointIndex + 2, 0);
                    p2y = at(pointIndex + 2, 1);
                    p2z = at(pointIndex + 2, 2);
                    p3x = at(pointIndex, 0);
                    p3y = at(pointIndex, 1);
                    p3z = at(pointIndex, 2);
                    p4x = at((num3 - num5) * 4 + 2, 0);
                    p4y = at((num3 - num5) * 4 + 2, 1);
                    p4z = at((num3 - num5) * 4 + 2, 2);
                    cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
                }
                num3 += 1;
                pointIndex += 4;
            }
            p1x = at(pointIndex + 1, 0);
            p1y = at(pointIndex + 1, 1);
            p1z = at(pointIndex + 1, 2);
            p2x = at(pointIndex, 0);
            p2y = at(pointIndex, 1);
            p2z = at(pointIndex, 2);
            p3x = at(pointIndex - 3, 0);
            p3y = at(pointIndex - 3, 1);
            p3z = at(pointIndex - 3, 2);
            p4x = at(pointIndex + 1, 0);
            p4y = at(pointIndex + 2, 1);
            p4z = at(pointIndex + 1, 2);
            cond(&mut out, [[p1x, p1y, p1z], [p2x, p2y, p2z], [p3x, p3y, p3z], [p4x, p4y, p4z]]);
            pointIndex += 4;
        }
    out
}

