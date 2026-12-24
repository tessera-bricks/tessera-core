//! One test per defect found when reviewing the crate.

use tessera_core::edit::{BodyLine, Document, Editor};
use tessera_core::math::IDENTITY;
use tessera_core::partedit::PartDoc;
use tessera_core::*;

const BOM: char = '\u{feff}';

fn line(color: &str, part: &str) -> String {
    format!("1 {color} 0 0 0 1 0 0 0 1 0 0 0 1 {part}")
}

fn model(text: &str) -> ModelData {
    let mut r = FileResolver::new(MemSource::default());
    build_model_from_text(&mut r, text, Default::default()).unwrap()
}

#[test]
fn a_byte_order_mark_does_not_hide_the_first_line() {
    let text = format!("{BOM}0 FILE main.ldr\n{}\n0 FILE other.ldr\n", line("4", "3001.dat"));
    assert_eq!(model(&text).instances.len(), 1);
    assert_eq!(Document::from_text(&text).file_names(), ["main.ldr", "other.ldr"]);
    let part = format!("{BOM}{}\n", line("4", "3001.dat"));
    assert_eq!(PartDoc::from_text(&part).len(), 1);
    assert_eq!(parse_ldraw(&part).len(), 1);
}

#[test]
fn hexadecimal_direct_colours_are_read_and_written_back() {
    let text = format!("{}\n", line("0x2FF0000", "3001.dat"));
    assert_eq!(model(&text).instances[0].color, 0x2FF0000);
    let mut d = Document::from_text(&text);
    let id = d.parts().next().expect("a direct colour line is a part").id;
    d.set_matrix(id, tessera_core::edit::identity_at(20.0, 0.0, 0.0));
    assert!(d.to_text().starts_with("1 0x2FF0000 20 "), "{}", d.to_text());
    assert_eq!(PartDoc::from_text("3 0x2FF0000 0 0 0 1 0 0 0 1 0\n").len(), 1);
}

#[test]
fn runs_of_spaces_in_a_sub_model_name_still_match() {
    let text = format!("0 FILE main.ldr\n{}\n0 FILE my  door.ldr\n{}\n", line("16", "my  door.ldr"), line("4", "3001.dat"));
    let m = model(&text);
    assert_eq!((m.instances.len(), m.missing.len()), (1, 0));
}

