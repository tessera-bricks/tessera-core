mod common;
use tessera_core::edit::*;
use tessera_core::math::IDENTITY;
use tessera_core::*;

const MODEL: &str = "0 Two bricks\n0 Name: t.ldr\n0 Author: me\n1 4 0 -24 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 STEP\n1 1 40 -48 -20 0 0 1 0 1 0 -1 0 0 3001.dat\n";

#[test]
fn text_round_trips_exactly_and_only_placements_are_editable() {
    let d = Document::from_text(MODEL);
    assert_eq!(d.to_text(), MODEL);
    assert_eq!(d.len(), 2);
    let second = d.parts().nth(1).unwrap();
    assert_eq!((second.color, second.part.as_str(), second.matrix[3], second.matrix[11]), (1, "3001.dat", 40.0, -20.0));
}

#[test]
fn mpd_sections_after_the_first_are_left_alone() {
    let t = "0 FILE a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE b.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3002.dat\n";
    let d = Document::from_text(t);
    assert_eq!(d.len(), 1);
    assert_eq!(d.to_text(), t);
}

#[test]
fn add_goes_after_the_last_part_and_remove_set_work() {
    let mut d = Document::from_text(MODEL);
    let id = d.add("3020.dat", 2, translated(&IDENTITY, 10.5, -8.0, 0.0));
    let lines: Vec<_> = d.to_text().lines().map(String::from).collect();
    assert_eq!(lines.last().unwrap(), "1 2 10.5 -8 0 1 0 0 0 1 0 0 0 1 3020.dat");
    assert!(d.set_color(id, 7) && d.set_matrix(id, IDENTITY));
    assert_eq!(d.get(id).unwrap().color, 7);
    assert!(d.remove(id) && !d.remove(id));
    assert_eq!(d.to_text(), MODEL);
}

#[test]
fn undo_redo_restore_ids_and_a_new_edit_clears_redo() {
    let mut e = Editor::new(Document::from_text(MODEL));
    let id = e.edit(|d| d.add("3020.dat", 2, IDENTITY));
    e.edit(|d| d.remove(id));
    assert_eq!(e.doc.len(), 2);
    assert!(e.undo());
    assert_eq!(e.doc.get(id).map(|p| p.id), Some(id));
    assert!(e.undo() && e.doc.to_text() == MODEL && !e.undo());
    assert!(e.redo() && e.doc.len() == 3);
    e.edit(|d| d.set_color(id, 9));
    assert!(!e.can_redo());
}

#[test]
fn stud_primitive_names_are_classified() {
    use StudKind::*;
    for (n, k) in [("stud.dat", Some(Top)), ("stud2.dat", Some(Top)), ("stud6.dat", Some(Top)), ("stud3.dat", Some(Tube)), ("stud4.dat", Some(Tube)), ("stud4a.dat", Some(Tube)), ("stud12.dat", Some(Tube)), ("studa.dat", None), ("4-4cyli.dat", None), ("48/stud.dat", Some(Top))] {
        assert_eq!(stud_kind(n), k, "{n}");
    }
}

#[test]
fn snapping_and_rotation_basics() {
    assert_eq!(snap_delta(13.0, 20.0), 20.0);
    assert_eq!(snap_delta(-9.0, 20.0), 0.0);
    let r = (0..4).fold(IDENTITY, |m, _| tessera_core::math::mul(&rot_y_quarters(1), &m));
    assert_eq!(r, IDENTITY);
}

#[test]
fn rays() {
    let hit = ray_aabb([0., -100., 0.], [0., 1., 0.], [-10., -24., -10.], [10., 0., 10.]);
    assert_eq!(hit, Some(76.0));
    assert!(ray_aabb([50., -100., 0.], [0., 1., 0.], [-10., -24., -10.], [10., 0., 10.]).is_none());
    assert_eq!(ray_plane_y([0., -100., 0.], [1., 1., 0.], 0.0), Some([100., 0., 0.]));
    assert!(ray_plane_y([0., -100., 0.], [1., -1., 0.], 0.0).is_none());
}

fn box_at(top: f64, bottom: f64, x: f64) -> Aabb {
    Aabb { min: [x - 20., top, -20.], max: [x + 20., bottom, 20.], top }
}

