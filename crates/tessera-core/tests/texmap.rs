use tessera_core::{build_model_from_text, parse_data, parse_ldconfig, FileResolver, GeometryBuilder, MemSource};

const TRI: &str = "0 !TEXMAP START PLANAR 0 0 0 10 0 0 0 0 20 a.png\n\
    3 4 0 0 0 10 0 0 0 0 20\n\
    0 !: 3 4 5 0 10 5 0 0 0 0 10\n\
    0 !TEXMAP FALLBACK\n\
    3 1 0 0 0 1 0 0 0 0 1\n\
    0 !TEXMAP END\n";

fn faces(data: &str) -> Vec<tessera_core::GeometryGroup> {
    let text = format!("0 FILE m.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s.dat\n0 FILE s.dat\n{TRI}{data}");
    let mut resolver = FileResolver::new(MemSource::new());
    build_model_from_text(&mut resolver, &text, Default::default()).unwrap();
    let mut builder = GeometryBuilder::new(resolver, parse_ldconfig(""));
    builder.build("s.dat").unwrap().faces.clone()
}

#[test]
fn data_blocks_are_decoded() {
    assert_eq!(parse_data("0 !DATA A.PNG\r\n0 !: aGVs\r\n0 !: bG8=\r\n0 FILE x.ldr\r\n"), vec![("a.png".to_string(), b"hello".to_vec())]);
}

#[test]
fn planar_texture_covers_its_block() {
    let f = faces("0 !DATA a.png\n0 !: aGVsbG8=\n");
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].texture.as_ref().unwrap().name, "a.png");
    // the plain triangle and the `0 !:` one, not the fallback
    assert_eq!(f[0].positions.len(), 18);
    assert_eq!(f[0].uvs[..6], [0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    assert_eq!(f[0].uvs[6..], [0.5, 0.5, 0.5, 0.0, 0.0, 0.5]);
}

#[test]
fn without_its_image_the_fallback_is_drawn() {
    let f = faces("");
    assert!(f.iter().all(|g| g.texture.is_none() && g.uvs.is_empty()));
    // the plain triangle and the fallback, not the `0 !:` one
    assert_eq!(f.iter().map(|g| g.positions.len()).sum::<usize>(), 18);
    assert_eq!(f.len(), 2);
}
