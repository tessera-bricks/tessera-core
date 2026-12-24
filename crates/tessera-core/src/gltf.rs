//! glTF 2.0 binary (`.glb`) export, for Unreal Engine, Blender and any glTF viewer.
//!
//! What goes out:
//! - Units: metres (1 LDU = 0.4 mm, the LDraw spec), Y up. The LDraw axes are handled by one root
//!   node (rotation of 180 degrees about X plus a uniform scale), so part geometry and the
//!   instance matrices stay exactly as in the LDraw file.
//! - One node per placed part (`extras`: part file, LDraw colour, build step, id), under one node
//!   per sub-model placement, so assemblies (a door, an axle) are groups in the outliner.
//! - One mesh per (part, colour), one primitive per colour group. Vertex data is shared between
//!   colours of the same part. Flat normals are written explicitly: brick models are faceted.
//! - Materials follow the LDraw finish (plastic, chrome, metal, pearlescent, rubber, transparent).
//!   Their metallic/roughness values are this project's own choice, not taken from any program.
//! - Mirrored instances keep a negative-determinant matrix; glTF defines the winding flip for it.
//! - A part that is sheared or flattened (some flexible parts) has its matrix applied to a mesh of
//!   its own: glTF only allows translation, rotation and scale on a node.
//! - Edge lines, conditional lines and texture images (stickers) are not exported. A part with an
//!   image of the library is written with the polygons it gives instead.

use crate::colors::{resolve_color, ColorTable, Finish, ResolvedColor, DEFAULT_COLOR};
use crate::geometry::GeometryBuilder;
use crate::math::{apply, det, dot, norm, Mat};
use crate::model::{to_column_major_4x4, ModelData};
use crate::resolver::Source;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Metres per LDraw unit.
pub const LDU_TO_METRES: f64 = 0.0004;

