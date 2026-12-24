//! Wavefront OBJ export (with its `.mtl`), for tools that do not read glTF.
//!
//! Same conventions as the glTF export: metres (1 LDU = 0.4 mm), Y up (the LDraw axes are
//! flipped, a proper rotation, so the winding is kept). Mirrored instances get their winding
//! reversed so faces keep pointing outward. One object per placed part; one material per
//! resolved colour. Normals are left out (flat shading: viewers derive them). Edge lines are
//! not exported.

use crate::colors::{resolve_color, ColorTable, DEFAULT_COLOR};
use crate::geometry::GeometryBuilder;
use crate::gltf::LDU_TO_METRES;
use crate::math::apply;
use crate::model::ModelData;
use crate::resolver::Source;
use crate::text::fmt_num;
use std::collections::BTreeMap;
use std::fmt::Write;

/// The OBJ text and the MTL text. `mtl_name` is the file name the OBJ refers to (`model.mtl`).
pub fn export_obj<S: Source>(
    builder: &mut GeometryBuilder<S>,
    colors: &ColorTable,
    model: &ModelData,
    mtl_name: &str,
) -> Result<(String, String), String> {
    builder.without_library_textures(|builder| write_obj(builder, colors, model, mtl_name))
}

fn write_obj<S: Source>(
    builder: &mut GeometryBuilder<S>,
    colors: &ColorTable,
    model: &ModelData,
    mtl_name: &str,
) -> Result<(String, String), String> {
    let mut obj = String::new();
    let mut materials: BTreeMap<(u32, u32), String> = BTreeMap::new(); // (rgb, alpha bits) -> name
    let _ = writeln!(obj, "# {} - exported by tessera (metres, Y up)", model.name);
    let _ = writeln!(obj, "mtllib {mtl_name}");
    let mut base = 1usize; // OBJ indices are 1-based and global
    for inst in &model.instances {
        let geo = builder.build(&inst.part)?;
        let parent = resolve_color(colors, inst.color, DEFAULT_COLOR);
        let m = &inst.matrix;
        let mut wrote_header = false;
        for g in geo.faces.iter().filter(|g| !g.positions.is_empty()) {
            if !wrote_header {
                let _ = writeln!(obj, "o {}#{}", inst.part.trim_end_matches(".dat"), inst.id);
                wrote_header = true;
            }
            let c = resolve_color(colors, g.color, parent);
            let next = materials.len();
            let name = materials.entry((c.value, c.alpha.to_bits())).or_insert_with(|| format!("c{next}_{:06x}", c.value));
            let _ = writeln!(obj, "usemtl {name}");
            let n = g.positions.len() / 3;
            for p in g.positions.as_chunks::<3>().0 {
                let w = apply(m, p[0] as f64, p[1] as f64, p[2] as f64);
                // LDraw (x, y, z) -> (x, -y, -z), in metres.
                let _ = writeln!(obj, "v {} {} {}", fmt_num(w[0] * LDU_TO_METRES, 6), fmt_num(-w[1] * LDU_TO_METRES, 6), fmt_num(-w[2] * LDU_TO_METRES, 6));
            }
            for t in 0..n / 3 {
                let (a, b, c3) = (base + t * 3, base + t * 3 + 1, base + t * 3 + 2);
                if inst.mirrored {
                    let _ = writeln!(obj, "f {a} {c3} {b}");
                } else {
                    let _ = writeln!(obj, "f {a} {b} {c3}");
                }
            }
            base += n;
        }
    }
    let mut mtl = String::new();
    for ((rgb, alpha_bits), name) in &materials {
        let (r, g, b) = ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255);
        let alpha = f32::from_bits(*alpha_bits);
        let _ = writeln!(mtl, "newmtl {name}");
        let _ = writeln!(mtl, "Kd {:.4} {:.4} {:.4}", r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let _ = writeln!(mtl, "Ks 0.2 0.2 0.2\nNs 60\nd {alpha:.3}\nillum 2\n");
    }
    Ok((obj, mtl))
}