#[test]
fn parts_fall_to_the_ground_or_onto_the_highest_support() {
    let moving = box_at(-100., -76., 0.); // 24 tall, floating
    assert_eq!(rest_dy(&moving, &[]), 76.0); // bottom -76 -> 0
    let low = box_at(-24., 0., 0.);
    let high = box_at(-48., -24., 0.);
    assert_eq!(rest_dy(&moving, &[low, high]), -48.0 - -76.0); // lands on the highest top
    let aside = box_at(-24., 0., 100.); // not under it
    assert_eq!(rest_dy(&moving, &[aside]), 76.0);
}

#[test]
fn a_part_cannot_jump_onto_a_ceiling() {
    let moving = box_at(-24., 0., 0.); // on the ground
    let ceiling = box_at(-400., -376., 0.); // floating far above it
    assert_eq!(rest_dy(&moving, &[ceiling]), 0.0);
    let stack = box_at(-72., 0., 0.); // a stack from the ground up, within MAX_CLIMB of its bottom
    assert_eq!(rest_dy(&moving, &[stack]), -72.0);
    let tall = box_at(-96., 0., 0.); // one brick too high to step onto
    assert_eq!(rest_dy(&moving, &[tall]), 0.0);
}

#[test]
fn parts_above_are_not_floors() {
    // A brick resting on the ground carries two more: asking it to settle again must not move it.
    let low = box_at(-24., 0., 0.);
    let (mid, high) = (box_at(-48., -24., 0.), box_at(-72., -48., 0.));
    assert_eq!(rest_dy(&low, &[mid, high]), 0.0);
    // the middle one rests on `low`, and carries `high`
    assert_eq!(rest_dy(&mid, &[low, high]), 0.0);
    // the top one rests on `mid`
    assert_eq!(rest_dy(&high, &[low, mid]), 0.0);
}

// ---- real library

fn real() -> Option<GeometryBuilder<DirSource>> {
    let root = common::ldraw_dir();
    let cfg = std::fs::read_to_string(root.join("LDConfig.ldr")).ok()?;
    Some(GeometryBuilder::new(FileResolver::new(DirSource::new(root)), parse_ldconfig(&cfg)))
}

#[test]
fn real_bricks_have_the_right_number_of_studs_and_tubes() {
    let Some(mut b) = real() else { return common::skip("the LDraw library") };
    // Facts about the actual LEGO parts: (part, studs on top, tubes underneath)
    for (part, studs, tubes) in [("3001.dat", 8, 3), ("3003.dat", 4, 1), ("3005.dat", 1, 0), ("3020.dat", 8, 3)] {
        let g = b.build(part).unwrap();
        assert_eq!((g.studs.len(), g.tubes.len()), (studs, tubes), "{part}");
    }
}

#[test]
fn real_brick_box_and_top_surface() {
    let Some(mut b) = real() else { return common::skip("the LDraw library") };
    let info = PartInfo::from_geometry(&b.build("3001.dat").unwrap()).unwrap();
    let bx = Aabb::of(&info, &IDENTITY);
    assert_eq!(bx.top, 0.0); // studs stand on y = 0
    assert!((bx.max[1] - 24.0).abs() < 0.01 && (bx.min[1] + 4.0).abs() < 0.01);
    assert!((bx.max[0] - 40.0).abs() < 0.5 && (bx.max[2] - 20.0).abs() < 0.5);
}

#[test]
fn rotating_a_part_keeps_its_studs_on_the_same_lattice() {
    let Some(mut b) = real() else { return common::skip("the LDraw library") };
    let info = PartInfo::from_geometry(&b.build("3021.dat").unwrap()).unwrap(); // plate 2x3
    let phase = |m: &tessera_core::math::Mat| {
        let s = info.studs[0];
        let p = tessera_core::math::apply(m, s[0] as f64, s[1] as f64, s[2] as f64);
        (p[0].rem_euclid(STUD_PITCH).round() as i64 % 20, p[2].rem_euclid(STUD_PITCH).round() as i64 % 20)
    };
    let start = identity_at(30.0, -8.0, 50.0);
    let before = phase(&start);
    let turned = rotate_part(&start, &info, 1);
    assert_ne!(turned, start);
    assert_eq!(phase(&turned), before);
    let back = (0..4).fold(start, |m, _| rotate_part(&m, &info, 1));
    assert_eq!(phase(&back), before);
}

// ------------------------------------------------------------------ build steps

const STEPS: &str = "0 Model\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 4 20 0 0 1 0 0 0 1 0 0 0 1 b.dat\n0 STEP\n1 4 40 0 0 1 0 0 0 1 0 0 0 1 c.dat\n";

