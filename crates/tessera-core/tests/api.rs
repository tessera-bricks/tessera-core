//! Public functions no other test called.

use tessera_core::colors::{format_color, is_direct, rubber_bases};
use tessera_core::edit::{grid_faces, turn_world, turn_world_degrees, Aabb, BodyLine, Document, PartInfo};
use tessera_core::math::IDENTITY;
use tessera_core::connect::{Connector, ConnectorKind};
use tessera_core::stock_import::{convert, ExportFormat, Format, ImportError, Maps};
use tessera_core::edit::Fix;
use tessera_core::*;

fn library(files: &[(&str, &str)]) -> FileResolver<MemSource> {
    let source = MemSource::new();
    for (path, text) in files {
        source.add(path, text);
    }
    FileResolver::new(source)
}

fn near(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
}

#[test]
fn colour_codes_are_written_the_way_they_are_read() {
    for text in ["4", "16", "0x2FF0000", "0x2000000"] {
        assert_eq!(format_color(parse_color(text).unwrap()), text);
    }
    assert_eq!(parse_color("0X2ff0000"), Some(0x2FF0000));
    assert_eq!((parse_color("red"), is_direct(511), is_direct(0x2000000)), (None, false, true));
}

#[test]
fn rubber_colours_name_their_solid_colour() {
    let colors = parse_ldconfig("0 !COLOUR Black CODE 0 VALUE #000000 EDGE #333333\n0 !COLOUR Rubber_Black CODE 256 VALUE #111111 EDGE #333333 RUBBER\n0 !COLOUR Rubber_Odd CODE 300 VALUE #111111 EDGE #333333 RUBBER\n");
    assert_eq!(rubber_bases(&colors), [(256, 0)]);
}

#[test]
fn the_library_tells_parts_from_primitives_and_describes_them() {
    let mut r = library(&[
        ("parts/3001.dat", "0 ~Brick  2 x 4\n0 !LDRAW_ORG Unofficial_Part\n"),
        ("parts/3002.dat", "0 Brick 2 x 3\n"),
        ("p/stud.dat", "0 Stud\n"),
    ]);
    assert!(r.is_primitive("stud.dat") && !r.is_primitive("3001.dat") && !r.is_primitive("nowhere.dat"));
    assert_eq!(r.description("3001.dat").as_deref(), Some("Brick  2 x 4"));
    assert_eq!(r.origin("3001.dat"), PartOrigin::Unofficial);
    assert_eq!(r.origin("3002.dat"), PartOrigin::Official);
    assert_eq!(r.origin("nowhere.dat"), PartOrigin::Missing);
    r.register_local(parse_mpd("0 FILE stud.dat\n"));
    assert!(!r.is_primitive("stud.dat") && r.raw("stud.dat").is_none());
    assert_eq!(r.origin("stud.dat"), PartOrigin::Model);
    r.clear_local();
    assert!(r.raw("stud.dat").is_some());
}

#[test]
fn a_bill_says_what_each_substitute_stands_for() {
    let mut r = library(&[]);
    let m = build_model_from_text(&mut r, "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3037.dat\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3037.dat\n", Default::default()).unwrap();
    let subs = parse_substitutes("0 !TESSERA SUBSTITUTE 4 | 3037.dat | 3037pr0021.dat | 6001 | 1\n");
    let csv = tessera_core::bom::bom_csv_with(&bom(&m), &Default::default(), &subs);
    assert_eq!(csv, "part,color_code,color_name,count,replaces,element\n3037.dat,4,,2,1x 3037pr0021,6001\n");
}

#[test]
fn a_part_is_swapped_and_a_sub_model_is_added() {
    let mut d = Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n");
    let id = d.parts().next().unwrap().id;
    assert!(d.set_part(id, "3002.dat") && !d.set_part(999, "x.dat"));
    let body = d.body(0);
    d.add_file("wing-2.ldr", Some("wing.ldr"), &body);
    assert_eq!(d.file_names(), ["main.ldr", "wing-2.ldr"]);
    assert_eq!(d.mirror_source(1).as_deref(), Some("wing.ldr"));
    assert!(matches!(&d.body(1)[..], [BodyLine::Part(p)] if p.part == "3002.dat" && p.id != id));
    assert_eq!(d.group(&[id], "wing-2.ldr", [0.0; 3]), None, "the name is taken");
}

#[test]
fn turning_by_degrees_agrees_with_quarter_turns() {
    for axis in 0..3 {
        let pivot = [10.0, 0.0, -10.0];
        assert!(near(&turn_world_degrees(&IDENTITY, axis, 180.0, pivot), &turn_world(&IDENTITY, axis, 2, pivot)));
        let twice = turn_world_degrees(&turn_world_degrees(&IDENTITY, axis, 45.0, pivot), axis, 45.0, pivot);
        assert!(near(&twice, &turn_world(&IDENTITY, axis, 1, pivot)), "{twice:?}");
    }
}

