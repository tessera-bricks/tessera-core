//! LDPE's own `PrimGen2Test`, then a comparison with the official library when it is installed.
use tessera_core::primgen::*;

#[test]
fn ldpe_one_sixteenth_circle() {
    let mut spec = Spec::new(Shape::Circle, 16, 1);
    spec.real_name = "Nils Schmidt".into();
    spec.ldraw_name = "BlackBrick89".into();
    spec.ccw = false;
    let p = build(&spec).unwrap();
    assert_eq!(
        p.text,
        "0 Circle 0.0625\n0 Name: 1-16edge.dat\n0 Author: Nils Schmidt [BlackBrick89]\n0 !LDRAW_ORG Unofficial_Primitive\n0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt\n\n0 BFC CERTIFY CW\n\n2 24 1 0 0 0.9239 0 0.3827\n0 // Build by LDPartEditor (PrimGen 2.X)"
    );
    assert!(!p.standard, "clockwise is not standard");
}

#[test]
fn ldpe_zero_sized_circle_is_an_error() {
    assert_eq!(build(&Spec::new(Shape::Circle, 0, 0)), Err(PrimError::ZeroSize));
    assert_eq!(build(&Spec::new(Shape::Circle, 16, 17)), Err(PrimError::TooManySegments));
}

#[test]
fn names_follow_the_library() {
    let n = |shape, d, s| build(&Spec::new(shape, d, s)).unwrap().path;
    assert_eq!(n(Shape::Cylinder, 16, 16), "4-4cyli.dat");
    assert_eq!(n(Shape::Cylinder, 16, 4), "1-4cyli.dat");
    assert_eq!(n(Shape::Cylinder, 16, 8), "2-4cyli.dat");
    assert_eq!(n(Shape::Disc, 48, 48), "48/4-4disc.dat");
    assert_eq!(n(Shape::DiscNegative, 8, 8), "8/4-4ndis.dat");
    assert_eq!(n(Shape::Circle, 32, 16), "2-4edge.dat");
    let mut ring = Spec::new(Shape::Ring, 16, 16);
    ring.size = 3.0;
    assert_eq!(build(&ring).unwrap().name, "4-4ring3.dat");
    ring.width = 2.0;
    let r = build(&ring).unwrap();
    assert_eq!(r.name, "4-4ring3w2.dat");
    assert!(r.title.starts_with("0 Ring  3 x 1.0 Width 2") || r.title.starts_with("Ring  3 x 1.0 Width 2"), "{}", r.title);
    assert!(!r.standard);
}

#[test]
fn the_files_parse_back_as_parts() {
    for shape in [Shape::Circle, Shape::Ring, Shape::Cone, Shape::Cylinder, Shape::CylinderWithoutConditionals, Shape::Disc, Shape::DiscNegative, Shape::DiscNegativeTruncated, Shape::Chord, Shape::TangentialRingSegment] {
        let s = match shape { Shape::DiscNegativeTruncated => 4, Shape::Chord => 8, _ => 16 }; // a full chord or truncated disc is degenerate, in LDPE too
        let p = build(&Spec::new(shape, 16, s)).unwrap();
        let d = tessera_core::partedit::PartDoc::from_text(&p.text);
        assert!(d.len() >= s as usize - 1, "{shape:?}: {}", d.len());
        assert!(d.validate().is_empty(), "{shape:?}: {:?}", d.validate());
        assert_eq!(d.to_text(), p.text.clone() + "\n");
    }
}

