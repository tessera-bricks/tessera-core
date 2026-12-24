//! The file resolver and the geometry builder.

mod common;
use tessera_core::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const TRI: &str = "3 16 0 0 0 1 0 0 0 1 0";

/// In-memory library that records every read.
#[derive(Clone, Default)]
struct Mem {
    files: Rc<RefCell<HashMap<String, String>>>,
    failing: Rc<RefCell<Vec<String>>>,
    calls: Rc<RefCell<Vec<String>>>,
}

impl Mem {
    fn with(files: &[(&str, &str)]) -> Mem {
        let m = Mem::default();
        for (k, v) in files {
            m.files.borrow_mut().insert(k.to_string(), v.to_string());
        }
        m
    }
}

impl Source for Mem {
    fn read(&self, rel: &str) -> Result<Option<String>, String> {
        self.calls.borrow_mut().push(rel.to_string());
        if self.failing.borrow().iter().any(|f| f == rel) {
            return Err(format!("HTTP 500 for {rel}"));
        }
        Ok(self.files.borrow().get(rel).cloned())
    }
}

// ---- resolver ----

#[test]
fn probes_parts_p_models_in_order() {
    let m = Mem::with(&[("p/stud.dat", TRI)]);
    let mut r = FileResolver::new(m.clone());
    let f = r.resolve("STUD.DAT").unwrap().unwrap();
    assert_eq!((f.name.as_str(), f.commands.len()), ("stud.dat", 1));
    assert_eq!(*m.calls.borrow(), ["parts/stud.dat", "p/stud.dat"]);
}

#[test]
fn backslash_subfolders_map_to_paths() {
    let mut r = FileResolver::new(Mem::with(&[("parts/s/3001s01.dat", TRI)]));
    assert!(r.resolve("s\\3001s01.dat").unwrap().is_some());
}

#[test]
fn caches_hits_and_misses() {
    let m = Mem::with(&[("parts/a.dat", TRI)]);
    let mut r = FileResolver::new(m.clone());
    r.resolve("a.dat").unwrap();
    r.resolve("A.DAT").unwrap();
    assert_eq!(m.calls.borrow().len(), 1);

    assert!(r.resolve("missing.dat").unwrap().is_none());
    let n = m.calls.borrow().len();
    assert!(r.resolve("missing.dat").unwrap().is_none());
    assert_eq!(m.calls.borrow().len(), n); // miss cached
}

#[test]
fn local_sections_win_and_need_no_read() {
    let m = Mem::with(&[("parts/sub.ldr", TRI)]);
    let mut r = FileResolver::new(m.clone());
    r.register_local(vec![LDrawFile { name: "Sub.ldr".into(), commands: vec![] }]);
    assert_eq!(r.resolve("sub.ldr").unwrap().unwrap().commands.len(), 0);
    assert!(m.calls.borrow().is_empty());
}

#[test]
fn errors_are_reported_and_not_cached() {
    let m = Mem::with(&[("parts/b.dat", TRI)]);
    m.failing.borrow_mut().push("parts/b.dat".into());
    let mut r = FileResolver::new(m.clone());
    assert!(r.resolve("b.dat").unwrap_err().contains("HTTP 500"));
    m.failing.borrow_mut().clear();
    assert!(r.resolve("b.dat").unwrap().is_some()); // retried
}

#[test]
fn honours_custom_search_paths() {
    let m = Mem::with(&[("unofficial/parts/u.dat", TRI)]);
    let mut r = FileResolver::with_search_paths(m, vec!["parts".into(), "unofficial/parts".into()]);
    assert!(r.resolve("u.dat").unwrap().is_some());
}

// ---- geometry ----

fn red() -> ColorTable {
    parse_ldconfig("0 !COLOUR Red CODE 4 VALUE #B40000 EDGE #333333")
}

