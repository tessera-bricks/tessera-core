//! Expanding a model into placed parts.

mod common;
use tessera_core::*;

/// Library with nothing in it: every sub-model must come from the text itself.
struct Empty;
impl Source for Empty {
    fn read(&self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
}

const I: &str = "1 0 0 0 1 0 0 0 1";

fn build(lines: &[String]) -> ModelData {
    let mut r = FileResolver::new(Empty);
    build_model_from_text(&mut r, &lines.join("\n"), Default::default()).unwrap()
}
fn b(lines: &[&str]) -> ModelData {
    build(&lines.iter().map(|s| s.replace("{I}", I)).collect::<Vec<_>>())
}

#[test]
fn dat_references_become_instances_with_world_matrices() {
    let m = b(&["0 FILE main.ldr", "1 4 10 0 0 {I} 3001.dat", "1 1 0 5 0 {I} 3001.dat"]);
    let got: Vec<_> = m.instances.iter().map(|i| (i.part.as_str(), i.color)).collect();
    assert_eq!(got, [("3001.dat", 4), ("3001.dat", 1)]);
    assert_eq!(m.instances[0].matrix, [1., 0., 0., 10., 0., 1., 0., 0., 0., 0., 1., 0.]);
    assert_eq!(m.groups.len(), 2); // different colours -> different groups
}

#[test]
fn sub_models_compose_transforms_and_inherit_colours() {
    let m = b(&[
        "0 FILE main.ldr",
        "1 4 100 0 0 {I} sub.ldr",
        "1 2 0 0 0 {I} sub.ldr",
        "0 FILE sub.ldr",
        "1 16 0 7 0 {I} 3001.dat",
        "1 1 0 8 0 {I} 3002.dat",
    ]);
    let got: Vec<_> = m.instances.iter().map(|i| (i.part.as_str(), i.color, i.matrix[3], i.matrix[7])).collect();
    assert_eq!(
        got,
        [("3001.dat", 4, 100., 7.), ("3002.dat", 1, 100., 8.), ("3001.dat", 2, 0., 7.), ("3002.dat", 1, 0., 8.)]
    );
}

#[test]
fn keeps_16_at_the_root() {
    assert_eq!(b(&["0 FILE a.ldr", "1 16 0 0 0 {I} 3001.dat"]).instances[0].color, 16);
}

#[test]
fn steps_are_dense_and_counted_inside_sub_models() {
    let m = b(&[
        "0 FILE main.ldr",
        "1 4 0 0 0 {I} a.dat",
        "0 STEP",
        "0 STEP", // empty step: dropped
        "1 4 0 0 0 {I} sub.ldr",
        "0 STEP",
        "1 4 0 0 0 {I} b.dat",
        "0 STEP",
        "0 FILE sub.ldr",
        "1 4 0 0 0 {I} c.dat",
        "0 STEP",
        "1 4 0 0 0 {I} d.dat",
    ]);
    let got: Vec<_> = m.instances.iter().map(|i| (i.part.as_str(), i.step)).collect();
    assert_eq!(got, [("a.dat", 1), ("c.dat", 2), ("d.dat", 3), ("b.dat", 4)]);
    assert_eq!(m.step_count, 4);
}

#[test]
fn group_visibility_is_a_prefix() {
    let m = b(&[
        "0 FILE main.ldr",
        "1 4 1 0 0 {I} p.dat",
        "0 STEP",
        "1 4 2 0 0 {I} p.dat",
        "1 4 3 0 0 {I} p.dat",
        "0 STEP",
        "1 4 4 0 0 {I} p.dat",
    ]);
    assert_eq!(m.groups.len(), 1);
    let g = &m.groups[0];
    assert_eq!(g.steps, [1, 2, 2, 3]);
    assert_eq!((0..4).map(|s| g.count_up_to_step(s)).collect::<Vec<_>>(), [0, 1, 3, 4]);
    assert_eq!(g.matrices.len(), 64);
}

#[test]
fn matrices_are_column_major() {
    let m = b(&["0 FILE a.ldr", "1 4 10 20 30 1 2 3 4 5 6 7 8 9 p.dat"]);
    assert_eq!(m.groups[0].matrices, [1., 4., 7., 0., 2., 5., 8., 0., 3., 6., 9., 0., 10., 20., 30., 1.]);
}

#[test]
fn mirrored_instances_get_their_own_group() {
    let m = b(&["0 FILE a.ldr", "1 4 0 0 0 {I} p.dat", "1 4 0 0 0 -1 0 0 0 1 0 0 0 1 p.dat"]);
    let mut g: Vec<_> = m.groups.iter().map(|g| g.mirrored).collect();
    g.sort();
    assert_eq!(g, [false, true]);
    assert_eq!(m.instances.iter().map(|i| i.mirrored).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn reports_missing_sub_models_and_survives_cycles() {
    let m = b(&[
        "0 FILE a.ldr",
        "1 4 0 0 0 {I} gone.ldr",
        "1 4 0 0 0 {I} b.ldr",
        "0 FILE b.ldr",
        "1 4 0 0 0 {I} a.ldr",
        "1 4 0 0 0 {I} p.dat",
    ]);
    assert_eq!(m.missing, ["gone.ldr"]);
    assert_eq!(m.instances.len(), 1);
}

#[test]
fn rejects_missing_main_and_empty_text_yields_nothing() {
    let mut r = FileResolver::new(Empty);
    assert!(build_model(&mut r, "nope.ldr", Default::default()).unwrap_err().contains("Model not found"));
    assert!(build_model_from_text(&mut r, "", Default::default()).unwrap().instances.is_empty());
}

#[test]
fn submodel_tree_counts_parts_per_placement() {
    let m = b(&[
        "0 FILE main.ldr",
        "1 4 0 0 0 {I} door.ldr",
        "1 4 5 0 0 {I} door.ldr",
        "1 4 0 0 0 {I} x.dat",
        "0 FILE door.ldr",
        "1 4 0 0 0 {I} y.dat",
        "1 4 0 0 0 {I} z.dat",
    ]);
    assert_eq!(m.nodes.len(), 3); // main + two placements of door
    assert_eq!(m.nodes.iter().map(|n| n.parts).collect::<Vec<_>>(), [5, 2, 2]);
    assert_eq!(m.nodes[1].parent, Some(0));
}

use common::lego;

#[test]
fn real_corvette_expands_into_parts_only() {
    let Ok(text) = std::fs::read_to_string(lego("buildinginstructions.js/models/corvette_full.mpd")) else { return common::skip("corvette_full.mpd") };
    let mut r = FileResolver::new(Empty);
    let m = build_model_from_text(&mut r, &text, Default::default()).unwrap();
    assert!(m.instances.len() > 100);
    assert!(m.instances.iter().all(|i| i.part.ends_with(".dat")));
    assert_eq!(m.groups.iter().map(|g| g.ids.len()).sum::<usize>(), m.instances.len());
    assert!(m.step_count > 1);
    assert_eq!(m.instances.last().unwrap().step, m.step_count);
    println!("corvette: {} instances, {} groups, {} steps, missing: {:?}", m.instances.len(), m.groups.len(), m.step_count, m.missing);
}

#[test]
fn real_pyramid_instancing_pays_off() {
    let Ok(text) = std::fs::read_to_string(lego("buildinginstructions.js/models/pyramid40.ldr")) else { return common::skip("pyramid40.ldr") };
    let mut r = FileResolver::new(Empty);
    let t = std::time::Instant::now();
    let m = build_model_from_text(&mut r, &text, Default::default()).unwrap();
    assert!(m.instances.len() > 20000);
    assert!(m.groups.len() < m.instances.len() / 10);
    println!("pyramid40: {} instances, {} groups, {} steps, {:?}", m.instances.len(), m.groups.len(), m.step_count, t.elapsed());
}

// ------------------------------------------------------------------ the sub-model tree

const TREE: &str = "0 FILE main.ldr
1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr
1 1 100 0 0 1 0 0 0 1 0 0 0 1 b.ldr
1 2 0 -50 0 1 0 0 0 1 0 0 0 1 loose.dat
0 FILE a.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 inner.ldr
1 16 20 0 0 1 0 0 0 1 0 0 0 1 loose.dat
0 FILE inner.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 loose.dat
0 FILE b.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 loose.dat
0 FILE loose.dat
0 BFC CERTIFY CCW
3 16 0 0 0 20 0 0 0 0 20
";

fn tree_model() -> ModelData {
    struct Empty;
    impl Source for Empty {
        fn read(&self, _: &str) -> Result<Option<String>, String> {
            Ok(None)
        }
    }
    let mut r = FileResolver::new(Empty);
    build_model_from_text(&mut r, TREE, Default::default()).unwrap()
}

#[test]
fn a_node_owns_its_parts_and_those_of_the_sub_models_inside_it() {
    let m = tree_model();
    assert_eq!(m.instances.len(), 4, "two in a (one inside inner), one in b, one loose");
    let a = m.nodes.iter().find(|n| n.name.contains("a.ldr")).unwrap().id;
    let b = m.nodes.iter().find(|n| n.name.contains("b.ldr")).unwrap().id;
    // a.ldr holds a part and inner.ldr, which holds a part
    assert_eq!(m.subtree_instances(a).len(), 2);
    assert_eq!(m.subtree(a).len(), 2, "a and inner");
    assert_eq!(m.subtree_instances(b).len(), 1);
    // the main file owns everything
    assert_eq!(m.subtree_instances(0).len(), 4);
    assert_eq!(m.subtree(0).len(), m.nodes.len());
}

#[test]
fn splitting_keeps_ids_and_the_tree_and_recolours_the_chosen_half() {
    let m = tree_model();
    let a = m.nodes.iter().find(|n| n.name.contains("a.ldr")).unwrap().id;
    let ids = m.subtree_instances(a);
    let (rest, chosen) = m.split(&ids, Some(0x2FF_B300));
    assert_eq!(rest.instances.len() + chosen.instances.len(), m.instances.len());
    assert!(chosen.instances.iter().all(|i| i.color == 0x2FF_B300 && ids.contains(&i.id)));
    assert!(rest.instances.iter().all(|i| !ids.contains(&i.id)));
    // colours of the other half are untouched
    let before: Vec<i32> = m.instances.iter().filter(|i| !ids.contains(&i.id)).map(|i| i.color).collect();
    assert_eq!(rest.instances.iter().map(|i| i.color).collect::<Vec<_>>(), before);
    // groups follow the instances, the tree and the step count are carried over
    assert_eq!(chosen.groups.iter().map(|g| g.ids.len()).sum::<usize>(), chosen.instances.len());
    assert_eq!((chosen.nodes.len(), chosen.step_count), (m.nodes.len(), m.step_count));
    // no recolour: colours kept
    let (_, same) = m.split(&ids, None);
    let original: Vec<i32> = m.instances.iter().filter(|i| ids.contains(&i.id)).map(|i| i.color).collect();
    assert_eq!(same.instances.iter().map(|i| i.color).collect::<Vec<_>>(), original);
}

// ------------------------------------------------------------------ picking

fn tree_for_picking() -> (ModelData, GeometryBuilder<Empty>) {
    // Two triangles side by side: one in sub-model a.ldr (inside inner.ldr), one loose in the main file.
    let text = "0 FILE main.ldr
1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr
1 4 100 0 0 1 0 0 0 1 0 0 0 1 tri.dat
0 FILE a.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 inner.ldr
0 FILE inner.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat
0 FILE tri.dat
0 BFC CERTIFY CCW
3 16 0 0 0 20 0 0 0 0 20
";
    let mut r = FileResolver::new(Empty);
    let model = build_model_from_text(&mut r, text, Default::default()).unwrap();
    (model, GeometryBuilder::new(r, Default::default()))
}

#[test]
fn a_ray_picks_the_triangle_it_crosses_and_not_the_box_around_it() {
    let (model, mut b) = tree_for_picking();
    let index = PickIndex::build(&mut b, &model);
    // Straight down onto the first triangle (at the origin) and the second one (x = 100).
    let (id0, t) = index.pick(&mut b, [5.0, -50.0, 5.0], [0.0, 1.0, 0.0], None).unwrap();
    assert_eq!(t, 50.0);
    let (id1, _) = index.pick(&mut b, [105.0, -50.0, 5.0], [0.0, 1.0, 0.0], None).unwrap();
    assert_ne!(id0, id1);
    // Inside the first triangle's box but outside the triangle: nothing.
    assert!(index.pick(&mut b, [15.0, -50.0, 15.0], [0.0, 1.0, 0.0], None).is_none());
    // Far from everything.
    assert!(index.pick(&mut b, [500.0, -50.0, 5.0], [0.0, 1.0, 0.0], None).is_none());
}

#[test]
fn only_parts_already_built_can_be_picked() {
    let text = "0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat\n0 STEP\n1 4 0 -30 0 1 0 0 0 1 0 0 0 1 tri.dat\n0 FILE tri.dat\n3 16 0 0 0 20 0 0 0 0 20\n";
    let mut r = FileResolver::new(Empty);
    let model = build_model_from_text(&mut r, text, Default::default()).unwrap();
    let mut b = GeometryBuilder::new(r, Default::default());
    let index = PickIndex::build(&mut b, &model);
    // From above (y negative is up): the second triangle (y = -30, step 2) is in front.
    let ray = ([5.0, -100.0, 5.0], [0.0, 1.0, 0.0]);
    let (front, _) = index.pick(&mut b, ray.0, ray.1, None).unwrap();
    let (behind, _) = index.pick(&mut b, ray.0, ray.1, Some(1)).unwrap();
    assert_ne!(front, behind, "at step 1 the second part is not there");
}

#[test]
fn a_click_selects_the_sub_model_then_goes_up_then_clears() {
    let (model, mut b) = tree_for_picking();
    let index = PickIndex::build(&mut b, &model);
    let hit = index.pick(&mut b, [5.0, -50.0, 5.0], [0.0, 1.0, 0.0], None).map(|h| h.0);
    let inner = model.nodes.iter().find(|n| n.name.contains("inner")).unwrap().id;
    let a = model.nodes.iter().find(|n| n.name.contains("a.ldr")).unwrap().id;
    // First click: the sub-model the part sits in.
    let first = model.select_for_click(hit, None);
    assert_eq!(first, Some(Selection::Node(inner)));
    // Same spot again: one level up, then nothing left = no selection.
    let second = model.select_for_click(hit, first);
    assert_eq!(second, Some(Selection::Node(a)));
    assert_eq!(model.select_for_click(hit, second), None);
    // A click elsewhere than the selection selects what it hits.
    assert_eq!(model.select_for_click(hit, Some(Selection::Node(9999))), Some(Selection::Node(inner)));
    // A miss clears.
    assert_eq!(model.select_for_click(None, first), None);
    // A part placed straight in the main file has no sub-model: it is selected itself, and a second
    // click on it clears.
    let loose = index.pick(&mut b, [105.0, -50.0, 5.0], [0.0, 1.0, 0.0], None).map(|h| h.0).unwrap();
    let part = model.select_for_click(Some(loose), None);
    assert_eq!(part, Some(Selection::Part(loose)));
    assert_eq!(model.select_for_click(Some(loose), part), None);
    assert_eq!(model.selection_instances(Selection::Part(loose)), vec![loose]);
    assert_eq!(model.selection_instances(Selection::Node(a)).len(), 1);
}

#[test]
fn a_sub_model_holding_the_whole_model_is_not_a_useful_selection() {
    // main.ldr places one assembly (whole.ldr) that holds everything: clicking a part in it selects
    // the part, or the finer assembly it is in.
    let text = "0 FILE main.ldr
1 4 0 0 0 1 0 0 0 1 0 0 0 1 whole.ldr
0 FILE whole.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat
1 16 100 0 0 1 0 0 0 1 0 0 0 1 pair.ldr
0 FILE pair.ldr
1 16 0 0 0 1 0 0 0 1 0 0 0 1 tri.dat
1 16 0 0 100 1 0 0 0 1 0 0 0 1 tri.dat
0 FILE tri.dat
3 16 0 0 0 20 0 0 0 0 20
";
    let mut r = FileResolver::new(Empty);
    let model = build_model_from_text(&mut r, text, Default::default()).unwrap();
    let alone = model.instances.iter().find(|i| model.nodes[i.node].name.contains("whole")).unwrap().id;
    let in_pair = model.instances.iter().find(|i| model.nodes[i.node].name.contains("pair")).unwrap().id;
    let pair = model.instances.iter().find(|i| i.id == in_pair).unwrap().node;
    assert_eq!(model.select_for_click(Some(alone), None), Some(Selection::Part(alone)), "whole.ldr holds everything: select the part");
    assert_eq!(model.select_for_click(Some(in_pair), None), Some(Selection::Node(pair)));
    // Going up from the pair: whole.ldr is skipped, so the selection clears.
    assert_eq!(model.select_for_click(Some(in_pair), Some(Selection::Node(pair))), None);
}

#[test]
fn a_primitive_placed_by_the_model_is_drawn_but_not_counted() {
    let lib = MemSource::new();
    lib.add("parts/3001.dat", "0 Brick 2 x 4\n");
    lib.add("p/4-4cyli.dat", "0 Cylinder 1.0\n");
    lib.add("parts/both.dat", "0 A part\n");
    lib.add("p/both.dat", "0 A primitive of the same name\n");
    // A rope, as LDCad writes one: a sub-model made of cylinder segments.
    let text = "0 FILE main.ldr\n\
        1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n\
        1 4 0 0 0 1 0 0 0 1 0 0 0 1 both.dat\n\
        1 4 0 0 0 1 0 0 0 1 0 0 0 1 mine.dat\n\
        1 0 0 0 0 1 0 0 0 1 0 0 0 1 rope.ldr\n\
        0 FILE rope.ldr\n\
        1 16 0 0 0 1 0 0 0 1 0 0 0 1 4-4cyli.dat\n\
        1 16 0 8 0 1 0 0 0 1 0 0 0 1 4-4CYLI.DAT\n\
        0 FILE mine.dat\n\
        3 16 0 0 0 20 0 0 0 0 20\n";
    let m = build_model_from_text(&mut FileResolver::new(lib), text, Default::default()).unwrap();
    assert_eq!(m.instances.len(), 5, "everything is still drawn");
    assert_eq!(m.piece_count(), 3, "the brick, the part also found in p/ and the model's own part");
    assert_eq!(bom_total(&bom(&m)), 3);
    let rope = m.nodes.iter().find(|n| n.name == "rope.ldr").unwrap().id;
    assert_eq!((m.node_pieces(rope), m.node_pieces(0)), (0, 3));
}
