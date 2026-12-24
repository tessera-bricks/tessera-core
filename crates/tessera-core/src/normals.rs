//! Smooth vertex normals for a triangle soup.
//!
//! LDraw parts have no normals and are modelled as faceted triangles; curved surfaces (studs,
//! wheels, cylinders) need their normals blended across neighbouring triangles to look round. A
//! vertex normal averages the normals of the triangles meeting at the same position, but only those
//! within `crease_degrees` of its own triangle, so hard edges (the corners of a brick) stay sharp.
//! The neighbours are weighted by the angle each triangle makes at the vertex (not by area), so a
//! face split into more triangles than its neighbour does not pull the result toward itself.

use std::collections::HashMap;

/// One unit normal per vertex (same layout as `positions`: 9 floats per triangle).
pub fn compute_smooth_normals(positions: &[f32], crease_degrees: f64) -> Vec<f32> {
    let vertex_count = positions.len() / 3;
    let triangle_count = vertex_count / 3;
    let mut out = vec![0f32; vertex_count * 3];
    let p = |i: usize| positions[i] as f64;

    // Unit face normals, and the interior angle of every triangle corner (per vertex).
    let mut unit = vec![0f64; triangle_count * 3];
    let mut angle = vec![0f64; vertex_count];
    for t in 0..triangle_count {
        let i = t * 9;
        let (ax, ay, az) = (p(i + 3) - p(i), p(i + 4) - p(i + 1), p(i + 5) - p(i + 2));
        let (bx, by, bz) = (p(i + 6) - p(i), p(i + 7) - p(i + 1), p(i + 8) - p(i + 2));
        let (nx, ny, nz) = (ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx);
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len > 0.0 {
            unit[t * 3..t * 3 + 3].copy_from_slice(&[nx / len, ny / len, nz / len]);
        }
        for c in 0..3 {
            let cur = i + c * 3;
            let nxt = i + ((c + 1) % 3) * 3;
            let prv = i + ((c + 2) % 3) * 3;
            let (e1x, e1y, e1z) = (p(nxt) - p(cur), p(nxt + 1) - p(cur + 1), p(nxt + 2) - p(cur + 2));
            let (e2x, e2y, e2z) = (p(prv) - p(cur), p(prv + 1) - p(cur + 1), p(prv + 2) - p(cur + 2));
            let denom = (e1x * e1x + e1y * e1y + e1z * e1z).sqrt() * (e2x * e2x + e2y * e2y + e2z * e2z).sqrt();
            let cos = if denom > 0.0 { (e1x * e2x + e1y * e2y + e1z * e2z) / denom } else { 1.0 };
            angle[t * 3 + c] = cos.clamp(-1.0, 1.0).acos();
        }
    }

    // Vertices sharing a position (quantised to 0.01 LDU) end up in the same bucket.
    let quantise = |v: f32| (v as f64 * 100.0 + 0.5).floor() as i32;
    let key = |v: usize| [quantise(positions[v * 3]), quantise(positions[v * 3 + 1]), quantise(positions[v * 3 + 2])];
    let mut buckets: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for v in 0..vertex_count {
        buckets.entry(key(v)).or_default().push(v);
    }

    let cos_crease = (crease_degrees.to_radians()).cos();
    for v in 0..vertex_count {
        let t = v / 3;
        let (ux, uy, uz) = (unit[t * 3], unit[t * 3 + 1], unit[t * 3 + 2]);
        let (mut sx, mut sy, mut sz) = (0.0, 0.0, 0.0);
        for &w in &buckets[&key(v)] {
            let s = w / 3;
            let dot = ux * unit[s * 3] + uy * unit[s * 3 + 1] + uz * unit[s * 3 + 2];
            if dot < cos_crease {
                continue;
            }
            let weight = angle[w];
            sx += unit[s * 3] * weight;
            sy += unit[s * 3 + 1] * weight;
            sz += unit[s * 3 + 2] * weight;
        }
        let len = (sx * sx + sy * sy + sz * sz).sqrt();
        let n = if len > 0.0 { [sx / len, sy / len, sz / len] } else { [ux, uy, uz] }; // degenerate: keep the face normal
        out[v * 3..v * 3 + 3].copy_from_slice(&[n[0] as f32, n[1] as f32, n[2] as f32]);
    }
    out
}