fn builder(mpd: &str) -> (GeometryBuilder<Mem>, Mem) {
    let m = Mem::default();
    let mut r = FileResolver::new(m.clone());
    r.register_local(parse_mpd(mpd));
    (GeometryBuilder::new(r, red()), m)
}

fn only(g: &[GeometryGroup]) -> &[f32] {
    assert_eq!(g.len(), 1, "{g:?}");
    &g[0].positions
}

#[test]
fn splits_a_quad_into_two_triangles() {
    let (mut b, _) = builder("0 FILE q.dat\n0 BFC CERTIFY CCW\n4 16 0 0 0 1 0 0 1 1 0 0 1 0");
    let geo = b.build("q.dat").unwrap();
    assert_eq!(only(&geo.faces), [0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 0., 0., 1., 1., 0., 0., 1., 0.]);
}

#[test]
fn reverses_winding_for_bfc_cw() {
    let (mut b, _) = builder("0 FILE t.dat\n0 BFC CERTIFY CW\n3 16 0 0 0 1 0 0 0 1 0");
    assert_eq!(only(&b.build("t.dat").unwrap().faces), [0., 0., 0., 0., 1., 0., 1., 0., 0.]);
}

#[test]
fn uncertified_is_double_sided() {
    let (mut b, _) = builder("0 FILE t.dat\n3 16 0 0 0 1 0 0 0 1 0");
    assert!(b.build("t.dat").unwrap().faces[0].double_sided);
    let (mut c, _) = builder("0 FILE t.dat\n0 BFC CERTIFY CCW\n3 16 0 0 0 1 0 0 0 1 0");
    assert!(!c.build("t.dat").unwrap().faces[0].double_sided);
}

#[test]
fn applies_nested_transforms() {
    let (mut b, _) = builder(
        "0 FILE root.dat\n1 16 10 0 0 1 0 0 0 1 0 0 0 1 mid.dat\n0 FILE mid.dat\n1 16 0 20 0 1 0 0 0 1 0 0 0 1 leaf.dat\n0 FILE leaf.dat\n0 BFC CERTIFY CCW\n3 16 0 0 0 1 0 0 0 1 0",
    );
    assert_eq!(only(&b.build("root.dat").unwrap().faces), [10., 20., 0., 11., 20., 0., 10., 21., 0.]);
}

#[test]
fn flips_winding_for_mirrored_matrices_and_invertnext() {
    let leaf = "0 FILE leaf.dat\n0 BFC CERTIFY CCW\n3 16 0 0 0 1 0 0 0 1 0";
    let (mut m, _) = builder(&format!("0 FILE r.dat\n1 16 0 0 0 -1 0 0 0 1 0 0 0 1 leaf.dat\n{leaf}"));
    assert_eq!(only(&m.build("r.dat").unwrap().faces), [0., 0., 0., 0., 1., 0., -1., 0., 0.]);
    let (mut i, _) = builder(&format!(
        "0 FILE r.dat\n0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 leaf.dat\n{leaf}"
    ));
    assert_eq!(only(&i.build("r.dat").unwrap().faces), [0., 0., 0., 0., 1., 0., 1., 0., 0.]);
}

#[test]
fn maps_colours_16_24_and_fixed() {
    let (mut b, _) = builder(
        "0 FILE root.dat\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 leaf.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 leaf.dat\n0 FILE leaf.dat\n0 BFC CERTIFY CCW\n3 16 0 0 0 1 0 0 0 1 0\n3 1 0 0 0 1 0 0 0 1 0\n2 24 0 0 0 1 0 0",
    );
    let geo = b.build("root.dat").unwrap();
    let mut faces: Vec<_> = geo.faces.iter().map(|g| g.color).collect();
    faces.sort();
    assert_eq!(faces, [1, 4, 16]);
    let mut edges: Vec<_> = geo.edges.iter().map(|g| g.color).collect();
    edges.sort();
    assert_eq!(edges, [24, 0x233_3333]); // red's edge is a direct colour; the 16 instance stays 24
}

