use tessera_core::*;
use serde_json::Value;

struct Empty;
impl Source for Empty {
    fn read(&self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
}

const COLORS: &str = "0 !COLOUR Red CODE 4 VALUE #B40000 EDGE #333333
0 !COLOUR Trans_Clear CODE 47 VALUE #FCFCFC EDGE #C1DFF0 ALPHA 128
0 !COLOUR Chrome_Silver CODE 383 VALUE #CECECE EDGE #9C9C9C CHROME";

const MODEL: &str = "0 FILE main.ldr
1 4 0 0 0 1 0 0 0 1 0 0 0 1 sub.ldr
0 STEP
1 47 100 0 0 1 0 0 0 1 0 0 0 1 tri.dat
1 383 0 0 0 -1 0 0 0 1 0 0 0 1 tri.dat
0 FILE sub.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat
0 FILE tri.dat
0 BFC CERTIFY CCW
3 16 0 0 0 20 0 0 0 0 20
";

/// Exports MODEL and splits the GLB into (json, binary chunk, total length).
fn export(text: &str) -> (Value, Vec<u8>, Vec<u8>) {
    let colors = parse_ldconfig(COLORS);
    let mut resolver = FileResolver::new(Empty);
    let model = build_model_from_text(&mut resolver, text, Default::default()).unwrap();
    let mut b = GeometryBuilder::new(resolver, colors.clone());
    let glb = export_glb(&mut b, &colors, &model).unwrap();
    let u32at = |o: usize| u32::from_le_bytes(glb[o..o + 4].try_into().unwrap()) as usize;
    assert_eq!(u32at(0), 0x4654_6C67, "magic glTF");
    assert_eq!(u32at(4), 2, "version");
    assert_eq!(u32at(8), glb.len(), "total length");
    let jlen = u32at(12);
    assert_eq!(u32at(16), 0x4E4F_534A, "first chunk is JSON");
    assert_eq!(jlen % 4, 0, "JSON chunk is 4-byte aligned");
    let json: Value = serde_json::from_slice(&glb[20..20 + jlen]).unwrap();
    let bo = 20 + jlen;
    if bo == glb.len() {
        return (json, Vec::new(), glb); // no geometry: a GLB may have no BIN chunk at all
    }
    assert_eq!(u32at(bo + 4), 0x004E_4942, "second chunk is BIN");
    let blen = u32at(bo);
    assert_eq!(blen % 4, 0);
    assert_eq!(bo + 8 + blen, glb.len());
    (json, glb[bo + 8..bo + 8 + blen].to_vec(), glb)
}

fn det3(m: &[Value]) -> f64 {
    let f = |i: usize| m[i].as_f64().unwrap();
    // column-major 4x4: columns are f(0..3), f(4..7), f(8..11)
    let (a, b, c) = ([f(0), f(1), f(2)], [f(4), f(5), f(6)], [f(8), f(9), f(10)]);
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
}

#[test]
fn structure_units_and_hierarchy() {
    let (j, bin, _) = export(MODEL);
    assert_eq!(j["asset"]["version"], "2.0");
    let nodes = j["nodes"].as_array().unwrap();
    // root + two assemblies (main, sub) + three parts
    assert_eq!(nodes.len(), 6);
    let root = &nodes[0];
    assert_eq!(root["rotation"], serde_json::json!([1.0, 0.0, 0.0, 0.0]));
    assert!((root["scale"][0].as_f64().unwrap() - 0.0004).abs() < 1e-12, "1 LDU = 0.4 mm");
    // main -> sub + two parts; sub -> one part
    assert_eq!(nodes[1]["children"].as_array().unwrap().len(), 3);
    assert!(nodes[2]["children"].as_array().unwrap().len() == 1);
    assert_eq!(nodes[1]["extras"]["parts"], 3);
    // a part node carries its LDraw data
    let part = nodes.iter().find(|n| n["extras"]["color"] == 47).unwrap();
    assert_eq!((part["extras"]["part"].as_str(), part["extras"]["step"].as_u64()), (Some("tri.dat"), Some(2)));
    assert!(!bin.is_empty());
}

#[test]
fn vertex_data_is_shared_between_colours_and_in_bounds() {
    let (j, bin, _) = export(MODEL);
    assert_eq!(j["meshes"].as_array().unwrap().len(), 3, "one mesh per (part, colour)");
    // one triangle group: one POSITION and one NORMAL accessor, reused by the three meshes
    assert_eq!(j["accessors"].as_array().unwrap().len(), 2);
    let pos = &j["accessors"][0];
    assert_eq!((pos["count"].as_u64(), pos["type"].as_str(), pos["componentType"].as_u64()), (Some(3), Some("VEC3"), Some(5126)));
    assert_eq!(pos["min"], serde_json::json!([0.0, 0.0, 0.0]));
    assert_eq!(pos["max"], serde_json::json!([20.0, 0.0, 20.0]));
    for v in j["bufferViews"].as_array().unwrap() {
        assert!(v["byteOffset"].as_u64().unwrap() + v["byteLength"].as_u64().unwrap() <= bin.len() as u64);
        assert_eq!(v["byteOffset"].as_u64().unwrap() % 4, 0);
    }
    assert_eq!(j["buffers"][0]["byteLength"].as_u64().unwrap() as usize, bin.len());
    // the flat normal of this triangle (x then z, CCW in LDraw space) is read back from the binary
    let nv = &j["bufferViews"][j["accessors"][1]["bufferView"].as_u64().unwrap() as usize];
    let o = nv["byteOffset"].as_u64().unwrap() as usize;
    let f = |i: usize| f32::from_le_bytes(bin[o + i * 4..o + i * 4 + 4].try_into().unwrap());
    let n = [f(0), f(1), f(2)];
    assert!(n[0].abs() < 1e-6 && n[2].abs() < 1e-6 && (n[1].abs() - 1.0).abs() < 1e-6, "{n:?}");
}

#[test]
fn materials_follow_colour_and_finish() {
    let (j, _, _) = export(MODEL);
    let mats = j["materials"].as_array().unwrap();
    assert_eq!(mats.len(), 3);
    let by = |name: &str| mats.iter().find(|m| m["name"].as_str().unwrap().starts_with(name)).unwrap_or_else(|| panic!("{name} in {mats:?}"));
    let red = by("#B40000");
    assert!(red.get("alphaMode").is_none());
    assert_eq!(red["pbrMetallicRoughness"]["metallicFactor"], 0.0);
    // sRGB B4 -> linear 0.456
    assert!((red["pbrMetallicRoughness"]["baseColorFactor"][0].as_f64().unwrap() - 0.4564).abs() < 1e-3);
    let glass = by("#FCFCFC");
    assert_eq!(glass["alphaMode"], "BLEND");
    assert!((glass["pbrMetallicRoughness"]["baseColorFactor"][3].as_f64().unwrap() - 128.0 / 255.0).abs() < 1e-6);
    let chrome = by("#CECECE");
    assert_eq!(chrome["pbrMetallicRoughness"]["metallicFactor"], 1.0);
    assert!(chrome["pbrMetallicRoughness"]["roughnessFactor"].as_f64().unwrap() < 0.2);
    // BFC-certified geometry is single-sided
    assert_eq!(red["doubleSided"], false);
}

#[test]
fn mirrored_instances_keep_a_negative_determinant_and_others_do_not() {
    let (j, _, _) = export(MODEL);
    let nodes = j["nodes"].as_array().unwrap();
    let dets: Vec<(i64, f64)> = nodes
        .iter()
        .filter(|n| n.get("mesh").is_some())
        .map(|n| (n["extras"]["color"].as_i64().unwrap(), det3(n["matrix"].as_array().unwrap())))
        .collect();
    for (color, d) in dets {
        assert_eq!(d < 0.0, color == 383, "colour {color}: determinant {d}");
    }
}

#[test]
fn a_model_without_geometry_is_still_a_valid_file() {
    let (j, bin, _) = export("0 FILE main.ldr\n");
    assert_eq!(j["nodes"].as_array().unwrap().len(), 2); // root + the (empty) main assembly
    assert!(j.get("meshes").is_none() && bin.is_empty());
}
