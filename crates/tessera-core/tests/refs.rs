//! The reference path of every instance: which line of each file placed it.

use tessera_core::{build_model_with_refs_from_text, FileResolver, MemSource};

#[test]
fn every_instance_knows_the_lines_that_lead_to_it() {
    // main: a part, then the same sub-model twice (a part and a line of comment between them)
    let text = "0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 sub.ldr\n0 STEP\n1 16 40 0 0 1 0 0 0 1 0 0 0 1 sub.ldr\n\
                0 FILE sub.ldr\n0 a comment\n1 1 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 2 20 0 0 1 0 0 0 1 0 0 0 1 a.dat\n";
    let mut resolver = FileResolver::new(MemSource::default());
    let (model, paths) = build_model_with_refs_from_text(&mut resolver, text, Default::default()).unwrap();
    assert_eq!(model.instances.len(), 5);
    assert_eq!(paths, [vec![0], vec![1, 0], vec![1, 1], vec![2, 0], vec![2, 1]]);
}