#[test]
fn reports_missing_and_flattens_each_file_once() {
    let (mut b, m) = builder(
        "0 FILE root.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat\n1 16 1 0 0 1 0 0 0 1 0 0 0 1 leaf.dat\n1 16 2 0 0 1 0 0 0 1 0 0 0 1 leaf.dat\n0 FILE leaf.dat\n3 16 0 0 0 1 0 0 0 1 0",
    );
    let geo = b.build("root.dat").unwrap();
    assert_eq!(geo.missing, ["gone.dat"]);
    assert_eq!(geo.faces[0].positions.len(), 18);
    // leaf.dat is a local section: it never reaches the library
    assert!(!m.calls.borrow().iter().any(|c| c.ends_with("leaf.dat")));
}

#[test]
fn survives_reference_cycles() {
    let (mut b, _) = builder(
        "0 FILE a.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 b.dat\n0 FILE b.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n3 16 0 0 0 1 0 0 0 1 0",
    );
    assert_eq!(b.build("a.dat").unwrap().faces[0].positions.len(), 9);
}

#[test]
fn conditional_lines_are_transformed_and_recoloured() {
    let (mut b, _) = builder(
        "0 FILE root.dat\n1 4 10 20 30 1 0 0 0 1 0 0 0 1 leaf.dat\n0 FILE leaf.dat\n5 24 0 0 0 1 0 0 0 1 0 1 1 0",
    );
    let geo = b.build("root.dat").unwrap();
    assert_eq!(geo.conditional.len(), 1);
    assert_eq!(geo.conditional[0].positions, [10., 20., 30., 11., 20., 30., 10., 21., 30., 11., 21., 30.]);
    assert_eq!(geo.conditional[0].color, 0x233_3333);
    assert!(geo.edges.is_empty() && geo.faces.is_empty());
}

#[test]
fn conditional_lines_mirror_all_four_points() {
    let (mut b, _) = builder(
        "0 FILE root.dat\n1 16 0 0 0 -1 0 0 0 1 0 0 0 1 leaf.dat\n0 FILE leaf.dat\n5 24 1 0 0 2 0 0 1 1 0 2 1 0",
    );
    let g = &b.build("root.dat").unwrap().conditional[0];
    assert_eq!(g.color, 24);
    // -0.0 == 0.0 in f32 comparison
    assert_eq!(g.positions, [-1., 0., 0., -2., 0., 0., -1., 1., 0., -2., 1., 0.]);
}

// ---- real library (skipped when absent) ----

fn real() -> Option<GeometryBuilder<DirSource>> {
    let root = common::ldraw_dir();
    let cfg = std::fs::read_to_string(root.join("LDConfig.ldr")).ok()?;
    root.join("parts/3001.dat").exists().then(|| {
        GeometryBuilder::new(FileResolver::new(DirSource::new(root)), parse_ldconfig(&cfg))
    })
}

#[test]
fn real_3001_is_a_2x4_brick_with_studs() {
    let Some(mut b) = real() else { return common::skip("the LDraw library") };
    let geo = b.build("3001.dat").unwrap();
    assert!(geo.missing.is_empty(), "{:?}", geo.missing);
    assert!(!geo.faces.is_empty() && !geo.edges.is_empty());

    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for g in &geo.faces {
        for (i, v) in g.positions.iter().enumerate() {
            lo[i % 3] = lo[i % 3].min(*v);
            hi[i % 3] = hi[i % 3].max(*v);
        }
    }
    // LDU, Y down: the body spans y 0..24, studs stick out to y = -4
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(near(lo[0], -40.) && near(hi[0], 40.), "{lo:?} {hi:?}");
    assert!(near(lo[2], -20.) && near(hi[2], 20.));
    assert!(near(lo[1], -4.) && near(hi[1], 24.));
}

