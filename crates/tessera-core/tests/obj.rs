use tessera_core::*;

struct Empty;
impl Source for Empty {
    fn read(&self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
}

const COLORS: &str = "0 !COLOUR Red CODE 4 VALUE #FF0000 EDGE #333333
0 !COLOUR Trans_Clear CODE 47 VALUE #FCFCFC EDGE #C1DFF0 ALPHA 128";

const MODEL: &str = "0 FILE main.ldr
1 4 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat
1 47 100 0 0 -1 0 0 0 1 0 0 0 1 tri.dat
0 FILE tri.dat
0 BFC CERTIFY CCW
3 16 0 0 0 20 0 0 0 0 20
";

fn export(text: &str) -> (String, String) {
    let colors = parse_ldconfig(COLORS);
    let mut resolver = FileResolver::new(Empty);
    let model = build_model_from_text(&mut resolver, text, Default::default()).unwrap();
    let mut b = GeometryBuilder::new(resolver, colors.clone());
    export_obj(&mut b, &colors, &model, "m.mtl").unwrap()
}

#[test]
fn writes_objects_vertices_faces_and_materials() {
    let (obj, mtl) = export(MODEL);
    assert!(obj.contains("mtllib m.mtl"));
    assert_eq!(obj.matches("\no tri#").count(), 2);
    assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 6);
    // two triangles, indices are global: the second starts at 4
    assert!(obj.contains("\nf 1 2 3\n"));
    assert!(obj.contains("\nf 4 6 5\n"), "the mirrored instance has its winding reversed:\n{obj}");
    assert_eq!(mtl.matches("newmtl").count(), 2);
    assert!(mtl.contains("Kd 1.0000 0.0000 0.0000"));
    assert!(mtl.contains("d 0.502"), "transparent colour keeps its alpha:\n{mtl}");
}

#[test]
fn flips_axes_and_converts_to_metres() {
    // vertex (20, 0, 0) of the triangle -> x = 20 * 0.0004
    let (obj, _) = export(MODEL);
    assert!(obj.contains("\nv 0.008 0 0\n"), "{obj}");
}

#[test]
fn model_without_parts_still_valid() {
    let (obj, mtl) = export("0 FILE main.ldr\n");
    assert!(obj.contains("mtllib"));
    assert!(mtl.is_empty());
}
