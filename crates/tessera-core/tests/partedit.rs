use tessera_core::math::IDENTITY;
use tessera_core::partedit::*;

const PART: &str = "0 Plate 1 x 1\n0 Name: t.dat\n0 !LDRAW_ORG Part UPDATE 2020-01\n0 BFC CERTIFY CCW\n4 16 0 0 0 20 0 0 20 0 20 0 0 20\n3 16 0 0 0 20 0 0 20 -4 0\n2 24 0 0 0 20 0 0\n5 24 0 0 0 0 -8 0 10 0 0 0 0 10\n1 16 0 -4 0 1 0 0 0 1 0 0 0 1 stud.dat\n";

#[test]
fn text_round_trips_exactly() {
    let d = PartDoc::from_text(PART);
    assert_eq!(d.to_text(), PART);
    assert_eq!(d.len(), 5);
    assert_eq!(d.description(), Some("Plate 1 x 1"));
    assert_eq!(d.meta("Name:"), Some("t.dat"));
}

#[test]
fn malformed_geometry_lines_stay_raw() {
    let t = "3 16 0 0 0 1 0 0\n2 16 a b c 0 0 0\n";
    let d = PartDoc::from_text(t);
    assert_eq!(d.len(), 0);
    assert_eq!(d.to_text(), t);
}

#[test]
fn edit_points_color_and_remove() {
    let mut d = PartDoc::from_text(PART);
    let tri = d.prims().find(|(_, p)| p.type_code() == 3).unwrap().0;
    assert!(d.set_point(tri, 2, [20.0, -8.0, 0.0]) && !d.set_point(tri, 3, [0.; 3]));
    assert!(d.set_color(tri, 4));
    assert!(d.to_text().contains("3 4 0 0 0 20 0 0 20 -8 0"));
    assert!(d.remove(tri) && !d.remove(tri));
    assert_eq!(d.len(), 4);
}

#[test]
fn add_goes_after_last_geometry_line() {
    let mut d = PartDoc::from_text(PART);
    d.add(Prim::Line { color: 24, p: [[0.; 3], [0., -4., 0.]] });
    assert_eq!(d.to_text().lines().last(), Some("2 24 0 0 0 0 -4 0"));
}

#[test]
fn flip_split_and_normal() {
    let mut d = PartDoc::from_text(PART);
    let q = d.prims().find(|(_, p)| p.type_code() == 4).unwrap().0;
    let n = d.normal(q).unwrap();
    assert!(d.flip_winding(q));
    let m = d.normal(q).unwrap();
    assert!((n[1] + m[1]).abs() < 1e-9 && n[1].abs() > 0.99);
    let (a, b) = d.split_quad(q).unwrap();
    assert_eq!(d.get(a).unwrap().type_code(), 3);
    assert_eq!(d.get(b).unwrap().type_code(), 3);
    assert_eq!(d.normal(a).unwrap()[1].signum(), m[1].signum());
    assert_eq!(d.len(), 6);
}

#[test]
fn transform_moves_points_and_references() {
    let mut d = PartDoc::from_text(PART);
    let ids: Vec<u64> = d.prims().map(|(i, _)| i).collect();
    let mut t = IDENTITY;
    t[3] = 5.0;
    d.transform(&ids, &t);
    let text = d.to_text();
    assert!(text.contains("2 24 5 0 0 25 0 0"));
    assert!(text.contains("1 16 5 -4 0 1 0 0 0 1 0 0 0 1 stud.dat"));
    assert_eq!(d.bounds().unwrap().0, [5.0, -8.0, 0.0]);
}

#[test]
fn meta_set_and_insert() {
    let mut d = PartDoc::from_text(PART);
    d.set_meta("Name:", "new.dat");
    assert_eq!(d.meta("Name:"), Some("new.dat"));
    d.set_meta("Author:", "me");
    assert_eq!(d.to_text().lines().nth(1), Some("0 Author: me"));
}