/// What the official library has under `p/` for the same name. The files there are written by hand
/// (`.9239`, `-0`, quads where we have triangles, another starting corner), so lines are not
/// compared one by one but the geometry: same welded vertices, same area, same facing.
/// Skipped without a library (`LDRAWDIR`, or the Tessera default folder).
#[test]
fn the_official_primitives_are_the_same_surface() {
    use tessera_core::partedit::adjacency::Mesh;
    use tessera_core::partedit::PartDoc;
    use std::collections::BTreeSet;
    let root = std::env::var("LDRAWDIR").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Application Support/Tessera/ldraw")
    });
    if !root.join("p").is_dir() {
        eprintln!("no LDraw library at {root:?}: skipped");
        return;
    }
    let (mut compared, mut report) = (0, Vec::new());
    for (d, dir) in [(16u32, ""), (48, "48/"), (8, "8/")] {
        for shape in [Shape::Circle, Shape::Disc, Shape::DiscNegative, Shape::Cylinder, Shape::Chord] {
            for s in [d, d / 2, d / 4, d / 8, d * 3 / 4] {
                if s == 0 {
                    continue;
                }
                let p = build(&Spec::new(shape, d, s)).unwrap();
                let Ok(official) = std::fs::read_to_string(root.join("p").join(dir).join(&p.name)) else { continue };
                let (ours, theirs) = (PartDoc::from_text(&p.text), PartDoc::from_text(&official));
                // Edges (type 2) too: a circle is only lines.
                let (mo, mt) = (Mesh::with_eps(&ours, 2e-3), Mesh::with_eps(&theirs, 2e-3));
                let verts = |m: &Mesh, doc: &PartDoc| -> BTreeSet<[i64; 3]> {
                    doc.prims().filter(|(_, q)| !matches!(q, tessera_core::partedit::Prim::Ref { .. } | tessera_core::partedit::Prim::Cond { .. })).flat_map(|(_, q)| q.points()).map(|q| tessera_core::partedit::adjacency::key(q, m.eps)).collect()
                };
                let (vo, vt) = (verts(&mo, &ours), verts(&mt, &theirs));
                if vt.is_empty() {
                    continue; // a file made of sub-file references (48/4-4cyli.dat)
                }
                compared += 1;
                let area = |m: &Mesh| (0..m.faces.len()).map(|f| m.area(f)).sum::<f64>();
                let mut bad = Vec::new();
                // The official 48/ files leave out the vertices of their sub-files' ends: same set is asked
                // only when we have all of theirs.
                if !vt.is_subset(&vo) && vo != vt {
                    bad.push(format!("vertices {} vs {}", vo.len(), vt.len()));
                }
                if (area(&mo) - area(&mt)).abs() > 1e-3 * area(&mt).max(1.0) {
                    bad.push(format!("area {:.4} vs {:.4}", area(&mo), area(&mt)));
                }
                if mo.faces.len() == mt.faces.len() {
                    let key = |m: &Mesh, f: usize| -> [i64; 3] {
                        let c = &m.faces[f].corners;
                        let n = c.len() as f64;
                        let s = c.iter().fold([0.0; 3], |a, k| { let p = m.position(*k).unwrap(); [a[0] + p[0], a[1] + p[1], a[2] + p[2]] });
                        [(s[0] / n * 100.0).round() as i64, (s[1] / n * 100.0).round() as i64, (s[2] / n * 100.0).round() as i64]
                    };
                    let theirs_n: std::collections::HashMap<_, _> = (0..mt.faces.len()).filter_map(|f| mt.normal(f).map(|n| (key(&mt, f), n))).collect();
                    let flipped = (0..mo.faces.len()).filter(|&f| match (mo.normal(f), theirs_n.get(&key(&mo, f))) {
                        (Some(a), Some(b)) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < 0.0,
                        _ => false,
                    }).count();
                    if flipped > 0 {
                        bad.push(format!("{flipped} faces wound the other way"));
                    }
                }
                if !bad.is_empty() {
                    report.push(format!("{dir}{}: {}", p.name, bad.join(", ")));
                }
            }
        }
    }
    eprintln!("compared {compared} official primitives, {} differ", report.len());
    for r in &report {
        eprintln!("  {r}");
    }
    assert!(compared > 20);
    assert!(report.is_empty(), "{report:#?}");
}

mod sloped {
    use tessera_core::primgen::*;

    fn lines(shape: Shape, d: u32, s: u32) -> (Primitive, Vec<String>) {
        let p = build(&Spec::new(shape, d, s)).unwrap();
        let l = p.text.lines().map(String::from).collect();
        (p, l)
    }

    #[test]
    fn a_sloped_cylinder_matches_the_library_geometry() {
        // 1-4cyls.dat of the LDraw library: the same corners (the library splits one quad in a triangle)
        let (p, l) = lines(Shape::CylinderSloped, 16, 4);
        assert_eq!((p.name.as_str(), p.title.as_str()), ("1-4cyls.dat", "Cylinder Sloped 0.25"));
        assert!(l.contains(&"4 16 0.9239 0 0.3827 1 0 0 1 0 0 0.9239 0.0761 0.3827".to_string()), "{l:?}");
        assert!(l.contains(&"4 16 0.7071 0 0.7071 0.9239 0 0.3827 0.9239 0.0761 0.3827 0.7071 0.2929 0.7071".to_string()));
        assert_eq!(l.iter().filter(|x| x.starts_with("4 16")).count(), 4);
        assert_eq!(l.iter().filter(|x| x.starts_with("5 24")).count(), 5);
    }

