//! The parser, MPD sections and the colour table.

mod common;
use tessera_core::colors::DEFAULT_COLOR;
use tessera_core::*;

#[test]
fn parses_sub_file_references() {
    let c = parse_ldraw("1 4 10 20 30 1 0 0 0 1 0 0 0 1 3001.dat");
    match &c[..] {
        [Command::SubFile { color, matrix, file }] => {
            assert_eq!((*color, file.as_str()), (4, "3001.dat"));
            assert_eq!(matrix[..3], [10.0, 20.0, 30.0]);
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn parses_geometry_and_steps_ignores_comments() {
    let c = parse_ldraw("0 // comment\n3 16 0 0 0 1 0 0 0 1 0\n0 STEP");
    assert!(matches!(c[..], [Command::Triangle { .. }, Command::Step]));
}

#[test]
fn keeps_file_names_with_spaces() {
    let c = parse_ldraw("1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\my part.dat");
    assert!(matches!(&c[0], Command::SubFile { file, .. } if file == "s\\my part.dat"));
}

#[test]
fn skips_short_lines() {
    assert!(parse_ldraw("3 16 0 0 0 1 0 0").is_empty());
    assert!(parse_ldraw("1 4 0 0 0 1 0 0 0 1 0 0 0 1").is_empty());
}

#[test]
fn bfc_certify_and_winding_on_one_line() {
    let c = parse_ldraw("0 BFC CERTIFY CCW");
    assert_eq!(
        c,
        vec![Command::Bfc(BfcMeta {
            certified: Some(true),
            winding: Some(Winding::Ccw),
            ..Default::default()
        })]
    );
}

#[test]
fn bfc_cw_nocertify_noclip_invertnext() {
    let c = parse_ldraw("0 BFC CW\n0 BFC NOCERTIFY\n0 BFC NOCLIP\n0 BFC INVERTNEXT");
    let bfc = |m| Command::Bfc(m);
    assert_eq!(
        c,
        vec![
            bfc(BfcMeta { winding: Some(Winding::Cw), ..Default::default() }),
            bfc(BfcMeta { certified: Some(false), ..Default::default() }),
            bfc(BfcMeta { clip: Some(false), ..Default::default() }),
            bfc(BfcMeta { invert_next: true, ..Default::default() }),
        ]
    );
}

#[test]
fn mpd_splits_sections_and_stops_at_nofile() {
    let text = "0 FILE main.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 sub.ldr\n0 FILE sub.ldr\n0 BFC CERTIFY CCW\n3 16 0 0 0 1 0 0 0 1 0\n0 NOFILE\nthis is ignored";
    let f = parse_mpd(text);
    assert_eq!(f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["main.ldr", "sub.ldr"]);
    assert_eq!(f[0].commands.len(), 1);
    assert!(matches!(f[1].commands[..], [Command::Bfc(_), Command::Triangle { .. }]));
}

#[test]
fn mpd_plain_text_is_one_main_file() {
    let f = parse_mpd("1 16 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat");
    assert_eq!((f.len(), f[0].name.as_str()), (1, "main"));
}

#[test]
fn normalizes_names() {
    assert_eq!(normalize_file_name("S\\3001S01.DAT"), "s/3001s01.dat");
}

const SAMPLE: &str = "0 // LDraw config
0 !COLOUR Black  CODE 0 VALUE #1B2A34 EDGE #808080
0 !COLOUR Red  CODE 4 VALUE #B40000 EDGE #333333
0 !COLOUR Trans_Clear  CODE 47 VALUE #FCFCFC EDGE #C1DFF0 ALPHA 128
0 !COLOUR Chrome_Silver  CODE 383 VALUE #CECECE EDGE #9C9C9C CHROME
0 !COLOUR Glow  CODE 21 VALUE #E0FFB0 EDGE #77CC00 ALPHA 250 LUMINANCE 15
0 !COLOUR Linked  CODE 99 VALUE #112233 EDGE 4";

#[test]
fn ldconfig_code_value_edge() {
    let t = parse_ldconfig(SAMPLE);
    let red = &t[&4];
    assert_eq!((red.name.as_str(), red.value, red.edge, red.alpha), ("Red", 0xb40000, 0x333333, 1.0));
}

#[test]
fn ldconfig_alpha_luminance_finish_and_edge_by_code() {
    let t = parse_ldconfig(SAMPLE);
    assert!((t[&47].alpha - 128.0 / 255.0).abs() < 1e-6);
    assert_eq!(t[&21].luminance, Some(15));
    assert_eq!(t[&383].finish, Some(Finish::Chrome));
    assert_eq!(t[&99].edge, 0xb40000);
}

#[test]
fn colour_resolution() {
    let t = parse_ldconfig(SAMPLE);
    let red = resolve_color(&t, 4, DEFAULT_COLOR);
    assert_eq!(resolve_color(&t, 16, red), red);
    let e = resolve_color(&t, 24, red);
    assert_eq!((e.value, e.alpha), (0x333333, 1.0));
    assert_eq!(resolve_color(&t, 0x2ff8800, red).value, 0xff8800);
    assert_eq!(resolve_color(&t, 9999, red), red);
}

// Real library and models; skipped when absent.
use common::lego;

#[test]
fn real_ldconfig() {
    let p = common::ldraw_dir().join("LDConfig.ldr");
    let Ok(text) = std::fs::read_to_string(&p) else { return common::skip("LDConfig.ldr") };
    let t = parse_ldconfig(&text);
    assert!(t.len() > 150, "{} colours", t.len());
    assert_eq!(t[&4].name, "Red");
    assert_eq!(t[&0].value, 0x1b2a34);
}

#[test]
fn real_corvette_mpd() {
    let p = lego("buildinginstructions.js/models/corvette_full.mpd");
    let Ok(text) = std::fs::read_to_string(&p) else { return common::skip("corvette_full.mpd") };
    let files = parse_mpd(&text);
    assert!(files.len() > 10);
    assert_eq!(files[0].name, "corvettec7r.ldr");
    let names: std::collections::HashSet<_> = files.iter().map(|f| normalize_file_name(&f.name)).collect();
    let refs: Vec<_> = files
        .iter()
        .flat_map(|f| &f.commands)
        .filter_map(|c| match c {
            Command::SubFile { file, .. } => Some(normalize_file_name(file)),
            _ => None,
        })
        .collect();
    assert!(refs.iter().any(|r| names.contains(r)));
    assert!(refs.iter().all(|r| [".dat", ".ldr", ".mpd"].iter().any(|e| r.ends_with(e))));
}