#[test]
fn real_3001_has_conditional_lines() {
    let Some(mut b) = real() else { return common::skip("the LDraw library") };
    let geo = b.build("3001.dat").unwrap();
    let segs: usize = geo.conditional.iter().map(|g| g.positions.len() / 12).sum();
    assert!(segs > 0);
    assert!(geo.conditional.iter().all(|g| g.positions.len() % 12 == 0));
}

/// Triangle, edge and conditional-line counts of a few parts, and the sum of their coordinates: the
/// reference values. A change here is either a change of
/// the flattening or an update of these parts in the library.
#[test]
fn real_parts_keep_their_flattened_geometry() {
    let Some(mut b) = real() else { return common::skip("the LDraw library") };
    let expected = [
        ("3001.dat", [700, 472, 224], [13128.0, 4976.0, 6784.0]),
        ("3005.dat", [76, 56, 16], [840.0, 496.0, -64.0]),
        ("3062b.dat", [384, 160, 96], [8256.0, 2752.0, 1856.0]),
        ("32556b.dat", [1224, 416, 532], [7203.1, 480.0, 8480.0]),
    ];
    for (part, counts, sums) in expected {
        let g = b.build(part).unwrap();
        assert!(g.missing.is_empty(), "{part}: {:?}", g.missing);
        // faces, edges and conditional lines, with the number of floats each element takes
        for ((groups, size), (count, sum)) in [(&g.faces, 9), (&g.edges, 6), (&g.conditional, 12)].into_iter().zip(counts.into_iter().zip(sums)) {
            let values = || groups.iter().flat_map(|g| &g.positions);
            assert_eq!(values().count() / size, count, "{part}");
            let got: f64 = values().map(|&v| f64::from(v)).sum();
            assert!((got - sum).abs() < 0.1, "{part}: sum {got} vs {sum}");
        }
    }
}

#[test]
fn smooth_normals_match_the_reference_values() {
    use tessera_core::normals::compute_smooth_normals;
    let o: serde_json::Value = serde_json::from_str(include_str!("normals_reference.json")).unwrap();
    let floats = |k: &str| o[k].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect::<Vec<f32>>();
    let (positions, want) = (floats("positions"), floats("normals"));
    let got = compute_smooth_normals(&positions, 35.0);
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert!((g - w).abs() < 1e-6, "component {i}: got {g}, expected {w}");
    }
    // A flat triangle keeps its normal; unit length everywhere.
    assert!(got.chunks(3).all(|n| ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-5));
}

/// Slow: every part of the library is built. `cargo test --release --test geometry -- --ignored --nocapture`
#[test]
#[ignore]
fn every_part_of_the_library_builds_finite_geometry() {
    let dir = common::ldraw_dir();
    let Ok(files) = std::fs::read_dir(dir.join("parts")) else { return common::skip("the LDraw library") };
    let names: Vec<String> = files.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".dat")).collect();
    let mut builder = GeometryBuilder::new(FileResolver::new(DirSource::new(dir)), Default::default());
    let start = std::time::Instant::now();
    let (mut triangles, mut broken, mut incomplete) = (0, Vec::new(), Vec::new());
    for name in &names {
        let g = builder.build(name).unwrap();
        let groups = g.faces.iter().chain(&g.edges).chain(&g.conditional);
        if groups.clone().any(|g| g.positions.iter().chain(&g.uvs).any(|v| !v.is_finite())) {
            broken.push(name);
        }
        if g.faces.iter().any(|g| g.texture.is_some() && g.uvs.len() * 3 != g.positions.len() * 2) {
            broken.push(name);
        }
        if !g.missing.is_empty() {
            incomplete.push((name, g.missing.clone()));
        }
        triangles += g.faces.iter().map(|g| g.positions.len() / 9).sum::<usize>();
    }
    println!("{} parts, {triangles} triangles, {:.1?}; {} with missing files: {:?}", names.len(), start.elapsed(), incomplete.len(), incomplete.iter().take(5).collect::<Vec<_>>());
    assert!(broken.is_empty(), "{broken:?}");
}