#[test]
fn the_library_folder_cannot_be_left() {
    let dir = std::env::temp_dir().join(format!("tessera-core-escape-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("lib/parts")).unwrap();
    std::fs::write(dir.join("secret.dat"), "0 secret\n").unwrap();
    let r = FileResolver::new(DirSource::new(dir.join("lib")));
    let found = r.raw("../../secret.dat");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found, None);
}

#[test]
fn cancelling_a_checkpoint_keeps_what_could_be_redone() {
    let mut e = Editor::new(Document::new());
    e.edit(|d| {
        d.add("3001.dat", 4, IDENTITY);
    });
    assert!(e.undo());
    e.checkpoint();
    e.cancel_checkpoint();
    assert!(e.can_redo(), "a click that changed nothing must not lose the redo history");
}

#[test]
fn a_part_goes_before_the_nofile_line_of_an_empty_file() {
    let mut d = Document::from_text("0 FILE main.ldr\n0 NOFILE\n");
    d.add("3001.dat", 4, IDENTITY);
    assert_eq!(model(&d.to_text()).instances.len(), 1, "{}", d.to_text());
}

#[test]
fn replacing_the_body_of_a_file_keeps_the_embedded_data() {
    let mut d = Document::from_text(&format!("0 FILE main.ldr\n{}\n0 NOFILE\n0 !DATA t.png\n0 !: AAAA\n", line("4", "3001.dat")));
    let body: Vec<BodyLine> = d.body(0);
    d.set_body(0, &body);
    assert!(d.to_text().contains("0 NOFILE\n0 !DATA t.png\n0 !: AAAA\n"), "{}", d.to_text());
}

#[test]
fn a_new_step_stays_in_the_file_being_edited() {
    let mut d = Document::from_text(&format!("0 FILE main.ldr\n{}\n0 FILE sub.ldr\n{}\n", line("4", "3001.dat"), line("4", "3002.dat")));
    d.set_active(1);
    let id = d.parts().next().unwrap().id;
    assert!(d.set_step(id, 2));
    assert_eq!(d.file_of(id), Some(1), "{}", d.to_text());
}

#[test]
fn invert_next_follows_the_part_it_belongs_to() {
    let mirrored = "1 4 0 0 0 -1 0 0 0 1 0 0 0 1 3001.dat";
    let text = format!("0 BFC INVERTNEXT\n{mirrored}\n{}\n", line("4", "3002.dat"));
    let ids = |d: &Document| d.parts().map(|p| p.id).collect::<Vec<_>>();

    let mut d = Document::from_text(&text);
    d.remove(ids(&d)[0]);
    assert!(!d.to_text().contains("INVERTNEXT"), "{}", d.to_text());

    let mut d = Document::from_text(&text);
    assert!(d.set_step(ids(&d)[0], 2));
    assert!(d.to_text().contains(&format!("0 BFC INVERTNEXT\n{mirrored}")), "{}", d.to_text());

    let mut d = Document::from_text(&text);
    d.group(&[ids(&d)[0]], "g.ldr", [0.0; 3]).unwrap();
    let out = d.to_text();
    assert!(out.find("0 FILE g.ldr") < out.find("INVERTNEXT"), "{out}");
}

#[test]
fn a_part_of_its_own_inside_the_model_is_not_walked_into() {
    let text = format!("0 FILE main.ldr\n{}\n0 FILE custom.dat\n{}\n", line("4", "custom.dat"), line("16", "4-4cyli.dat"));
    let world = Document::from_text(&text).world_parts();
    assert_eq!(world.iter().map(|p| p.part.as_str()).collect::<Vec<_>>(), ["custom.dat"]);
}

#[test]
fn sub_models_placing_themselves_do_not_hang() {
    // a file placing itself twice, among enough files that a walk bounded by depth takes 2^40 paths
    let mut text = format!("0 FILE a.ldr\n{}\n{}\n", line("16", "a.ldr"), line("16", "a.ldr"));
    text += &(0..40).map(|i| format!("0 FILE x{i}.ldr\n")).collect::<String>();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let d = Document::from_text(&text);
        tx.send((d.world_parts().len(), piece_counts(&d).len(), d.instances_of(1).len())).unwrap();
    });
    let walked = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("the walk of a cycle did not end");
    assert_eq!(walked, (0, 0, 0));
}

#[test]
fn a_refused_part_edit_does_not_rewrite_the_line() {
    let text = "2 24 0.50000 0 0 1 0 0\n";
    let mut d = PartDoc::from_text(text);
    let id = d.prims().next().unwrap().0;
    assert!(!d.flip_winding(id) && !d.rotate_ref_y(id, 1) && !d.set_ref_linear(id, [1.0; 9]) && !d.set_point(id, 7, [0.0; 3]));
    assert_eq!(d.to_text(), text);
}

#[test]
fn a_glb_of_part_of_a_model_points_at_its_own_nodes() {
    let text = format!("0 FILE main.ldr\n{}\n{}\n", line("4", "a.dat"), line("4", "b.dat"));
    let mut r = FileResolver::new(MemSource::default());
    let m = build_model_from_text(&mut r, &text, Default::default()).unwrap();
    let (_, second) = m.split(&[1], None);
    let mut builder = GeometryBuilder::new(r, Default::default());
    let glb = export_glb(&mut builder, &Default::default(), &second).unwrap();
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    let count = json["nodes"].as_array().unwrap().len() as u64;
    let children = json["nodes"][1]["children"].as_array().unwrap();
    assert!(children.iter().all(|c| c.as_u64().unwrap() < count), "{children:?} of {count}");
}

