//! Files made to take the program down: they are refused, or walked no further than the limits.

use tessera_core::colors::ColorTable;
use tessera_core::edit::Document;
use tessera_core::geometry::GeometryBuilder;
use tessera_core::limits::{MAX_DEPTH, MAX_PARTS};
use tessera_core::memsource::MemSource;
use tessera_core::model::{build_model_from_text, BuildModelOptions};
use tessera_core::resolver::FileResolver;
use tessera_core::stock::piece_counts;

const PLACE: &str = "1 16 0 0 0 1 0 0 0 1 0 0 0 1";

/// `levels` sub-models, each placing the next one `times` times; the last one holds `leaf`.
fn nested(levels: usize, times: usize, ext: &str, leaf: &str) -> String {
    let mut text = String::new();
    for i in 0..levels {
        text += &format!("0 FILE m{i}.{ext}\n");
        text += &format!("{PLACE} m{}.{ext}\n", i + 1).repeat(times);
    }
    text + &format!("0 FILE m{levels}.{ext}\n{leaf}\n")
}

fn refused(text: &str) -> String {
    let mut resolver = FileResolver::new(MemSource::new());
    build_model_from_text(&mut resolver, text, BuildModelOptions::default()).expect_err("accepted")
}

#[test]
fn a_few_lines_asking_for_billions_of_parts_are_refused() {
    assert!(refused(&nested(9, 10, "ldr", &format!("{PLACE} 3001.dat"))).contains("sub-models placed"));
    // few sub-models, each full of parts
    let full = format!("{PLACE} 3001.dat\n").repeat(1001);
    assert!(refused(&nested(1, 1000, "ldr", &full)).contains("parts"));
    // no part at all: the walk itself is what never ends
    assert!(refused(&nested(12, 10, "ldr", "0")).contains("large"));
}

#[test]
fn a_chain_of_sub_models_too_deep_for_the_stack_is_refused() {
    let text = nested(100_000, 1, "ldr", &format!("{PLACE} 3001.dat"));
    assert!(refused(&text).contains("deep"));
    let doc = Document::from_text(&text);
    assert!(doc.world_parts().is_empty());
    assert!(piece_counts(&doc).is_empty());
    assert!(doc.instances_of(MAX_DEPTH * 2).is_empty());
}

#[test]
fn the_walks_of_a_document_stop_at_the_limits() {
    let doc = Document::from_text(&nested(9, 10, "ldr", &format!("{PLACE} 3001.dat")));
    assert!(doc.world_parts().len() <= MAX_PARTS);
    assert!(doc.instances_of(9).len() <= MAX_PARTS);
    assert!(!piece_counts(&doc).is_empty());
}

#[test]
fn a_part_that_multiplies_its_geometry_is_refused() {
    let build = |text: &str| {
        let mut resolver = FileResolver::new(MemSource::new());
        resolver.register_local(tessera_core::parse::parse_mpd(text));
        GeometryBuilder::new(resolver, ColorTable::default()).build("m0.dat").map(|_| ())
    };
    assert!(build(&nested(9, 10, "dat", "3 16 0 0 0 1 0 0 0 1 0")).unwrap_err().contains("too much geometry"));
    assert!(build(&nested(1_000, 1, "dat", "3 16 0 0 0 1 0 0 0 1 0")).unwrap_err().contains("inside each other"));
    assert!(build(&nested(3, 10, "dat", "3 16 0 0 0 1 0 0 0 1 0")).is_ok());
}