#[test]
fn a_brick_is_aligned_by_its_faces_and_takes_its_box() {
    let brick = PartInfo { min: [-40.0, -4.0, -20.0], max: [40.0, 24.0, 20.0], studs: Vec::new(), stud_axes: Vec::new(), tubes: Vec::new(), columns: Vec::new() };
    assert_eq!(grid_faces(&brick, &IDENTITY), [0.0, 0.0]);
    assert_eq!(Aabb::solids(&brick, &IDENTITY), [Aabb::of(&brick, &IDENTITY)]);
}

#[test]
fn a_list_format_says_which_data_it_lacks() {
    let none = Maps::from_texts(None, None, None);
    assert!(!none.has_elements() && !none.has_colors());
    let lacking: Vec<_> = ExportFormat::ALL.iter().filter_map(|f| f.needs(&none)).collect();
    assert_eq!(lacking, ["elements.csv", "color_mappings.csv", "color_mappings.csv"]);
    assert_eq!(ExportFormat::ALL.map(ExportFormat::extension), ["csv", "csv", "xml", "bsx", "pbg", "html"]);
}

#[test]
fn a_list_part_with_a_comma_stays_one_field() {
    let converted = convert(Format::Rebrickable, "Part,Color,Quantity\n\"a,b\",4,2\n", &Maps::default()).unwrap();
    let lines = parse_stock(&converted.csv).unwrap();
    assert_eq!((lines[0].part.as_str(), lines[0].color, lines[0].quantity), ("a,b.dat", Some(4), 2));
}

fn placed(x: f64, part: &str) -> String {
    format!("1 4 {x} 0 0 1 0 0 0 1 0 0 0 1 {part}\n")
}

