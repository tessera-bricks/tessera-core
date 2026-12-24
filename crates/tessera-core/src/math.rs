//! Affine 3x4 matrix, row-major `[a b c tx, d e f ty, g h i tz]`, in f64.

pub type Mat = [f64; 12];

pub const IDENTITY: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];

/// Builds a matrix from the 12 numbers of an LDraw type-1 line: `x y z a b c d e f g h i`.
pub fn from_ldraw(v: &[f32; 12]) -> Mat {
    from_file_order(v.map(f64::from))
}

/// [`from_ldraw`] without the loss of precision of `f32`.
pub fn from_file_order(v: [f64; 12]) -> Mat {
    let [x, y, z, a, b, c, d, e, f, g, h, i] = v;
    [a, b, c, x, d, e, f, y, g, h, i, z]
}

/// The 12 numbers of `m` in the order of a type-1 line (the reverse of [`from_file_order`]).
pub fn to_file_order(m: &Mat) -> [f64; 12] {
    let [a, b, c, x, d, e, f, y, g, h, i, z] = *m;
    [x, y, z, a, b, c, d, e, f, g, h, i]
}

/// Returns `p * c` (apply `c` first, then `p`).
pub fn mul(p: &Mat, c: &Mat) -> Mat {
    let [pa, pb, pc, px, pd, pe, pf, py, pg, ph, pi, pz] = *p;
    let [ca, cb, cc, cx, cd, ce, cf, cy, cg, ch, ci, cz] = *c;
    [
        pa * ca + pb * cd + pc * cg,
        pa * cb + pb * ce + pc * ch,
        pa * cc + pb * cf + pc * ci,
        pa * cx + pb * cy + pc * cz + px,
        pd * ca + pe * cd + pf * cg,
        pd * cb + pe * ce + pf * ch,
        pd * cc + pe * cf + pf * ci,
        pd * cx + pe * cy + pf * cz + py,
        pg * ca + ph * cd + pi * cg,
        pg * cb + ph * ce + pi * ch,
        pg * cc + ph * cf + pi * ci,
        pg * cx + ph * cy + pi * cz + pz,
    ]
}

/// Determinant of the 3x3 linear part (negative = mirrored).
pub fn det(m: &Mat) -> f64 {
    let [a, b, c, _, d, e, f, _, g, h, i, _] = *m;
    a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
}

/// Transforms the point `(x, y, z)`.
pub fn apply(m: &Mat, x: f64, y: f64, z: f64) -> [f64; 3] {
    let [a, b, c, tx, d, e, f, ty, g, h, i, tz] = *m;
    [a * x + b * y + c * z + tx, d * x + e * y + f * z + ty, g * x + h * y + i * z + tz]
}

/// Transforms the direction `v` (no translation).
pub fn apply_dir(m: &Mat, v: [f64; 3]) -> [f64; 3] {
    let [a, b, c, _, d, e, f, _, g, h, i, _] = *m;
    [a * v[0] + b * v[1] + c * v[2], d * v[0] + e * v[1] + f * v[2], g * v[0] + h * v[1] + i * v[2]]
}

/// The inverse of an affine matrix; `None` if it is singular.
pub fn inverse(m: &Mat) -> Option<Mat> {
    let [a, b, c, tx, d, e, f, ty, g, h, i, tz] = *m;
    let det = det(m);
    if det.abs() < 1e-12 {
        return None;
    }
    let (ia, ib, ic) = ((e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det);
    let (id, ie, if_) = ((f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det);
    let (ig, ih, ii) = ((d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det);
    Some([ia, ib, ic, -(ia * tx + ib * ty + ic * tz), id, ie, if_, -(id * tx + ie * ty + if_ * tz), ig, ih, ii, -(ig * tx + ih * ty + ii * tz)])
}

pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_times_its_inverse_is_the_identity() {
        let m: Mat = [0.0, 0.0, 2.0, 5.0, 0.0, 1.0, 0.0, -3.0, -1.0, 0.0, 0.0, 7.0];
        let back = mul(&m, &inverse(&m).unwrap());
        assert!(back.iter().zip(&IDENTITY).all(|(a, b)| (a - b).abs() < 1e-12), "{back:?}");
        assert!(inverse(&[0.0; 12]).is_none());
        assert_eq!(from_file_order(to_file_order(&m)), m);
    }
}