fn ids(d: &Document) -> Vec<u64> {
    d.parts().map(|p| p.id).collect()
}

#[test]
fn steps_are_counted_and_looked_up() {
    let d = Document::from_text(STEPS);
    assert_eq!(d.step_count(), 2);
    let i = ids(&d);
    assert_eq!((d.step_of(i[0]), d.step_of(i[1]), d.step_of(i[2])), (Some(1), Some(1), Some(2)));
    assert_eq!(d.step_of(999), None);
    assert_eq!(Document::from_text("0 x\n").step_count(), 1);
    // a trailing STEP opens no empty step
    assert_eq!(Document::from_text(&format!("{STEPS}0 STEP\n")).step_count(), 2);
}

#[test]
fn split_and_merge_steps_round_trip() {
    let mut d = Document::from_text(STEPS);
    let i = ids(&d);
    assert!(d.split_step_after(i[0]));
    assert_eq!(d.step_count(), 3);
    assert_eq!((d.step_of(i[0]), d.step_of(i[1]), d.step_of(i[2])), (Some(1), Some(2), Some(3)));
    assert!(!d.split_step_after(i[1]), "already last of its step");
    assert!(!d.split_step_after(999));
    assert!(d.merge_step_with_next(1));
    assert_eq!(d.to_text(), STEPS);
    assert!(!d.merge_step_with_next(2), "the last step has no next one");
    assert!(!d.merge_step_with_next(0));
}

#[test]
fn set_step_moves_a_part_between_steps() {
    let mut d = Document::from_text(STEPS);
    let i = ids(&d);
    assert!(d.set_step(i[0], 2));
    assert_eq!((d.step_of(i[0]), d.step_of(i[1]), d.step_of(i[2])), (Some(2), Some(1), Some(2)));
    assert!(d.set_step(i[0], 2), "already there");
    // a new last step
    assert!(d.set_step(i[2], 3));
    assert_eq!(d.step_count(), 3);
    assert_eq!(d.step_of(i[2]), Some(3));
    assert!(!d.set_step(i[2], 5) && !d.set_step(i[2], 0) && !d.set_step(999, 1));
    // the text still reads back with the same parts
    let again = Document::from_text(&d.to_text());
    assert_eq!(again.len(), 3);
    assert_eq!(again.step_count(), 3);
}

#[test]
fn set_step_into_a_new_step_without_a_trailing_line() {
    let mut d = Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 4 20 0 0 1 0 0 0 1 0 0 0 1 b.dat\n");
    let i = ids(&d);
    assert!(d.set_step(i[0], 2));
    assert_eq!(d.step_count(), 2);
    assert_eq!((d.step_of(i[1]), d.step_of(i[0])), (Some(1), Some(2)));
}

#[test]
fn steps_ignore_later_mpd_sections() {
    let d = Document::from_text("0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n0 FILE sub.ldr\n0 STEP\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 b.dat\n");
    assert_eq!(d.step_count(), 1);
}

// ------------------------------------------------------------------ turning about a world axis

fn at(m: &tessera_core::math::Mat, p: [f64; 3]) -> [f64; 3] {
    [m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3], m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7], m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11]]
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

#[test]
fn turning_about_the_up_axis_matches_the_existing_quarter_turn() {
    use tessera_core::edit::{rot_y_quarters, turn_world};
    let m: tessera_core::math::Mat = [1.0, 0.0, 0.0, 40.0, 0.0, 1.0, 0.0, -24.0, 0.0, 0.0, 1.0, 20.0];
    let pivot = [40.0, -12.0, 20.0];
    for q in -3..=5 {
        let turned = turn_world(&m, 1, q, pivot);
        // about its own centre: the same as turning the linear part by rot_y_quarters
        for p in [[10.0, 0.0, 0.0], [0.0, 5.0, 3.0], [-7.0, -2.0, 9.0]] {
            let by_rot = {
                let r = rot_y_quarters(q);
                let rel = at(&m, p);
                let rel = [rel[0] - pivot[0], rel[1] - pivot[1], rel[2] - pivot[2]];
                let t = [r[0] * rel[0] + r[1] * rel[1] + r[2] * rel[2], r[4] * rel[0] + r[5] * rel[1] + r[6] * rel[2], r[8] * rel[0] + r[9] * rel[1] + r[10] * rel[2]];
                [pivot[0] + t[0], pivot[1] + t[1], pivot[2] + t[2]]
            };
            assert!(close(at(&turned, p), by_rot), "q={q} p={p:?}");
        }
    }
}