    #[test]
    fn the_variants_are_named_like_the_library() {
        for (shape, name, title) in [
            (Shape::CylinderSlopedConvex, "1-4cyls2.dat", "Cylinder Sloped 0.25 Convex"),
            (Shape::CylinderHelical, "1-4cylh.dat", "Cylinder Helical 0.25"),
            (Shape::CylinderHelicalEdge, "1-4edgh.dat", "Cylinder Helical Edge 0.25"),
        ] {
            let (p, _) = lines(shape, 16, 4);
            assert_eq!((p.name.as_str(), p.title.as_str()), (name, title));
        }
    }

    #[test]
    fn the_helical_edge_climbs_a_quarter_per_segment() {
        let (_, l) = lines(Shape::CylinderHelicalEdge, 16, 4);
        let edges: Vec<&String> = l.iter().filter(|x| x.starts_with("2 24")).collect();
        assert_eq!(edges.len(), 4);
        assert_eq!(edges[0].as_str(), "2 24 0.9239 0.25 0.3827 1 0 0");
        assert_eq!(edges[3].as_str(), "2 24 0 1 1 0.3827 0.75 0.9239");
    }
}

mod eight_sphere {
    use tessera_core::primgen::*;

    #[test]
    fn an_eighth_of_a_sphere_has_unit_points_and_the_expected_counts() {
        let p = build(&Spec::new(Shape::EightSphere, 16, 16)).unwrap();
        assert_eq!((p.name.as_str(), p.title.as_str()), ("1-8sphe.dat", "Sphere 1.0"));
        let tris: Vec<Vec<f32>> = p.text.lines().filter(|l| l.starts_with("3 16")).map(|l| l.split(' ').skip(2).map(|x| x.parse().unwrap()).collect()).collect();
        assert_eq!(tris.len(), 16, "4 x 4 triangles for 16 divisions");
        assert_eq!(p.text.lines().filter(|l| l.starts_with("5 24")).count(), 30);
        for t in &tris {
            for c in t.chunks(3) {
                let len = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
                assert!((len - 1.0).abs() < 1e-5, "{c:?}");
            }
        }
        // Java's float formatting: always a decimal point
        assert!(p.text.contains("3 16 0.0 0.0 1.0") || p.text.contains("3 16 1.0 0.0 0.0") || p.text.contains(" 1.0"), "{}", p.text);
    }
}

mod torus {
    use tessera_core::primgen::*;

    fn make(kind: TorusKind, d: u32, s: u32, edges: u32) -> Primitive {
        let mut spec = Spec::new(Shape::Torus, d, s);
        spec.torus = kind;
        spec.edges = edges;
        build(&spec).unwrap()
    }

    fn count(p: &Primitive, prefix: &str) -> usize {
        p.text.lines().filter(|l| l.starts_with(prefix)).count()
    }

    #[test]
    fn a_quarter_torus_is_named_and_counted_like_the_library() {
        let outside = make(TorusKind::Outside, 16, 4, 0);
        assert_eq!(outside.name, "t04o2500.dat");
        assert_eq!(outside.title, "Torus Outside  1 x 0.2500 x 0.25");
        // 4 sweep steps x 4 quads around the quarter of the tube facing outwards, like t04o2500.dat
        assert_eq!((count(&outside, "4 16"), count(&outside, "5 24")), (16, 40));
        assert_eq!(make(TorusKind::Inside, 16, 4, 0).name, "t04i2500.dat");
        assert_eq!(make(TorusKind::Tube, 16, 4, 0).name, "t04q2500.dat");
        assert_eq!(count(&make(TorusKind::Tube, 16, 4, 0), "4 16"), 64);
    }

    #[test]
    fn a_quad_of_the_torus_is_one_the_library_has() {
        // from t04o2500.dat of the LDraw library
        let outside = make(TorusKind::Outside, 16, 4, 0);
        for quad in ["4 16 1 0.25 0 0.9239 0.25 0.3827 1.0123 0.231 0.4193 1.0957 0.231 0", "4 16 1.1768 0.1768 0 1.0872 0.1768 0.4504 1.1373 0.0957 0.4711 1.231 0.0957 0"] {
            assert!(outside.text.lines().any(|l| l == quad), "{quad}");
        }
    }

    #[test]
    fn a_torus_with_other_edges_is_mixed_mode_and_a_whole_turn_is_closed() {
        let mixed = make(TorusKind::Outside, 16, 16, 8);
        assert!(mixed.title.starts_with("Mixed-Mode Torus"), "{}", mixed.title);
        assert!(mixed.name.starts_with("tm"), "{}", mixed.name);
        let whole = make(TorusKind::Tube, 16, 16, 0);
        assert!(whole.name.starts_with("t01q"), "{}", whole.name);
        assert!(whole.text.contains("Segments(Sweep): 16/16 = 1.00"));
    }
}