#[derive(Default)]
struct Bin {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Bin {
    /// Appends `values` (3 floats per element) and returns the accessor index.
    fn vec3(&mut self, values: &[f32], with_bounds: bool) -> usize {
        let offset = self.data.len(); // always a multiple of 4: only f32 is stored
        for v in values {
            self.data.extend_from_slice(&v.to_le_bytes());
        }
        self.views.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": values.len() * 4, "target": 34962 }));
        let mut acc = json!({
            "bufferView": self.views.len() - 1,
            "componentType": 5126,
            "count": values.len() / 3,
            "type": "VEC3",
        });
        if with_bounds {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for p in values.as_chunks::<3>().0 {
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
            acc["min"] = json!(lo);
            acc["max"] = json!(hi);
        }
        self.accessors.push(acc);
        self.accessors.len() - 1
    }
}

/// Flat normals, one per vertex, for a triangle list.
fn flat_normals(positions: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(positions.len());
    for t in positions.as_chunks::<9>().0 {
        let (a, b, c) = ([t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        n = if len > 1e-12 { [n[0] / len, n[1] / len, n[2] / len] } else { [0.0, 1.0, 0.0] }; // degenerate
        for _ in 0..3 {
            out.extend_from_slice(&n);
        }
    }
    out
}

/// Whether the matrix is a translation, a rotation and a scale: its axes at right angles and none
/// of them null.
fn is_trs(m: &Mat) -> bool {
    let axes = [0, 1, 2].map(|j| [m[j], m[4 + j], m[8 + j]]);
    let long = axes.map(norm);
    long.iter().all(|&l| l > 1e-6) && [(0, 1), (0, 2), (1, 2)].iter().all(|&(a, b)| dot(axes[a], axes[b]).abs() < 1e-4 * long[a] * long[b])
}

/// The triangles put where `m` says, still turned outward when it mirrors.
fn placed(positions: &[f32], m: &Mat) -> Vec<f32> {
    let order = if det(m) < 0.0 { [0, 2, 1] } else { [0, 1, 2] };
    let mut out = Vec::with_capacity(positions.len());
    for t in positions.as_chunks::<9>().0 {
        for v in order {
            out.extend(apply(m, t[v * 3] as f64, t[v * 3 + 1] as f64, t[v * 3 + 2] as f64).map(|c| c as f32));
        }
    }
    out
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// (metallic, roughness) per LDraw finish; plastic when none.
fn finish_params(f: Option<Finish>) -> (f64, f64) {
    match f {
        None => (0.0, 0.35),
        Some(Finish::Chrome) => (1.0, 0.05),
        Some(Finish::Metal) => (0.8, 0.35),
        Some(Finish::MatteMetallic) => (0.6, 0.5),
        Some(Finish::Pearlescent) => (0.4, 0.4),
        Some(Finish::Rubber) => (0.0, 0.9),
        Some(Finish::Material) => (0.0, 0.5),
    }
}

fn material(c: &ResolvedColor, double_sided: bool) -> Value {
    let ch = |s: u32| srgb_to_linear(((c.value >> s) & 0xff) as f64 / 255.0);
    let (metallic, roughness) = finish_params(c.finish);
    let mut m = json!({
        "name": format!("#{:06X}{}", c.value, c.finish.map_or(String::new(), |f| format!(" {f:?}"))),
        "pbrMetallicRoughness": {
            "baseColorFactor": [ch(16), ch(8), ch(0), c.alpha],
            "metallicFactor": metallic,
            "roughnessFactor": roughness,
        },
        "doubleSided": double_sided,
    });
    if c.alpha < 1.0 {
        m["alphaMode"] = json!("BLEND");
    }
    m
}

/// Builds the `.glb` bytes of a model.
pub fn export_glb<S: Source>(builder: &mut GeometryBuilder<S>, colors: &ColorTable, model: &ModelData) -> Result<Vec<u8>, String> {
    builder.without_library_textures(|builder| write_glb(builder, colors, model))
}

fn write_glb<S: Source>(builder: &mut GeometryBuilder<S>, colors: &ColorTable, model: &ModelData) -> Result<Vec<u8>, String> {
    let mut bin = Bin::default();
    let mut materials: Vec<Value> = Vec::new();
    let mut material_index: HashMap<(u32, u32, Option<Finish>, bool), usize> = HashMap::new();
    let mut meshes: Vec<Value> = Vec::new();
    // Vertex data is uploaded once per (part, colour group), whatever the part's colour.
    let mut accessors: HashMap<(String, usize), (usize, usize)> = HashMap::new();
    // the second key is the instance that has a mesh of its own, because its matrix is baked in it
    let mut mesh_of: HashMap<(String, i32, Option<u32>), Option<usize>> = HashMap::new();

    for inst in &model.instances {
        let baked = (!is_trs(&inst.matrix)).then_some(inst.id);
        let key = (inst.part.clone(), inst.color, baked);
        if mesh_of.contains_key(&key) {
            continue;
        }
        let geo = builder.build(&inst.part)?;
        let parent = resolve_color(colors, inst.color, DEFAULT_COLOR);
        let mut prims = Vec::new();
        for (gi, g) in geo.faces.iter().enumerate() {
            if g.positions.is_empty() {
                continue;
            }
            let mut write = |positions: &[f32]| (bin.vec3(positions, true), bin.vec3(&flat_normals(positions), false));
            let (pos, nor) = match baked {
                Some(_) => write(&placed(&g.positions, &inst.matrix)),
                None => *accessors.entry((inst.part.clone(), gi)).or_insert_with(|| write(&g.positions)),
            };
            let c = resolve_color(colors, g.color, parent);
            let mk = (c.value, c.alpha.to_bits(), c.finish, g.double_sided);
            let mat = *material_index.entry(mk).or_insert_with(|| {
                materials.push(material(&c, g.double_sided));
                materials.len() - 1
            });
            prims.push(json!({ "attributes": { "POSITION": pos, "NORMAL": nor }, "material": mat, "mode": 4 }));
        }
        let idx = (!prims.is_empty()).then(|| {
            meshes.push(json!({ "name": inst.part.trim_end_matches(".dat"), "primitives": prims }));
            meshes.len() - 1
        });
        mesh_of.insert(key, idx);
    }

    // Nodes: 0 = root (axes + units), then one per sub-model placement, then one per part.
    let a0 = 1;
    let p0 = a0 + model.nodes.len();
    let mut nodes: Vec<Value> = Vec::with_capacity(p0 + model.instances.len());
    nodes.push(json!({
        "name": "LDraw",
        "rotation": [1.0, 0.0, 0.0, 0.0], // 180 degrees about X: LDraw (x, y, z) -> glTF (x, -y, -z)
        "scale": [LDU_TO_METRES, LDU_TO_METRES, LDU_TO_METRES],
        "children": [a0],
    }));
    // the children and the piece count of every sub-model, gathered once
    let mut below: Vec<Vec<usize>> = vec![Vec::new(); model.nodes.len()];
    let mut pieces = vec![0usize; model.nodes.len()];
    for n in &model.nodes {
        if let Some(parent) = n.parent {
            below[parent].push(a0 + n.id);
        }
    }
    // by position: the ids of a part of a model are not its indices
    for (k, inst) in model.instances.iter().enumerate() {
        below[inst.node].push(p0 + k);
        let mut node = model.is_piece(inst).then_some(inst.node);
        while let Some(i) = node {
            pieces[i] += 1;
            node = model.nodes[i].parent;
        }
    }
    for (n, children) in model.nodes.iter().zip(below) {
        let mut v = json!({ "name": n.name.trim_end_matches(".ldr").trim_end_matches(".mpd"), "extras": { "parts": pieces[n.id] } });
        if !children.is_empty() {
            v["children"] = json!(children);
        }
        nodes.push(v);
    }
    for inst in &model.instances {
        let mut v = json!({
            "name": format!("{}#{}", inst.part.trim_end_matches(".dat"), inst.id),
            "extras": { "part": inst.part, "color": inst.color, "step": inst.step, "id": inst.id },
        });
        let baked = (!is_trs(&inst.matrix)).then_some(inst.id);
        if baked.is_none() {
            v["matrix"] = json!(to_column_major_4x4(&inst.matrix));
        }
        if let Some(Some(m)) = mesh_of.get(&(inst.part.clone(), inst.color, baked)) {
            v["mesh"] = json!(m);
        }
        nodes.push(v);
    }

    let mut root = json!({
        "asset": { "version": "2.0", "generator": "tessera", "extras": { "units": "metres (1 LDU = 0.4 mm)", "steps": model.step_count } },
        "scene": 0,
        "scenes": [{ "name": model.name, "nodes": [0] }],
        "nodes": nodes,
    });
    // glTF forbids empty arrays: a model with nothing to draw has none of these
    let with_bin = !meshes.is_empty();
    if with_bin {
        root["buffers"] = json!([{ "byteLength": bin.data.len() }]);
        root["meshes"] = json!(meshes);
        root["materials"] = json!(materials);
        root["accessors"] = json!(bin.accessors);
        root["bufferViews"] = json!(bin.views);
    }

    // GLB container: 12-byte header, a JSON chunk padded with spaces, a BIN chunk padded with zeros.
    let mut json_bytes = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let mut data = bin.data;
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + if with_bin { 8 + data.len() } else { 0 };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes()); // "glTF"
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    if with_bin {
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // "BIN\0"
        out.extend_from_slice(&data);
    }
    Ok(out)
}