#[test]
fn validation_finds_degenerate_and_bad_quads() {
    let t = "3 16 0 0 0 1 0 0 2 0 0\n4 16 0 0 0 10 0 0 0 0 10 10 0 10\n4 16 0 0 0 10 0 0 10 0 10 0 -5 10\n2 16 1 1 1 1 1 1\n";
    let d = PartDoc::from_text(t);
    let msgs: Vec<String> = d.validate().into_iter().map(|i| i.message).collect();
    assert_eq!(msgs.len(), 4, "{msgs:?}");
    assert!(msgs[0].contains("degenerate triangle"));
    assert!(msgs[1].contains("concave"));
    assert!(msgs[2].contains("not planar"));
    assert!(msgs[3].contains("zero-length"));
    assert!(PartDoc::from_text(PART).validate().is_empty());
}

#[test]
fn snapping() {
    assert_eq!(snap(13.0, 4.0), 12.0);
    assert_eq!(snap(13.0, 0.0), 13.0);
    assert_eq!(snap_point([9.9, -1.0, 2.1], 2.0), [10.0, -2.0, 2.0]);
}

#[test]
fn undo_redo() {
    let mut e = PartEditor::new(PartDoc::from_text(PART));
    let id = e.edit(|d| d.add(Prim::Line { color: 1, p: [[0.; 3], [1., 0., 0.]] }));
    assert_eq!(e.doc.len(), 6);
    assert!(e.undo() && e.doc.get(id).is_none() && e.can_redo());
    assert!(e.redo() && e.doc.get(id).is_some());
    e.undo();
    e.edit(|d| d.remove(0));
    assert!(!e.can_redo());
}

#[test]
fn a_reference_turns_about_its_own_origin() {
    let mut d = PartDoc::from_text("1 16 10 -4 20 1 0 0 0 1 0 0 0 1 stud.dat\n3 16 0 0 0 1 0 0 0 0 1\n");
    let r = d.prims().next().unwrap().0;
    let t = d.prims().nth(1).unwrap().0;
    assert!(d.rotate_ref_y(r, 1) && !d.rotate_ref_y(t, 1));
    assert_eq!(d.to_text().lines().next(), Some("1 16 10 -4 20 0 0 -1 0 1 0 1 0 0 stud.dat"));
    d.rotate_ref_y(r, 3);
    assert_eq!(d.to_text().lines().next(), Some("1 16 10 -4 20 1 0 0 0 1 0 0 0 1 stud.dat"));
}

#[test]
fn free_rotation_scale_and_matrix_edit_keep_the_origin() {
    let mut d = PartDoc::from_text("1 16 10 -4 20 1 0 0 0 1 0 0 0 1 stud.dat\n");
    let r = d.prims().next().unwrap().0;
    // 90 degrees about Y is the quarter turn the editor already had.
    assert!(d.rotate_ref(r, 1, 90.0));
    let l = d.ref_linear(r).unwrap();
    let want = [0., 0., 1., 0., 1., 0., -1., 0., 0.];
    assert!(l.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9), "{l:?}");
    // 45 degrees about Z, then back.
    assert!(d.rotate_ref(r, 2, 45.0) && d.rotate_ref(r, 2, -45.0));
    assert!(d.ref_linear(r).unwrap().iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9));
    assert!(d.scale_ref(r, 2.0) && !d.scale_ref(r, 0.0) && !d.rotate_ref(r, 3, 1.0));
    assert_eq!(d.ref_linear(r).unwrap()[2], 2.0);
    assert!(d.set_ref_linear(r, [1., 0., 0., 0., 1., 0., 0., 0., 1.]) && !d.set_ref_linear(r, [f64::NAN; 9]));
    assert_eq!(d.to_text().lines().next(), Some("1 16 10 -4 20 1 0 0 0 1 0 0 0 1 stud.dat"));
    let q = d.add(Prim::Line { color: 1, p: [[0.; 3]; 2] });
    assert!(!d.rotate_ref(q, 0, 10.0) && d.ref_linear(q).is_none());
}