#[test]
fn turning_about_x_and_z_goes_counter_clockwise_as_seen_on_screen() {
    use tessera_core::edit::turn_world;
    let id: tessera_core::math::Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let o = [0.0; 3];
    // Screen up is LDraw -Y. About X (right), up turns toward the viewer (+Z):
    // the point one unit above the origin, (0, -1, 0) in LDraw, ends one unit toward -Z (the viewer is on LDraw's -Z side).
    assert!(close(at(&turn_world(&id, 0, 1, o), [0.0, -1.0, 0.0]), [0.0, 0.0, -1.0]));
    // About Z (toward the viewer), right turns up: screen right is LDraw +X, so (1, 0, 0) ends one unit above, (0, -1, 0).
    assert!(close(at(&turn_world(&id, 2, 1, o), [1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]));
    // Four quarters are the identity; two flip.
    for axis in 0..3 {
        assert!(close(at(&turn_world(&id, axis, 4, o), [3.0, -4.0, 5.0]), [3.0, -4.0, 5.0]));
    }
    assert!(close(at(&turn_world(&id, 1, 2, o), [3.0, -4.0, 5.0]), [-3.0, -4.0, -5.0]));
    // The pivot stays where it is.
    let m: tessera_core::math::Mat = [1.0, 0.0, 0.0, 10.0, 0.0, 1.0, 0.0, -8.0, 0.0, 0.0, 1.0, 6.0];
    let t = turn_world(&m, 0, 1, [10.0, -8.0, 6.0]);
    assert!(close([t[3], t[7], t[11]], [10.0, -8.0, 6.0]));
}

// ------------------------------------------------------------------ the files of an MPD

const MPD: &str = "0 FILE main.ldr
0 Name: main
1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr
1 1 100 0 0 1 0 0 0 1 0 0 0 1 b.dat
0 STEP
1 2 200 0 0 1 0 0 0 1 0 0 0 1 b.dat
0 FILE a.ldr
1 16   10.000 0 0   1 0 0  0 1 0  0 0 1   3001.dat
0 STEP
1 16 30 0 0 1 0 0 0 1 0 0 0 1 3001.dat
0 FILE c.ldr
0 empty file
";

#[test]
fn an_mpd_is_several_files_and_the_main_one_is_edited_at_first() {
    let d = Document::from_text(MPD);
    assert_eq!(d.file_count(), 3);
    assert_eq!(d.file_names(), vec!["main.ldr", "a.ldr", "c.ldr"]);
    assert_eq!(d.active(), 0);
    // `parts` is the main file's, as it always was
    assert_eq!(d.parts().map(|p| p.part.as_str()).collect::<Vec<_>>(), vec!["a.ldr", "b.dat", "b.dat"]);
    assert_eq!(d.len(), 3);
    assert_eq!(d.parts_of(1).count(), 2);
    assert_eq!(d.parts_of(2).count(), 0);
    assert_eq!(d.parts_of(9).count(), 0);
    // a plain file is one file with no name
    let plain = Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n");
    assert_eq!((plain.file_count(), plain.file_names()), (1, vec![String::new()]));
    assert_eq!(Document::new().file_count(), 1);
}

#[test]
fn reading_and_writing_changes_nothing_in_any_file() {
    let d = Document::from_text(MPD);
    // the odd spacing and number format of the second file survive: nothing was touched
    assert_eq!(d.to_text(), MPD);
    assert!(d.to_text().contains("1 16   10.000 0 0   1 0 0  0 1 0  0 0 1   3001.dat"));
}

#[test]
fn editing_another_file_leaves_the_rest_as_it_was() {
    let mut d = Document::from_text(MPD);
    let in_a: Vec<u64> = d.parts_of(1).map(|p| p.id).collect();
    assert!(d.get(in_a[0]).is_some(), "a part of any file is reachable by id");
    assert_eq!(d.file_of(in_a[0]), Some(1));
    assert!(d.set_active(1));
    assert!(!d.set_active(9) && d.active() == 1);
    // now `parts` is a.ldr's
    assert_eq!(d.parts().count(), 2);
    assert_eq!(d.step_count(), 2, "a.ldr has one STEP line: two steps");
    assert_eq!(d.step_of(in_a[1]), Some(2));
    // a part of the main file is not in a step of this file
    let main_part = d.parts_of(0).next().unwrap().id;
    assert_eq!(d.step_of(main_part), None);
    assert!(!d.split_step_after(main_part) && !d.set_step(main_part, 1));
    // move one part of a.ldr and add another: only a.ldr's text changes
    assert!(d.set_matrix(in_a[0], [1.0, 0.0, 0.0, 50.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    let added = d.add("3003.dat", 7, [1.0, 0.0, 0.0, 70.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!(d.file_of(added), Some(1), "added to the active file");
    let text = d.to_text();
    let (main, rest) = text.split_once("0 FILE a.ldr").unwrap();
    assert_eq!(format!("{main}0 FILE a.ldr"), MPD.split_once("0 FILE a.ldr").unwrap().0.to_string() + "0 FILE a.ldr", "the main file is untouched");
    assert!(rest.contains("1 16 50 0 0 1 0 0 0 1 0 0 0 1 3001.dat"), "{rest}");
    assert!(rest.contains("3003.dat"));
    // the untouched line of a.ldr keeps its own spelling
    assert!(rest.contains("1 16 30 0 0 1 0 0 0 1 0 0 0 1 3001.dat"));
    // the new part sits in a.ldr, before the next FILE line
    assert!(rest.find("3003.dat").unwrap() < rest.find("0 FILE c.ldr").unwrap());
    // back to the main file: its parts and steps again
    assert!(d.set_active(0));
    assert_eq!(d.step_count(), 2);
}

#[test]
fn adding_to_an_empty_file_goes_inside_it() {
    let mut d = Document::from_text(MPD);
    assert!(d.set_active(2));
    assert_eq!(d.parts().count(), 0);
    let id = d.add("3001.dat", 4, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!(d.file_of(id), Some(2));
    assert!(d.to_text().trim_end().ends_with("3001.dat"));
    // removing works wherever the part is
    assert!(d.set_active(0));
    assert!(d.remove(id));
    assert_eq!(d.parts_of(2).count(), 0);
}

#[test]
fn undo_restores_edits_made_in_another_file() {
    let mut e = Editor::new(Document::from_text(MPD));
    let in_a = e.doc.parts_of(1).next().unwrap().id;
    e.doc.set_active(1);
    e.edit(|d| d.set_matrix(in_a, [1.0, 0.0, 0.0, 99.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    assert!(e.doc.to_text().contains("1 16 99 0 0"));
    assert!(e.undo());
    assert_eq!(e.doc.to_text(), MPD, "the original line comes back exactly");
}

#[test]
fn a_sub_model_placed_twice_has_two_instances() {
    let doc = Document::from_text(
        "0 FILE main.ldr\n1 4 100 0 0 1 0 0 0 1 0 0 0 1 wing.ldr\n1 4 -100 0 0 1 0 0 0 1 0 0 0 1 WING.LDR\n0 FILE wing.ldr\n1 1 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n",
    );
    assert_eq!(doc.instances_of(0).len(), 1);
    let w = doc.instances_of(1);
    assert_eq!(w.len(), 2);
    assert_eq!((w[0][3], w[1][3]), (100.0, -100.0));
}

#[test]
fn a_sub_model_is_exported_with_what_it_needs() {
    use tessera_core::Document;
    let doc = Document::from_text("0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n0 FILE a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 b.ldr\n1 4 20 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE b.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3005.dat\n0 FILE c.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 3004.dat\n");
    // a and the b it places, not main nor c
    let (text, several) = doc.export_file(1).unwrap();
    assert!(several);
    let names: Vec<&str> = text.lines().filter(|l| l.starts_with("0 FILE")).collect();
    assert_eq!(names, ["0 FILE a.ldr", "0 FILE b.ldr"]);
    assert!(!text.contains("3004.dat") && !text.contains("main.ldr"));
    // the text opens again as a model of its own, a first
    let back = Document::from_text(&text);
    assert_eq!(back.file_names(), ["a.ldr", "b.ldr"]);
    // one that places nothing comes alone, as a plain file
    let (alone, several) = doc.export_file(3).unwrap();
    assert!(!several);
    assert_eq!(alone, "1 16 0 0 0 1 0 0 0 1 0 0 0 1 3004.dat\n");
    assert!(doc.export_file(9).is_none());
}