#[test]
fn line_endings_are_kept() {
    let model = format!("0 FILE main.ldr\r\n{}\r\n0 STEP\r\n", line("4", "3001.dat"));
    let mut d = Document::from_text(&model);
    assert_eq!(d.to_text(), model);
    d.add("3002.dat", 4, IDENTITY);
    let out = d.to_text();
    assert_eq!(out.matches("\r\n").count(), out.matches('\n').count(), "{out:?}");
    let part = "0 Part\r\n2 24 0 0 0 1 0 0\r\n";
    assert_eq!(PartDoc::from_text(part).to_text(), part);
    // a text in LF, and a new document, stay in LF
    assert!(!Document::from_text("0 a\n0 b\n").to_text().contains('\r'));
    let mut new = Document::new();
    new.add("3001.dat", 4, IDENTITY);
    assert!(!new.to_text().contains('\r'));
}

#[test]
fn imported_lists_get_ldraw_part_numbers() {
    use tessera_core::stock_import::{convert, Format, Maps};
    let parts = "part_num,ext_system,ext_id,is_export_id,is_import_id\n3068bpr0489,LD,3068bp1g,True,True\n";
    let elements = "element_id,part_num,color_id,design_id\n6001,3068bpr0489,4,\n";
    let maps = Maps::from_texts(Some(elements), None, Some(parts));
    for (format, text) in [(Format::Rebrickable, "Part,Color,Quantity\n3068bpr0489,4,1\n"), (Format::PickABrick, "elementId,quantity\n6001,1\n")] {
        let csv = convert(format, text, &maps).unwrap().csv;
        assert_eq!(parse_stock(&csv).unwrap()[0].part, "3068bp1g.dat", "{csv}");
    }
}

#[test]
fn a_line_with_an_unreadable_number_is_not_drawn() {
    assert!(parse_ldraw("3 4 0 0 0 1 0 0 0 oops 0\n1 4 NaN 0 0 1 0 0 0 1 0 0 0 1 a.dat\n2 24 0 0 0 inf 0 0\n").is_empty());
    assert_eq!(model(&format!("{}\n1 4 x 0 0 1 0 0 0 1 0 0 0 1 3002.dat\n", line("4", "3001.dat"))).instances.len(), 1);
}

#[test]
fn a_glb_with_nothing_to_draw_has_no_empty_array() {
    let mut r = FileResolver::new(MemSource::default());
    let m = build_model_from_text(&mut r, "0 empty\n", Default::default()).unwrap();
    let glb = export_glb(&mut GeometryBuilder::new(r, Default::default()), &Default::default(), &m).unwrap();
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
    assert!(!json.contains("[]"), "{json}");
}

#[test]
fn a_texture_of_the_library_is_drawn() {
    let dir = std::env::temp_dir().join(format!("tessera-core-texture-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts/textures")).unwrap();
    std::fs::write(dir.join("parts/textures/t.png"), [137, 80, 78, 71]).unwrap();
    std::fs::write(dir.join("parts/s.dat"), "0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 t.png\n3 16 0 0 0 1 0 0 0 1 0\n0 !TEXMAP END\n").unwrap();
    let mut builder = GeometryBuilder::new(FileResolver::new(DirSource::new(&dir)), Default::default());
    let g = builder.build("s.dat").unwrap();
    // an export writes no image, and leaves the builder as it was
    let m = build_model_from_text(builder.resolver_mut(), &line("4", "s.dat"), Default::default()).unwrap();
    export_glb(&mut builder, &Default::default(), &m).unwrap();
    assert!(builder.build("s.dat").unwrap().faces[0].texture.is_some());
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(g.faces[0].texture.as_ref().map(|t| t.bytes.len()), Some(4));
}
