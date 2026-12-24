//! Generator of standard LDraw primitives (circle, disc, cylinder, ring, cone, chord…).
//!
//! Port of `PrimGen2Dialog.buildPrimitiveSource` from LDPartEditor (Copyright (c) 2012 - this year,
//! Nils Schmidt, MIT licence; itself reverse engineered from Mike's PrimGen2). The output is meant
//! to be **byte for byte** what LDPE writes, quirks included (see the cone's conditional lines),
//! so primitives made by either tool are interchangeable; the tests are LDPE's own `PrimGen2Test`.

mod torus;

use std::f64::consts::PI;

/// What to generate. Names follow the LDraw library: `4-4cyli.dat` is a full (4/4) cylinder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Circle,
    Ring,
    Cone,
    Cylinder,
    CylinderWithoutConditionals,
    Disc,
    DiscNegative,
    DiscNegativeTruncated,
    Chord,
    TangentialRingSegment,
    /// `cyls`: the wall of a cylinder cut by a slope.
    CylinderSloped,
    /// `cyls2`: the same, convex.
    CylinderSlopedConvex,
    /// `cylh`: helical cylinder.
    CylinderHelical,
    /// `edgh`: the edge of a helical cylinder.
    CylinderHelicalEdge,
    /// `1-8sphe`: an eighth of a sphere (`segments` is not used).
    EightSphere,
    /// A torus (`t…`, `r…`): see [`Spec::major`], [`Spec::minor`], [`Spec::torus`].
    Torus,
}

/// Which wall of a torus is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TorusKind {
    Inside,
    Outside,
    Tube,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub shape: Shape,
    /// Segments in a full turn: 16 (standard), 48 (hi-res), 8 (lo-res), or any other.
    pub divisions: u32,
    /// Segments drawn, `1..=divisions` (`divisions` is a full turn).
    pub segments: u32,
    /// Inner radius of a ring or cone.
    pub size: f64,
    /// Width of a ring or cone (outer radius minus inner), 1 for the library's own.
    pub width: f64,
    /// Winding: counter-clockwise (`BFC CERTIFY CCW`) or clockwise.
    pub ccw: bool,
    /// Torus: major and minor radius (the tube), what is made, and the edges around the tube
    /// (0 = as many as `divisions`; another number makes a mixed-mode torus).
    pub major: f64,
    pub minor: f64,
    pub torus: TorusKind,
    pub edges: u32,
    /// Author fields of the header; either may be empty.
    pub real_name: String,
    pub ldraw_name: String,
}

