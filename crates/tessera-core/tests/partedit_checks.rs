//! Every file of `checks/` reports its own problem, and no other.

use tessera_core::partedit::ops::tjunctions;
use tessera_core::partedit::{overlaps, Overlap, PartDoc, Target};

/// Everything the editor would say of the file, as short names, in the order of the file names.
fn found(file: &str) -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/checks").join(file);
    let doc = PartDoc::from_text(&std::fs::read_to_string(path).unwrap());
    // what the library says of the names the files use
    let mut target = |n: &str| match n {
        "tessera-absent.dat" => Target::Missing,
        "4073.dat" => Target::Moved,
        _ => Target::Found,
    };
    let mut out: Vec<String> = Vec::new();
    out.extend(doc.unreadable().iter().map(|_| "Unreadable".to_string()));
    out.extend(doc.validate().iter().chain(&doc.check_references(Some(file), &mut target)).map(|i| format!("{:?}", i.kind)));
    out.extend(tjunctions(&doc, 0.001).iter().map(|_| "TJunction".to_string()));
    out.extend(overlaps(&doc).iter().map(|o| match o {
        Overlap::Duplicate { .. } => "Duplicate".to_string(),
        Overlap::Covering { .. } => "Covering".to_string(),
    }));
    out.extend(doc.validate_header(Some(file)).iter().map(|i| i.code().trim_start_matches("header_issue.").to_string()));
    out
}

const CASES: [(&str, &str); 25] = [
    ("01-unreadable-line", "Unreadable"),
    ("02-zero-length-line", "ZeroLengthLine"),
    ("03-zero-length-conditional", "ZeroLengthConditional"),
    ("04-degenerate-triangle", "DegenerateTriangle"),
    ("05-degenerate-quad", "DegenerateQuad"),
    ("06-concave-quad", "QuadConcave"),
    ("07-non-planar-quad", "QuadNotPlanar"),
    ("08-aligned-corners", "CollinearCorners"),
    ("09-edge-colour", "SurfaceEdgeColour"),
    ("10-same-control-points", "SameControlPoints"),
    ("11-flat-subfile", "FlatMatrix"),
    ("12-missing-subfile", "MissingFile"),
    ("13-renamed-subfile", "MovedFile"),
    ("14-recursive-part", "RecursiveFile"),
    ("15-t-junction", "TJunction"),
    ("16-duplicate-line", "Duplicate"),
    ("17-duplicate-surface", "Duplicate"),
    ("18-duplicate-subfile", "Duplicate"),
    ("19-overlapping-surfaces", "Covering"),
    ("20-header-no-description", "no_description"),
    ("21-header-no-name", "missing_name"),
    ("22-header-name-differs", "name_mismatch"),
    ("23-header-no-author", "missing_author"),
    ("24-header-no-ldraw-org", "missing_org"),
    ("25-header-no-license", "missing_license"),
];

#[test]
fn each_file_has_its_problem_and_no_other() {
    let wrong: Vec<String> = CASES.iter().filter_map(|(file, problem)| {
        let got = found(&format!("{file}.dat"));
        (got != [*problem]).then(|| format!("{file}: {got:?}"))
    }).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_gathered_file_has_them_all() {
    let mut got = found("00-all.dat");
    let mut expected: Vec<String> = CASES[..19].iter().map(|c| c.1.to_string()).collect();
    got.sort();
    expected.sort();
    assert_eq!(got, expected);
}