#[test]
fn the_model_check_looks_at_parts_against_each_other() {
    let brick = PartInfo {
        min: [-20.0, -4.0, -10.0],
        max: [20.0, 24.0, 10.0],
        studs: vec![[-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        stud_axes: vec![[0.0, -1.0, 0.0]; 2],
        tubes: vec![[0.0, 24.0, 0.0]],
        columns: Vec::new(),
    };
    let shaft = |kind, side| vec![Connector { kind, from: [0.0, 0.0, 0.0], to: [0.0, 0.0, 20.0], side }];
    let connectors = |part: &str| match part {
        "pin.dat" => Some(shaft(ConnectorKind::Pin, [0.0; 3])),
        "cross.dat" => Some(shaft(ConnectorKind::CrossHole, [1.0, 0.0, 0.0])),
        "round.dat" => Some(shaft(ConnectorKind::RoundHole, [0.0; 3])),
        _ => None,
    };
    let info = |part: &str| (part == "brick.dat").then(|| brick.clone());
    let env = CheckEnv { part_exists: &|_| true, color_known: &|_| true, official_colors: None, nearest_color: None, part_info: Some(&info), part_connectors: Some(&connectors) };
    let text = [placed(0.0, "brick.dat"), placed(20.0, "brick.dat"), placed(500.0, "brick.dat"), placed(1000.0, "pin.dat"), placed(1000.0, "cross.dat"), placed(2002.0, "pin.dat"), placed(2000.0, "round.dat")].concat();
    let mut d = Document::from_text(&text);
    let issues = check(&d, &env);
    let found = |code: &str| issues.iter().find(|i| i.code == code).unwrap_or_else(|| panic!("no {code} in {issues:?}"));
    assert_eq!((found("overlap").line, found("overlap").subject.as_str()), (Some(2), "brick.dat ↔ brick.dat"));
    assert_eq!(found("floating").line, Some(3));
    assert_eq!(found("pin_in_cross").subject, "pin.dat ↔ cross.dat");
    let offset = found("hole_offset");
    assert_eq!((offset.line, offset.category()), (Some(6), Some("major")));
    assert!(d.apply_fix(offset.fix.as_ref().unwrap()));
    assert!(!check(&d, &env).iter().any(|i| i.code == "hole_offset"));
}

#[test]
fn the_model_check_reads_the_lines_and_the_header() {
    let env = CheckEnv { part_exists: &|_| true, color_known: &|_| true, official_colors: None, nearest_color: None, part_info: None, part_connectors: None };
    let mut d = Document::from_text("0 FILE a.ldr\n0 Name: b.ldr\n1 4 0 0 0 0 0 0 0 0 0 0 0 0 flat.dat\n1 4 nope\n0 FILE lost.ldr\n0 !LDRAW_ORG Model\n0 !CATEGORY Test\n0 !HELP first\n0 !HISTORY 2026-01-01 no author\n");
    let issues = check(&d, &env);
    for code in ["degenerate", "bad_line", "name_differs", "unplaced"] {
        assert!(issues.iter().any(|i| i.code == code), "{code} in {issues:?}");
    }
    let header = d.header(1);
    assert_eq!((header.org.as_str(), header.category.as_str(), header.help.as_slice()), ("Model", "Test", &["first".to_string()][..]));
    assert_eq!(header.history, [("2026-01-01".to_string(), String::new(), "no author".to_string())]);
    let remove = issues.iter().find(|i| i.code == "unplaced").unwrap().fix.clone().unwrap();
    assert!(d.apply_fix(&remove) && d.file_count() == 1);
    assert!(!d.apply_fix(&Fix::Snap(999)) && !d.apply_fix(&Fix::Nudge(999, [0.0; 3])) && !d.apply_fix(&Fix::Clean(999)));
    assert!(!d.apply_fix(&Fix::InvertNext(999)) && !d.apply_fix(&Fix::RemoveLine { file: 0, line: 99 }));
}

#[test]
fn a_mirrored_textured_face_keeps_each_corner_on_its_pixel() {
    let text = "0 FILE root.dat\n1 16 0 0 0 -1 0 0 0 1 0 0 0 1 leaf.dat\n0 FILE leaf.dat\n0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 t.png\n3 16 0 0 0 1 0 0 0 1 0\n0 !TEXMAP END\n";
    let mut r = library(&[]);
    r.register_local(parse_mpd(text));
    r.register_textures(vec![("t.png".into(), vec![1])]);
    let mut b = GeometryBuilder::new(r, Default::default());
    let corners = |g: &PartGeometry| {
        let f = &g.faces[0];
        let mut out: Vec<[i32; 5]> = f.positions.chunks(3).zip(f.uvs.chunks(2)).map(|(p, t)| [p[0], p[1], p[2], t[0], t[1]].map(|v| v.round() as i32)).collect();
        out.sort_unstable();
        out
    };
    let (leaf, root) = (b.build("leaf.dat").unwrap(), b.build("root.dat").unwrap());
    let mut mirrored: Vec<[i32; 5]> = corners(&leaf).into_iter().map(|[x, y, z, u, v]| [-x, y, z, u, v]).collect();
    mirrored.sort_unstable();
    assert_eq!(corners(&root), mirrored);
}

#[test]
fn a_changed_section_is_built_again_once_forgotten() {
    let mut b = GeometryBuilder::new(library(&[]), Default::default());
    b.resolver_mut().register_local(parse_mpd("0 FILE a.dat\n2 24 0 0 0 1 0 0\n"));
    assert_eq!(b.build("a.dat").unwrap().edges.len(), 1);
    b.resolver_mut().register_local(parse_mpd("0 FILE a.dat\n"));
    assert_eq!(b.build("a.dat").unwrap().edges.len(), 1, "cached");
    b.forget("A.DAT");
    assert!(b.build("a.dat").unwrap().edges.is_empty());
}

#[test]
fn unreadable_list_lines_are_counted_and_empty_lists_refused() {
    let maps = Maps::from_texts(Some("e,p,c\n6001,3001,4\n"), Some("id,s,x\n4,LD,4\n4,BL,5\n"), None);
    let skipped = |format, text: &str| convert(format, text, &maps).map(|c| c.skipped);
    assert_eq!(skipped(Format::LdcadBin, "a.dat:[color=4]\nb.dat:[color=4] [count=1]\n"), Ok(1));
    assert_eq!(skipped(Format::Rebrickable, "Part,Color,Quantity\n3001,red,1\n3001,4,1\n"), Ok(1));
    assert_eq!(skipped(Format::PickABrick, "elementId,quantity\n9999,1\n6001,x\n6001,1\n"), Ok(2));
    let item = |inside: &str| format!("<Item><ItemTypeID>P</ItemTypeID>{inside}</Item>");
    let xml = [item("<ItemID>3001</ItemID><ColorID>5</ColorID><Qty>1</Qty>"), item("<ColorID>5</ColorID>"), item("<ItemID>3001</ItemID><ColorID>99</ColorID><Qty>1</Qty>")].concat();
    assert_eq!(skipped(Format::BrickStore, &xml), Ok(2));
    for (format, text) in [(Format::Rebrickable, "a,b\n"), (Format::LdcadBin, "nothing\n")] {
        assert!(matches!(convert(format, text, &maps), Err(ImportError::Bad(_))));
    }
    assert_eq!(convert(Format::Stock, "as it is", &maps).unwrap().csv, "as it is");
    assert_eq!(ImportError::NeedsRebrickable("elements.csv").to_string(), "needs elements.csv of the Rebrickable data");
}