impl Spec {
    pub fn new(shape: Shape, divisions: u32, segments: u32) -> Spec {
        Spec { shape, divisions, segments, size: 1.0, width: 1.0, ccw: true, major: 4.0, minor: 1.0, torus: TorusKind::Outside, edges: 0, real_name: String::new(), ldraw_name: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Primitive {
    /// File name, e.g. `4-4cyli.dat`.
    pub name: String,
    /// Where it belongs in the library below `p/`: `4-4cyli.dat`, `48/4-4cyli.dat`, `8/…`, `32/…`.
    pub path: String,
    /// First line of the file.
    pub title: String,
    /// The whole file.
    pub text: String,
    /// Would the LDraw library accept it as is (16 or 48 divisions, CCW, whole numbers for sizes).
    pub standard: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimError {
    /// `divisions` or `segments` is zero.
    ZeroSize,
    /// More segments than divisions.
    TooManySegments,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b > 0 {
        (a, b) = (b, a % b);
    }
    a
}

// ------------------------------------------------------------------ number formats (Java's)

/// `removeTrailingZeros`: `0.5000` → `0.5`, `1.0000` → `1`, `-0.0000` → `0`.
fn strip(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() { "0".into() } else { t.into() }
}

/// `removeTrailingZeros(decformat4f.format(d))`: four decimals, half-even on the exact value.
fn f4(d: f64) -> String {
    strip(&format!("{d:.4}"))
}

/// `removeTrailingZeros2`: as [`strip`], and a whole number gets `.0` (except 0): `1` → `1.0`.
fn frac(d: f64) -> String {
    let s = f4(d);
    if !s.contains('.') && s != "0" { format!("{s}.0") } else { s }
}

/// Java's `round4f`: to four decimals, half-even on the exact value, back to a double.
fn round4(d: f64) -> f64 {
    format!("{d:.4}").parse().unwrap_or(d)
}

/// `formatDec`: the shortest text of `d`, rounded half-up to 8 decimals then to 4 (the double
/// rounding is on purpose: it is what LDPE does), zeros stripped. `Display` of an `f64` is the
/// shortest round-trip text, like Java's `String.valueOf` since JDK 19.
fn dec(d: f64) -> String {
    let s = format!("{d}");
    let (neg, body) = match s.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, s.as_str()),
    };
    let (int, fra) = body.split_once('.').unwrap_or((body, ""));
    if fra.len() > 30 || int.len() > 8 {
        return if int.len() > 8 { s } else { "0".into() };
    }
    let mut m: i128 = format!("{int}{fra}").parse().unwrap_or(0);
    let mut scale = fra.len() as u32;
    for to in [8u32, 4] {
        if scale > to {
            let p = 10i128.pow(scale - to);
            let (q, r) = (m / p, m % p);
            m = if r * 2 >= p { q + 1 } else { q };
        } else {
            m *= 10i128.pow(to - scale);
        }
        scale = to;
    }
    if m == 0 {
        return "0".into();
    }
    let p = 10i128.pow(4);
    let (i, f) = (m / p, m % p);
    let text = if f == 0 { format!("{i}") } else { format!("{i}.{f:04}").trim_end_matches('0').to_string() };
    if neg { format!("-{text}") } else { text }
}

fn pt(x: f64, y: f64, z: f64) -> String {
    format!("{} {} {}", dec(x), dec(y), dec(z))
}

/// Angle of corner `n` of a circle cut in `divisions`, the way LDPE computes it.
fn ang(n: f64, divisions: f64) -> f64 {
    n * (360.0 / divisions) * PI / 180.0
}

// ------------------------------------------------------------------ the shapes

/// Four corners of a quad on the cylinder wall, in the order LDPE writes them.
fn cylinder(d: u32, s: u32, ccw: bool, conditionals: bool) -> String {
    let (df, mut out) = (d as f64, String::new());
    for n in 0..s {
        let n = n as f64;
        let (a1, a2) = (ang(n + 1.0, df), ang(n, df));
        let p1 = (a1.cos(), 0.0, a1.sin());
        let p2 = (a2.cos(), 0.0, a2.sin());
        let (p3, p4) = ((p2.0, 1.0, p2.2), (p1.0, 1.0, p1.2));
        let order = if ccw { [p1, p2, p3, p4] } else { [p4, p3, p2, p1] };
        out += &format!("4 16 {}\n", order.iter().map(|p| pt(p.0, p.1, p.2)).collect::<Vec<_>>().join(" "));
    }
    if !conditionals {
        return out;
    }
    out += "0 // conditional lines\n";
    for n in 0..=s {
        if n == d {
            break;
        }
        let a = ang(n as f64, df);
        let (p1, p2) = ((a.cos(), 1.0, a.sin()), (a.cos(), 0.0, a.sin()));
        let (p3, p4);
        let (nf, last) = (n as f64, 2.0 * PI);
        if d == s || (n != 0 && n != s) {
            let (b, c) = (ang(nf - 1.0, df), ang(nf + 1.0, df));
            p3 = (b.cos(), 1.0, b.sin());
            p4 = (c.cos(), 1.0, c.sin());
        } else if n == 0 {
            // LDPE uses a tangent for z here (and only here); kept so the files are identical.
            p3 = ((nf / df * last).cos(), 1.0, ((nf - 1.0) / df * last).tan());
            p4 = (((nf + 1.0) / df * last).cos(), 1.0, ((nf + 1.0) / df * last).sin());
        } else {
            let k = (2.0 * PI / df).cos();
            p3 = (((nf - 1.0) / df * last).cos(), 1.0, ((nf - 1.0) / df * last).sin());
            p4 = (((nf + 1.0) / df * last).cos() / k, 1.0, ((nf + 1.0) / df * last).sin() / k);
        }
        out += &format!("5 24 {}\n", [p1, p2, p3, p4].iter().map(|p| pt(p.0, p.1, p.2)).collect::<Vec<_>>().join(" "));
    }
    out
}

/// The wall of a sloped (`cyls`), convex sloped (`cyls2`) or helical (`cylh`) cylinder.
///
/// Port of LDPE's `cylinderSloped` ("DONT TOUCH THIS CODE! It simply works"), including its
/// oddities: the first conditional line of a partial turn uses a tangent, the last one a rescaled point.
fn cylinder_sloped(d: u32, s: u32, ccw: bool, convex: bool, helical: bool) -> String {
    let (df, mut out) = (d as f64, String::new());
    let quarter = df / 4.0;
    for n in 0..s {
        let nf = n as f64;
        let (a1, a2) = (ang(nf + 1.0, df), ang(nf, df));
        let mut p = [(a1.cos(), 0.0, a1.sin()), (a2.cos(), 0.0, a2.sin()), (a2.cos(), 1.0 - a2.cos(), a2.sin()), (a1.cos(), 1.0 - a1.cos(), a1.sin())];
        if convex {
            for q in &mut p {
                q.0 *= -1.0;
            }
            p[2].1 = 1.0 - p[2].1;
            p[3].1 = 1.0 - p[3].1;
        }
        if helical {
            p[2].1 = nf / quarter;
            p[3].1 = (nf + 1.0) / quarter;
        }
        let order = if ccw ^ convex { [p[0], p[1], p[2], p[3]] } else { [p[3], p[2], p[1], p[0]] };
        out += &format!("4 16 {}\n", order.iter().map(|q| pt(q.0, q.1, q.2)).collect::<Vec<_>>().join(" "));
    }
    out += "0 // conditional lines\n";
    let last = 2.0 * PI;
    for n in 0..=s {
        if n == d {
            break;
        }
        let nf = n as f64;
        let a = ang(nf, df);
        let mut p1 = (a.cos(), 0.0, a.sin());
        let mut p2 = (a.cos(), 1.0 - a.cos(), a.sin());
        let (mut p3, mut p4);
        if d == s || (n != 0 && n != s) {
            let (b, c) = (ang(nf - 1.0, df), ang(nf + 1.0, df));
            p3 = (b.cos(), 1.0 - p2.0, b.sin());
            p4 = (c.cos(), 1.0 - p1.0, c.sin());
        } else if n == 0 {
            p3 = ((nf / df * last).cos(), 1.0 - p2.0, ((nf - 1.0) / df * last).tan());
            p4 = (((nf + 1.0) / df * last).cos(), 1.0 - p1.0, ((nf + 1.0) / df * last).sin());
        } else {
            let k = (2.0 * PI / df).cos();
            p3 = (((nf - 1.0) / df * last).cos(), 1.0 - p2.0, ((nf - 1.0) / df * last).sin());
            p4 = (((nf + 1.0) / df * last).cos() / k, 1.0 - p1.0, ((nf + 1.0) / df * last).sin() / k);
        }
        if convex {
            p1.0 *= -1.0;
            p2.0 *= -1.0;
            p3.0 *= -1.0;
            p4.0 *= -1.0;
            p2.1 = 1.0 - p2.1;
            p3.1 = 0.0;
            p4.1 = 0.0;
        }
        if helical {
            p2.1 = nf / quarter;
            p3.1 = 0.0;
            p4.1 = 0.0;
        }
        out += &format!("5 24 {}\n", [p1, p2, p3, p4].iter().map(|q| pt(q.0, q.1, q.2)).collect::<Vec<_>>().join(" "));
    }
    out
}

type V3 = [f32; 3];

/// A float the way Java's `Float.toString` writes it (`1.0`, `0.57735026`, `1.0E-4`): the eighth of
/// a sphere of LDPE is written with it, not with the four decimals of the other primitives.
fn java_float(x: f32) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let a = x.abs();
    if (1e-3..1e7).contains(&a) {
        let t = format!("{x}");
        return if t.contains('.') { t } else { format!("{t}.0") };
    }
    let t = format!("{x:e}");
    let (m, e) = t.split_once('e').unwrap_or((&t, "0"));
    format!("{m}{}E{e}", if m.contains('.') { "" } else { ".0" })
}

fn v3(v: V3) -> String {
    format!("{} {} {}", java_float(v[0]), java_float(v[1]), java_float(v[2]))
}

fn v_add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn v_sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v_scale(a: V3, f: f32) -> V3 {
    [a[0] * f, a[1] * f, a[2] * f]
}

fn v_unit(a: V3) -> V3 {
    let len = ((a[0] * a[0] + a[1] * a[1] + a[2] * a[2]) as f64).sqrt() as f32;
    // `p.scale(radius / p.length())` with a radius of 1, in single precision
    v_scale(a, 1.0f32 / len)
}

/// Port of LDPE's `EightSphereGenerator.addEightSphere` (with conditional lines): the points are
/// single precision, as there.
fn eight_sphere(divisions: u32) -> String {
    let u = (divisions / 4) as usize;
    let mut lines: Vec<String> = Vec::new();
    let (mut zx, mut zy, mut zz) = (vec![[0f32; 3]; u + 1], vec![[0f32; 3]; u + 1], vec![[0f32; 3]; u + 1]);
    for i in 0..=u {
        let angle = (2.0 * PI / divisions as f64 * i as f64) as f32;
        let x = (1.0f32 as f64 / ((angle as f64).tan() + 1.0)) as f32;
        zy[i] = [x, 0.0, 1.0 - x];
        zz[i] = [zy[i][2], zy[i][0], zy[i][1]];
        zx[i] = [zy[i][1], zy[i][2], zy[i][0]];
    }
    let cross = |i: usize, j: usize| -> V3 {
        if i + j == u {
            return zx[j];
        } else if i == 0 {
            return zz[u - j];
        } else if j == 0 {
            return zy[i];
        }
        let mut t = v_add(zy[i], zx[u - i]);
        for q in [zz[u - j], zx[j], zy[i + j], zz[u - i - j]] {
            t = v_add(t, q);
        }
        v_scale(v_sub(v_sub(v_sub(t, zx[0]), zy[0]), zz[0]), 1.0 / 9.0f32)
    };
    let on_sphere = |p: V3| -> V3 { v_unit(p) };
    let mut all: Vec<V3> = Vec::new();
    for j in 0..u {
        let count = u - j;
        let mut strip: Vec<V3> = Vec::new();
        for i in 0..count {
            if i == 0 {
                let p1 = on_sphere(cross(i, j));
                strip.push(p1);
                all.push(p1);
            }
            let p2 = on_sphere(cross(i, j + 1));
            let p3 = on_sphere(cross(i + 1, j));
            strip.extend([p2, p3]);
            all.extend([p2, p3]);
        }
        let mut flip = false;
        for k in 0..strip.len().saturating_sub(2) {
            let (a, mut b, mut c) = (strip[k], strip[k + 1], strip[k + 2]);
            if flip {
                std::mem::swap(&mut b, &mut c);
            }
            lines.push(format!("3 16 {} {} {}", v3(a), v3(b), v3(c)));
            flip = !flip;
        }
    }
    let index = |i: usize, j: usize| -> usize { (0..j).map(|k| (u - k) * 2 + 1).sum::<usize>() + i };
    let cond = |p: [V3; 4]| format!("5 24 {} {} {} {}", v3(p[0]), v3(p[1]), v3(p[2]), v3(p[3]));
    let mut main = 0usize;
    for j in 0..u {
        let count = u - j;
        for i in 0..count {
            let mut p3 = if i > 0 {
                all[main - 1]
            } else {
                let mut q = all[main];
                q[2] -= 1.0;
                q
            };
            let mut p4 = all[main + 2];
            let (mut p1, mut p2) = (all[main], all[main + 1]);
            lines.push(cond([p1, p2, p3, p4]));
            p3 = p1;
            p1 = p2;
            p2 = p4;
            p4 = if i < count - 1 {
                all[main + 3]
            } else {
                let mut q = all[main + 1];
                q[0] -= 1.0;
                q
            };
            lines.push(cond([p1, p2, p3, p4]));
            p1 = all[main];
            p2 = all[main + 2];
            p3 = all[main + 1];
            p4 = if j == 0 {
                let mut q = all[main];
                q[1] -= 1.0;
                q
            } else {
                all[index(i * 2 + 2, j - 1)]
            };
            lines.push(cond([p1, p2, p3, p4]));
            main += 2;
        }
        main += 1;
    }
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// Java's `Math.round` for the positive numbers used here.
fn round_half_up(x: f64) -> isize {
    (x + 0.5).floor() as isize
}

/// `removeTrailingZeros3`: as [`strip`], and a whole number gets `.00`.
fn frac3(d: f64) -> String {
    let s = f4(d);
    match s.find('.') {
        None if s != "0" => format!("{s}.00"),
        Some(i) if s.len() - i < 2 => format!("{s}0"),
        _ => s,
    }
}

/// A torus, port of LDPE's `torus`: the quads, then the conditional lines of the chosen wall.
fn torus(d: u32, s: u32, edges: u32, kind: TorusKind, major: f64, minor: f64, ccw: bool) -> String {
    let mut out = String::new();
    if s > d {
        return out;
    }
    let (df, ef) = (d as f64, edges as f64);
    let (num5, num): (isize, isize) = match kind {
        TorusKind::Inside => (round_half_up(ef / 4.0 * 3.0), edges as isize),
        TorusKind::Outside => (0, round_half_up(ef / 4.0)),
        TorusKind::Tube => (0, edges as isize),
    };
    let num8 = s as isize - 1;
    let ratio = if edges != d { df / ef } else { 1.0 };
    // the four corners of the quad at sweep step `n2` and tube step `n3`
    let corner = |n2: f64, n3: f64| -> [f64; 3] {
        let ring = major + round4(ang(ratio * n3, df).sin()) * minor;
        [round4(ang(n2, df).cos()) * ring * 1.0 / major, round4(ang(n3, ef).cos()) * minor * 1.0 / major, round4(ang(n2, df).sin()) * ring * 1.0 / major]
    };
    let quad = |n2: f64, n3: f64| [corner(n2, n3), corner(n2 + 1.0, n3), corner(n2 + 1.0, n3 + 1.0), corner(n2, n3 + 1.0)];
    let mut points: Vec<[f64; 3]> = Vec::new();
    for n2 in 0..=num8 {
        let n9 = num - 1;
        let mut n3 = num5;
        if kind != TorusKind::Tube {
            // a virtual quad before the first one
            points.extend(quad(n2 as f64, (n3 - 1) as f64));
        }
        while n3 <= n9 {
            let q = quad(n2 as f64, n3 as f64);
            points.extend(q);
            let order = if ccw { [q[0], q[1], q[2], q[3]] } else { [q[3], q[2], q[1], q[0]] };
            out += &format!("4 16 {}\n", order.iter().map(|p| pt(p[0], p[1], p[2])).collect::<Vec<_>>().join(" "));
            n3 += 1;
        }
        if kind != TorusKind::Tube {
            // and one after the last
            points.extend(quad(n2 as f64, n3 as f64));
        }
    }
    out += "0 // conditional lines\n";
    let closed = s == d;
    out += &match kind {
        TorusKind::Outside => torus::outside(&points, num, num5, num8, closed),
        TorusKind::Inside => torus::inside(&points, num, num5, num8, closed),
        TorusKind::Tube => torus::tube(&points, num, num5, num8, closed),
    };
    out
}

/// A radius the way Java prints a `double`: `4.0`, `2.5`.
fn java_double(x: f64) -> String {
    format!("{x:?}")
}

/// `edgh`: the line along a helical cylinder.
fn helical_edge(d: u32, s: u32) -> String {
    let (df, mut out) = (d as f64, String::new());
    for n in 0..s {
        let nf = n as f64;
        let (a1, a2) = (ang(nf + 1.0, df), ang(nf, df));
        out += &format!("2 24 {} {}\n", pt(a1.cos(), (nf + 1.0) / (df / 4.0), a1.sin()), pt(a2.cos(), nf / (df / 4.0), a2.sin()));
    }
    out
}

/// Radii of a ring or cone point at corner `n`: `round4(cos/sin) * r`.
fn rc(a: f64, r: f64) -> (f64, f64) {
    (round4(a.cos()) * r, round4(a.sin()) * r)
}

fn band(d: u32, s: u32, inner: f64, width: f64, ccw: bool, cone: bool) -> String {
    let (df, mut out) = (d as f64, String::new());
    let (y_in, y_out) = if cone { (1.0, 0.0) } else { (0.0, 0.0) };
    let outer = width + inner;
    for i in 0..s {
        let i = i as f64;
        let ((x1, z1), (x2, z2)) = (rc(ang(i, df), inner), rc(ang(i + 1.0, df), inner));
        let ((x3, z3), (x4, z4)) = (rc(ang(i + 1.0, df), outer), rc(ang(i, df), outer));
        let (p1, p2, p3, p4) = ((x1, y_in, z1), (x2, y_in, z2), (x3, y_out, z3), (x4, y_out, z4));
        // The ring and the cone wind opposite ways in LDPE.
        let forward = if cone { ccw } else { !ccw };
        let order = if forward { [p1, p2, p3, p4] } else { [p4, p3, p2, p1] };
        out += &format!("4 16 {}\n", order.iter().map(|p| pt(p.0, p.1, p.2)).collect::<Vec<_>>().join(" "));
    }
    if !cone {
        return out;
    }
    out += "0 // conditional lines\n";
    for n in 0..=s {
        if n == d {
            break;
        }
        let nf = n as f64;
        let (x1, z1) = rc(ang(nf, df), inner);
        let (x2, z2) = rc(ang(nf, df), outer);
        let (p3, p4);
        let last = 2.0 * PI;
        if d == s || (n != 0 && n != s) {
            let (a, b) = (rc(ang(nf - 1.0, df), inner), rc(ang(nf + 1.0, df), inner));
            p3 = (a.0, 1.0, a.1);
            p4 = (b.0, 1.0, b.1);
        } else if n == 0 {
            p3 = (round4((nf / df * last).cos()) * inner, 1.0, round4(((nf - 1.0) / df * last).tan()) * inner);
            p4 = (round4(((nf + 1.0) / df * last).cos()) * inner, 1.0, round4(((nf + 1.0) / df * last).sin()) * inner);
        } else {
            let k = (2.0 * PI / df).cos();
            p3 = (round4(((nf - 1.0) / df * last).cos()) * inner, 1.0, round4(((nf - 1.0) / df * last).sin()) * inner);
            p4 = (round4(((nf + 1.0) / df * last).cos() / k) * inner, 1.0, round4(((nf + 1.0) / df * last).sin() / k) * inner);
        }
        out += &format!("5 24 {}\n", [(x1, 1.0, z1), (x2, 0.0, z2), p3, p4].iter().map(|p| pt(p.0, p.1, p.2)).collect::<Vec<_>>().join(" "));
    }
    out
}

fn tri(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> String {
    let p = |q: (f64, f64)| format!("{} 0 {}", f4(q.0), f4(q.1));
    format!("3 16 {} {} {}\n", p(a), p(b), p(c))
}

/// Builds the file. `Err` for sizes that make no primitive.
pub fn build(spec: &Spec) -> Result<Primitive, PrimError> {
    let (d, s) = (spec.divisions, spec.segments);
    if d == 0 || s == 0 {
        return Err(PrimError::ZeroSize);
    }
    if s > d {
        return Err(PrimError::TooManySegments);
    }
    let g = gcd(d, s);
    let (mut upper, mut lower) = (s / g, d / g);
    if lower == 2 {
        (lower, upper) = (4, upper * 2);
    } else if lower == 1 {
        (lower, upper) = (4, 4);
    }
    let (resolution, folder, kind) = if d != 16 {
        let r = if d > 16 { "Hi-Res " } else { "Lo-Res " };
        let folder = if d == 48 || d == 8 { format!("{d}/") } else { String::new() };
        (r, folder, format!("0 !LDRAW_ORG Unofficial_{d}_Primitive\n"))
    } else {
        ("", String::new(), "0 !LDRAW_ORG Unofficial_Primitive\n".to_string())
    };
    let prefix = if d != 16 { format!("{d}\\") } else { String::new() };
    let (width_suffix, width_title) = if spec.width != 1.0 { (format!("w{}", f4(spec.width)), format!(" Width {}", f4(spec.width))) } else { Default::default() };
    let author = match (spec.real_name.is_empty(), spec.ldraw_name.is_empty()) {
        (true, true) => "Primitive Generator 2".to_string(),
        (false, true) => spec.real_name.clone(),
        (true, false) => format!("[{}]", spec.ldraw_name),
        (false, false) => format!("{} [{}]", spec.real_name, spec.ldraw_name),
    };
    let fraction = frac(s as f64 / d as f64);
    let size_title = format!("{} x {}", {
        let t = f4(spec.size);
        if t.len() == 1 { format!(" {t}") } else { t }
    }, fraction);
    let ring_name = |tag: &str| format!("{upper}-{lower}{tag}{}{width_suffix}.dat", f4(spec.size));
    let (name, title, body) = match spec.shape {
        Shape::Circle => {
            let mut b = String::new();
            let delta = PI * 2.0 / d as f64;
            let mut angle = 0.0;
            for _ in 0..s {
                let next = angle + delta;
                b += &format!("2 24 {} 0 {} {} 0 {}\n", f4(f64::cos(angle)), f4(f64::sin(angle)), f4(f64::cos(next)), f4(f64::sin(next)));
                angle = next;
            }
            (format!("{upper}-{lower}edge.dat"), format!("{resolution}Circle {fraction}"), b)
        }
        Shape::Ring => (ring_name("ring"), format!("{resolution}Ring {size_title}{width_title}"), band(d, s, spec.size, spec.width, spec.ccw, false)),
        Shape::Cone => (ring_name("con"), format!("{resolution}Cone {size_title}{width_title}"), band(d, s, spec.size, spec.width, spec.ccw, true)),
        Shape::Cylinder => (format!("{upper}-{lower}cyli.dat"), format!("{resolution}Cylinder {fraction}"), cylinder(d, s, spec.ccw, true)),
        Shape::CylinderWithoutConditionals => {
            (format!("{upper}-{lower}cyli2.dat"), format!("{resolution}Cylinder {fraction}  without Conditional Lines"), cylinder(d, s, spec.ccw, false))
        }
        Shape::Disc => {
            let mut b = String::new();
            let delta = PI * 2.0 / d as f64;
            let mut angle = 0.0;
            for _ in 0..s {
                let next = angle + delta;
                let (p1, p2) = ((angle.cos(), angle.sin()), (next.cos(), next.sin()));
                b += &if spec.ccw { tri((0.0, 0.0), p1, p2) } else { tri(p2, p1, (0.0, 0.0)) };
                angle = next;
            }
            (format!("{upper}-{lower}disc.dat"), format!("{resolution}Disc {fraction}"), b)
        }
        Shape::DiscNegative | Shape::DiscNegativeTruncated => {
            let truncated = spec.shape == Shape::DiscNegativeTruncated;
            let delta = PI * 2.0 / d as f64;
            let (s1, s2, s3) = (d / 4, d / 4 * 2, d / 4 * 3);
            let mut end = 0.0;
            for _ in 0..s {
                end += delta;
            }
            let truncated_z = end.sin();
            let (mut b, mut angle) = (String::new(), 0.0);
            for i in 0..s {
                let next = angle + delta;
                let (p2, p1) = ((angle.cos(), angle.sin()), (next.cos(), next.sin()));
                let p3 = if i < s1 {
                    (1.0, if truncated { truncated_z } else { 1.0 })
                } else if i < s2 {
                    (-1.0, 1.0)
                } else if i < s3 {
                    (-1.0, -1.0)
                } else {
                    (1.0, -1.0)
                };
                b += &if spec.ccw { tri(p3, p1, p2) } else { tri(p2, p1, p3) };
                angle = next;
            }
            let t = if truncated { "Truncated " } else { "" };
            (format!("{upper}-{lower}ndis.dat"), format!("{resolution}Disc Negative {t}{fraction}"), b)
        }
        Shape::Chord => {
            let delta = PI * 2.0 / d as f64;
            let (mut b, mut angle) = (String::new(), delta);
            for _ in 0..s - 1 {
                let next = angle + delta;
                let (p1, p2) = ((angle.cos(), angle.sin()), (next.cos(), next.sin()));
                b += &if spec.ccw { tri((1.0, 0.0), p1, p2) } else { tri(p2, p1, (1.0, 0.0)) };
                angle = next;
            }
            (format!("{upper}-{lower}chrd.dat"), format!("{resolution}Chord {fraction}"), b)
        }
        Shape::CylinderSloped => (format!("{upper}-{lower}cyls.dat"), format!("{resolution}Cylinder Sloped {fraction}"), cylinder_sloped(d, s, spec.ccw, false, false)),
        Shape::CylinderSlopedConvex => (format!("{upper}-{lower}cyls2.dat"), format!("{resolution}Cylinder Sloped {fraction} Convex"), cylinder_sloped(d, s, spec.ccw, true, false)),
        Shape::CylinderHelical => (format!("{upper}-{lower}cylh.dat"), format!("{resolution}Cylinder Helical {fraction}"), cylinder_sloped(d, s, spec.ccw, false, true)),
        Shape::CylinderHelicalEdge => (format!("{upper}-{lower}edgh.dat"), format!("{resolution}Cylinder Helical Edge {fraction}"), helical_edge(d, s)),
        Shape::Torus => {
            let (major, minor) = (spec.major, spec.minor);
            if major <= 0.0 || minor <= 0.0 {
                return Err(PrimError::ZeroSize);
            }
            let edges = if spec.edges == 0 { d } else { spec.edges };
            let mixed = edges != d;
            // an inside torus needs a major radius above the tube's
            let kind = if spec.torus == TorusKind::Inside && major <= minor.trunc() { TorusKind::Outside } else { spec.torus };
            let sweep = format!("{:.4}", minor / major);
            let sweep2 = if sweep == "1.0000" {
                "unit".to_string()
            } else {
                let digits = sweep.replace('.', "");
                let zero = sweep.starts_with('0');
                digits.chars().skip(usize::from(zero)).take(4).collect()
            };
            let code = match (upper, lower) {
                (2, 4) => "02".to_string(),
                (1, l) if l < 10 => format!("0{l}"),
                (1, l) if l < 100 => l.to_string(),
                (4, 4) => "01".to_string(),
                _ => "99".to_string(),
            };
            let (tt, t) = match kind {
                TorusKind::Inside => (" Inside  1 x ", "i"),
                TorusKind::Outside => (" Outside  1 x ", "o"),
                TorusKind::Tube => (" Tube  1 x ", "q"),
            };
            let mut r = if minor >= major { "r" } else { "t" }.to_string();
            let mut res = resolution;
            if mixed {
                r.push('m');
                res = "Mixed-Mode ";
            }
            let part = if mixed { format!("{:.4}", s as f64 / d as f64) } else { frac(s as f64 / d as f64) };
            let body = format!(
                "0 // Major Radius: {}\n0 // Tube(Minor) Radius: {}\n0 // Segments(Sweep): {s}/{d} = {}\n0 // 1 9 0 0 0 1 0 0 0 1 0 0 0 1 4-4edge.dat\n0 // 1 12 1 0 0 {sweep} 0 0 0 0 {sweep} 0 1 0 4-4edge.dat\n\n{}",
                java_double(major),
                java_double(minor),
                frac3(s as f64 / d as f64),
                torus(d, s, edges, kind, major, minor, spec.ccw)
            );
            (format!("{r}{code}{t}{sweep2}.dat"), format!("{res}Torus{tt}{sweep} x {part}"), body)
        }
        Shape::EightSphere => ("1-8sphe.dat".to_string(), format!("{resolution}Sphere {fraction}"), eight_sphere(d)),
        Shape::TangentialRingSegment => {
            // Always 16 sides: there is no hi-res outer tangent.
            let step = (d / 16).max(1);
            let (delta, delta_t) = (PI * 2.0 / d as f64, PI / 16.0);
            let scale = 1.0 / delta_t.cos();
            let (mut b, mut angle, mut angle_t) = (String::new(), 0.0, -delta_t);
            for i in 0..s {
                let next = angle + delta;
                let (p1, p2) = ((angle.cos(), angle.sin()), (next.cos(), next.sin()));
                if i % step == 0 {
                    angle_t += delta_t * 2.0;
                }
                let p3 = (angle_t.cos() * scale, angle_t.sin() * scale);
                b += &if spec.ccw { tri(p2, p1, p3) } else { tri(p3, p1, p2) };
                angle = next;
            }
            (format!("{upper}-{lower}tang.dat"), format!("{resolution}Disc Negative Tangent {fraction}"), b)
        }
    };
    let text = format!(
        "0 {title}\n0 Name: {prefix}{name}\n0 Author: {author}\n{kind}0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt\n\n0 BFC CERTIFY {}\n\n{body}0 // Build by LDPartEditor (PrimGen 2.X)",
        if spec.ccw { "CCW" } else { "CW" }
    );
    let standard = (d == 16 || d == 48)
        && spec.ccw
        && match spec.shape {
            Shape::DiscNegativeTruncated => s < d && d / s >= 4,
            Shape::Ring | Shape::Cone => spec.size % 1.0 == 0.0 && spec.width == 1.0,
            _ => true,
        };
    Ok(Primitive { path: format!("{folder}{name}"), name, title, text, standard })
}