#[test]
fn header_lines_are_set_in_the_customary_order_and_removed_when_empty() {
    let mut d = PartDoc::from_text("0 Title\n0 !LDRAW_ORG Part\n3 16 0 0 0 1 0 0 0 0 1\n");
    d.set_header("Author:", "me");
    d.set_header("Name:", "x.dat");
    d.set_header("!KEYWORDS", "a, b");
    d.set_header("!LICENSE", "CCAL");
    d.set_header("!CATEGORY", "Brick");
    assert_eq!(
        d.to_text(),
        "0 Title\n0 Name: x.dat\n0 Author: me\n0 !LDRAW_ORG Part\n0 !LICENSE CCAL\n0 !CATEGORY Brick\n0 !KEYWORDS a, b\n3 16 0 0 0 1 0 0 0 0 1\n"
    );
    d.set_header("Author:", "you");
    assert_eq!(d.meta("Author:"), Some("you"));
    d.set_header("!KEYWORDS", "");
    d.set_header("!KEYWORDS", "");
    assert_eq!(d.meta("!KEYWORDS"), None);
    d.set_description("New title");
    assert_eq!(d.description(), Some("New title"));
    assert!(d.to_text().starts_with("0 New title\n0 Name: x.dat\n"));
    let mut empty = PartDoc::default();
    empty.set_header("Name:", "a.dat");
    empty.set_description("T");
    assert_eq!(empty.to_text(), "0 T\n0 Name: a.dat\n");
}

#[test]
fn header_validation() {
    let ok = PartDoc::from_text("0 T\n0 Name: a.dat\n0 Author: me\n0 !LDRAW_ORG Part\n0 !LICENSE CCAL\n");
    assert!(ok.validate_header(Some("A.DAT")).is_empty());
    assert_eq!(ok.validate_header(Some("b.dat")).len(), 1);
    let bad = PartDoc::from_text("3 16 0 0 0 1 0 0 0 0 1\n");
    assert_eq!(bad.validate_header(None).len(), 5);
    // `Name:x` is not a Name line.
    assert_eq!(PartDoc::from_text("0 Name:x\n").meta("Name:"), None);
}

#[test]
fn issues_carry_a_kind_and_a_translation_code() {
    use tessera_core::partedit::{HeaderIssue, IssueKind};
    let d = PartDoc::from_text("3 16 0 0 0 1 0 0 2 0 0\n");
    let i = &d.validate()[0];
    assert_eq!(i.kind, IssueKind::DegenerateTriangle);
    assert_eq!(i.kind.code(), "issue.degenerate_triangle");
    assert_eq!(i.message, i.kind.to_string());
    let h = PartDoc::from_text("0 T\n0 Name: a.dat\n").validate_header(Some("b.dat"));
    assert_eq!(h[0], HeaderIssue::NameMismatch { name: "a.dat".into(), file: "b.dat".into() });
    assert_eq!(h[0].code(), "header_issue.name_mismatch");
    assert_eq!(h[0].args(), vec!["a.dat".to_string(), "b.dat".to_string()]);
}

#[test]
fn models_are_told_from_parts() {
    use tessera_core::partedit::is_model_text;
    assert!(is_model_text("0 FILE a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n"));
    assert!(is_model_text("  0   FILE   a.ldr\n"));
    assert!(!is_model_text("0 Plate\n0 Name: 3020.dat\n0 !LDRAW_ORG Part\n"));
    assert!(!is_model_text("0 FILENAME x\n"));
}

#[test]
fn untouched_lines_are_written_back_exactly_and_edited_ones_from_the_numbers() {
    let t = "0 T\n1 16 0 0 0 0.7071068 0 0.7071068 0 1 0 -0.7071068 0 0.7071068 stud.dat\n3  16   0 0 0  1.000000 0 0  0 0 1.5000001\n";
    let mut d = PartDoc::from_text(t);
    assert_eq!(d.to_text(), t, "nothing changed: not a byte differs");
    let (r, tri) = (d.prims().next().unwrap().0, d.prims().nth(1).unwrap().0);
    d.set_color(tri, 4);
    let text = d.to_text();
    // The edited triangle is rewritten, the reference keeps its seven decimals.
    assert!(text.contains("1 16 0 0 0 0.7071068 0 0.7071068 0 1 0 -0.7071068 0 0.7071068 stud.dat"));
    assert!(text.contains("3 4 0 0 0 1 0 0 0 0 1.5"));
    d.set_color(r, 2);
    assert!(d.to_text().contains("1 2 0 0 0 0.707107 0 0.707107"), "the edited reference is rewritten");
}
