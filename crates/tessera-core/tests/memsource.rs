//! The browser load loop, driven natively against the real library: the in-memory path must give
//! exactly what reading the folder gives.

mod common;
use tessera_core::*;
use std::path::Path;

use common::lego;

/// What the page's JavaScript does: fetch each needed file from parts/, p/, models/.
fn fetch_missing(src: &MemSource, root: &Path, names: &[String]) -> usize {
    let mut found = 0;
    for n in names {
        let hit = ["parts", "p", "models"].iter().find_map(|d| {
            let rel = format!("{d}/{n}");
            std::fs::read(root.join(&rel)).ok().map(|b| (rel, String::from_utf8_lossy(&b).into_owned()))
        });
        match hit {
            Some((rel, text)) => {
                src.add(&rel, &text);
                found += 1;
            }
            None => src.mark_absent(n),
        }
    }
    found
}

fn stats(g: &PartGeometry) -> (usize, usize, usize, usize, usize) {
    let n = |v: &[GeometryGroup], k: usize| v.iter().map(|x| x.positions.len() / k).sum::<usize>();
    (n(&g.faces, 9), n(&g.edges, 6), n(&g.conditional, 12), g.studs.len(), g.missing.len())
}

#[test]
fn the_load_loop_matches_the_folder_for_a_model_that_embeds_its_parts() {
    check("buildinginstructions.js/models/corvette_full.mpd");
}

#[test]
fn the_load_loop_matches_the_folder_for_a_model_that_needs_the_library() {
    check("viewer/demo/models/42110_-_land_rover_defender.mpd");
}

fn check(model_path: &str) {
    let root = common::ldraw_dir();
    let Ok(cfg) = std::fs::read_to_string(root.join("LDConfig.ldr")) else { return common::skip("the LDraw library") };
    let Ok(text) = std::fs::read_to_string(lego(model_path)) else { return common::skip(model_path) };
    let colors = parse_ldconfig(&cfg);

    let src = MemSource::new();
    let mut passes = 0;
    let (mut mem_builder, mem_model) = loop {
        passes += 1;
        assert!(passes <= 20, "the loop does not converge");
        match try_load(&src, &colors, &text) {
            Ok(done) => break done,
            Err(needed) => {
                assert!(!needed.iter().any(|n| n.starts_with("error")), "{needed:?}");
                fetch_missing(&src, &root, &needed);
            }
        }
    };
    println!("{model_path}: converged in {passes} passes with {} library files", src.len());

    // reference: the same model read straight from the folder
    let mut resolver = FileResolver::new(DirSource::new(&root));
    let model = build_model_from_text(&mut resolver, &text, Default::default()).unwrap();
    let mut dir_builder = GeometryBuilder::new(resolver, colors);
    assert_eq!(mem_model.instances.len(), model.instances.len());
    assert_eq!(mem_model.groups.len(), model.groups.len());
    assert_eq!(mem_model.step_count, model.step_count);
    for g in &model.groups {
        let a = stats(&dir_builder.build(&g.part).unwrap());
        let b = stats(&mem_builder.build(&g.part).unwrap());
        assert_eq!(a, b, "{}", g.part);
    }
}

#[test]
fn names_found_in_a_later_folder_are_not_reported_missing() {
    let src = MemSource::new();
    src.add("p/stud.dat", "3 16 0 0 0 1 0 0 0 1 0");
    // the resolver asks parts/ first, misses, then finds it in p/
    let mut r = FileResolver::new(src.clone());
    assert!(r.resolve("stud.dat").unwrap().is_some());
    assert!(src.take_needed().is_empty());
    // a name that is nowhere is reported once, then not again once marked absent
    assert!(r.resolve("nope.dat").unwrap().is_none());
    assert_eq!(src.take_needed(), vec!["nope.dat".to_string()]);
    src.mark_absent("nope.dat");
    r.clear_cache();
    assert!(r.resolve("nope.dat").unwrap().is_none());
    assert!(src.take_needed().is_empty());
}
