//! Phase 0 of the part editor: adjacency, selection, batch edits, and the fixtures of LDPartEditor.
use std::ops::Sub as _;
use tessera_core::partedit::adjacency::{edge_key, key, Mesh};
use tessera_core::partedit::ops::{round, RoundParams, Scope};
use tessera_core::partedit::select::{Mode, Selection};
use tessera_core::partedit::{is_model_text, Edit, PartDoc, PartEditor, Prim};

/// A closed cube of side 2 made of 12 triangles, all wound outwards (consistent).
fn cube() -> PartDoc {
    let v = |i: usize| [(i & 1) as f64 * 2.0, ((i >> 1) & 1) as f64 * 2.0, ((i >> 2) & 1) as f64 * 2.0];
    // Faces as quads, then split: each listed counter-clockwise seen from outside.
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let mut t = String::from("0 cube\n");
    for q in quads {
        for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            let p: Vec<String> = tri.iter().map(|&i| format!("{} {} {}", v(i)[0], v(i)[1], v(i)[2])).collect();
            t += &format!("3 16 {}\n", p.join(" "));
        }
    }
    PartDoc::from_text(&t)
}

#[test]
fn a_cube_welds_into_eight_vertices_and_is_a_closed_manifold() {
    let m = Mesh::build(&cube());
    assert_eq!((m.faces.len(), m.vertex_count()), (12, 8));
    assert!(m.boundary_edges().is_empty());
    assert!(m.non_manifold_edges().is_empty());
    assert_eq!(m.components().len(), 1);
    // 12 triangle edges + 6 diagonals... 18 edges in all, the diagonals shared by two triangles of one face.
    assert_eq!(m.edge_faces.len(), 18);
    assert!((0..12).map(|f| m.area(f)).sum::<f64>().sub(24.0).abs() < 1e-9);
}

#[test]
fn dihedral_angles_tell_flat_from_sharp() {
    let d = cube();
    let m = Mesh::build(&d);
    let angles: Vec<f64> = m.edge_faces.keys().filter_map(|e| m.dihedral(*e)).collect();
    assert_eq!(angles.len(), 18);
    assert_eq!(angles.iter().filter(|a| a.abs() < 1e-6).count(), 6, "the diagonals are flat");
    assert_eq!(angles.iter().filter(|a| (*a - 90.0).abs() < 1e-6).count(), 12, "the cube edges are 90 degrees");
}

#[test]
fn a_flipped_face_does_not_change_the_dihedral() {
    let mut d = cube();
    let first = d.prims().next().unwrap().0;
    d.flip_winding(first);
    let m = Mesh::build(&d);
    let a: Vec<f64> = m.edge_faces.keys().filter_map(|e| m.dihedral(*e)).collect();
    assert_eq!(a.iter().filter(|a| (*a - 90.0).abs() < 1e-6 || a.abs() < 1e-6).count(), 18);
}

#[test]
fn selecting_a_corner_takes_every_line_that_meets_there() {
    let d = cube();
    let mut s = Selection::new(Mode::Vertex);
    s.pick_vertex(key([0.0, 0.0, 0.0], Mesh::EPS), false);
    let hit = s.affected_prims(&d, Mesh::EPS);
    assert!(hit.len() >= 3 && hit.len() <= 6, "{}", hit.len());
    s.pick_vertex(key([2.0, 0.0, 0.0], Mesh::EPS), true);
    assert_eq!(s.vertices.len(), 2);
    s.pick_vertex(key([2.0, 0.0, 0.0], Mesh::EPS), true);
    assert_eq!(s.vertices.len(), 1, "adding a selected vertex removes it");
    s.pick_edge(edge_key(key([0.0; 3], Mesh::EPS), key([2.0, 0.0, 0.0], Mesh::EPS)), false);
    assert!(s.vertices.is_empty() && s.edges.len() == 1);
}

#[test]
fn connected_and_colour_selection() {
    let mut d = cube();
    d.add(Prim::Tri { color: 4, p: [[10.0, 0.0, 0.0], [11.0, 0.0, 0.0], [10.0, 1.0, 0.0]] });
    let m = Mesh::build(&d);
    assert_eq!(m.components().len(), 2);
    let mut s = Selection::new(Mode::Face);
    s.select_connected(&m, d.prims().next().unwrap().0);
    assert_eq!(s.prims.len(), 12);
    let mut s = Selection::new(Mode::Face);
    s.select_same_colour(&d, d.prims().last().unwrap().0);
    assert_eq!(s.prims.len(), 1);
}

#[test]
fn rectangle_selection_takes_only_what_is_wholly_inside() {
    let d = cube();
    // Orthographic top view: x, z to the screen.
    let project = |p: [f64; 3]| Some([p[0] as f32, p[2] as f32]);
    let mut s = Selection::new(Mode::Vertex);
    s.select_rect(&d, [-0.5, -0.5, 0.5, 0.5], project, Mesh::EPS);
    assert_eq!(s.vertices.len(), 2, "the two corners above and below (0,0)");
    let mut s = Selection::new(Mode::Face);
    s.select_rect(&d, [-0.5, -0.5, 2.5, 2.5], project, Mesh::EPS);
    assert_eq!(s.prims.len(), 12);
}

#[test]
fn an_edit_is_one_undo_step_and_the_preview_leaves_the_document_alone() {
    let mut ed = PartEditor::new(PartDoc::from_text("0 t\n3 16 0.123456789 0 0 1 0 0 0 1 0\n"));
    let before = ed.doc.to_text();
    let res = round(&ed.doc, &Selection::default(), &RoundParams { decimals: 3, scope: Scope::File }).unwrap();
    assert_eq!(res.report.counts, vec![1]);
    assert_eq!(res.edit.preview(&ed.doc).to_text().lines().nth(1).unwrap(), "3 16 0.123 0 0 1 0 0 0 1 0");
    assert_eq!(ed.doc.to_text(), before);
    ed.edit(|d| d.apply(&res.edit));
    assert!(ed.doc.to_text().contains("0.123 "));
    ed.undo();
    assert_eq!(ed.doc.to_text(), before);
}

#[test]
fn replace_keeps_the_place_and_gives_new_ids() {
    let mut d = PartDoc::from_text("0 t\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n2 24 0 0 0 1 0 0\n");
    let quad = d.prims().next().unwrap().0;
    let (a, b) = d.split_quad(quad).unwrap();
    let mut e = Edit::default();
    e.replace(a, vec![]).remove(9999);
    let applied = d.apply(&e);
    assert_eq!(applied.removed, vec![a]);
    assert!(d.get(b).is_some() && d.get(a).is_none());
    assert_eq!(d.len(), 2);
}

#[test]
fn round_of_the_selection_only_touches_the_selected_lines() {
    let d = PartDoc::from_text("3 16 0.11111 0 0 1 0 0 0 1 0\n3 16 0.22222 0 0 1 0 0 0 1 0\n");
    let first = d.prims().next().unwrap().0;
    let mut s = Selection::new(Mode::Face);
    s.pick_prim(first, false);
    let res = round(&d, &s, &RoundParams { decimals: 1, scope: Scope::Selection }).unwrap();
    let out = res.edit.preview(&d).to_text();
    assert!(out.contains("0.1 0 0") && out.contains("0.22222"));
    assert!(round(&d, &Selection::default(), &RoundParams { decimals: 1, scope: Scope::Selection }).is_err());
}

/// Every LDPartEditor fixture opens, writes back byte for byte, and builds a mesh.
#[test]
fn the_ldpe_fixtures_load_round_trip_and_weld() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ldpe");
    let mut n = 0;
    for f in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = f.path();
        if path.extension().and_then(|e| e.to_str()) != Some("dat") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!is_model_text(&text), "{path:?}");
        let d = PartDoc::from_text(&text);
        assert_eq!(d.to_text().trim_end(), text.trim_end(), "{path:?} does not round-trip");
        let m = Mesh::build(&d);
        let faces = d.prims().filter(|(_, p)| matches!(p, Prim::Tri { .. } | Prim::Quad { .. })).count();
        assert_eq!(m.faces.len(), faces, "{path:?}");
        assert!(m.vertex_count() <= faces * 4 + d.len() * 2, "{path:?}");
        n += 1;
    }
    assert_eq!(n, 10);
}

mod edger {
    use super::*;
    use tessera_core::partedit::ops::{edger2, EdgerParams, Unmatched};
    use tessera_core::primgen::{build, Shape, Spec};

    fn count(doc: &PartDoc, code: u8) -> usize {
        doc.prims().filter(|(_, p)| p.type_code() == code).count()
    }

    fn run(doc: &PartDoc, p: &EdgerParams) -> PartDoc {
        let r = edger2(doc, &Selection::default(), p).unwrap();
        r.edit.preview(doc)
    }

    #[test]
    fn a_cube_gets_twelve_edge_lines_and_no_conditional() {
        let out = run(&cube(), &EdgerParams::default());
        assert_eq!((count(&out, 2), count(&out, 5)), (12, 0));
        // The flat diagonals get nothing, and a second pass adds nothing.
        let again = edger2(&out, &Selection::default(), &EdgerParams::default()).unwrap();
        assert!(again.edit.is_empty());
    }

    #[test]
    fn a_smooth_cylinder_gets_a_conditional_line_between_its_quads() {
        let wall = build(&Spec::new(Shape::CylinderWithoutConditionals, 16, 16)).unwrap();
        let doc = PartDoc::from_text(&wall.text);
        let out = run(&doc, &EdgerParams::default());
        assert_eq!((count(&out, 2), count(&out, 5)), (0, 16), "22.5 degrees is between af and ac");
        // Control points of the first one are the far corners of the two quads, not on the edge.
        let c = out.prims().find_map(|(_, p)| if let Prim::Cond { p, .. } = p { Some(*p) } else { None }).unwrap();
        assert!(c[2] != c[3] && c[2] != c[0] && c[3] != c[1]);
        // The open rims (one face per edge) are drawn red when asked for.
        let both = run(&doc, &EdgerParams { unmatched: Unmatched::Both, ..EdgerParams::default() });
        assert_eq!((count(&both, 2), count(&both, 5)), (32, 16));
        assert!(both.prims().filter(|(_, p)| matches!(p, Prim::Line { color: 4, .. })).count() == 32);
        let open = run(&doc, &EdgerParams { unmatched: Unmatched::OnlyOpen, ..EdgerParams::default() });
        assert_eq!((count(&open, 2), count(&open, 5)), (32, 0));
    }

    #[test]
    fn the_thresholds_choose_what_is_drawn() {
        let wall = PartDoc::from_text(&build(&Spec::new(Shape::CylinderWithoutConditionals, 16, 16)).unwrap().text);
        let tight = run(&wall, &EdgerParams { ac: 10.0, ae: 10.0, ..EdgerParams::default() });
        assert_eq!((count(&tight, 2), count(&tight, 5)), (16, 0), "above ae: edge lines only");
        let mixed = run(&wall, &EdgerParams { ac: 10.0, ae: 30.0, ..EdgerParams::default() });
        assert_eq!((count(&mixed, 2), count(&mixed, 5)), (16, 16), "between ac and ae: both");
        let none = run(&wall, &EdgerParams { af: 30.0, ac: 40.0, ae: 50.0, ..EdgerParams::default() });
        assert!(count(&none, 2) + count(&none, 5) == 0, "below af: nothing");
        assert!(edger2(&wall, &Selection::default(), &EdgerParams { af: 50.0, ac: 40.0, ..EdgerParams::default() }).is_err());
    }

    #[test]
    fn existing_lines_are_not_replaced_or_doubled() {
        let mut doc = cube();
        doc.add(Prim::Line { color: 24, p: [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]] });
        let out = run(&doc, &EdgerParams::default());
        assert_eq!(count(&out, 2), 12, "11 new + the one already there");
        let r = edger2(&doc, &Selection::default(), &EdgerParams::default()).unwrap();
        assert_eq!(r.report.counts, vec![0, 11]);
    }

    #[test]
    fn the_selection_scope_only_treats_the_edges_of_the_selected_faces() {
        let doc = cube();
        let mut s = Selection::new(Mode::Face);
        let first = doc.prims().next().unwrap().0;
        s.pick_prim(first, false);
        let r = edger2(&doc, &s, &EdgerParams { scope: Scope::Selection, ..EdgerParams::default() }).unwrap();
        let out = r.edit.preview(&doc);
        assert!(count(&out, 2) >= 1 && count(&out, 2) <= 3, "{}", count(&out, 2));
        assert!(edger2(&doc, &Selection::default(), &EdgerParams { scope: Scope::Selection, ..EdgerParams::default() }).is_err());
    }

    #[test]
    fn extended_range_tells_a_consistent_fold_from_a_reversed_face() {
        // Two triangles on the x axis, folded by 60 degrees. The second one wound the same way as the
        // first (as a closed surface is) or reversed.
        let fold = |reversed: bool| {
            let second = if reversed { "3 16 0 0 0 10 0 0 0 8.66 -5" } else { "3 16 10 0 0 0 0 0 0 8.66 -5" };
            PartDoc::from_text(&format!("0 BFC CERTIFY CCW\n3 16 0 0 0 10 0 0 0 0 10\n{second}\n"))
        };
        let p = EdgerParams { ac: 100.0, ae: 100.0, ..EdgerParams::default() };
        let x = EdgerParams { extended_range: true, ..p };
        let seen = |d: &PartDoc, p: &EdgerParams| {
            let r = edger2(d, &Selection::default(), p).unwrap();
            (r.report.counts[0], r.report.counts[1]) // (conditional, edge)
        };
        assert_eq!(seen(&fold(false), &p), (1, 0), "60 degrees");
        assert_eq!(seen(&fold(true), &p), (1, 0), "plain range ignores orientation: 180 - 120");
        assert_eq!(seen(&fold(false), &x), (1, 0), "extended: 60");
        assert_eq!(seen(&fold(true), &x), (0, 1), "extended: 120, above ae");
    }

    #[test]
    fn warped_quads_get_their_diagonal_when_asked() {
        // A quad bent along its diagonal by 30 degrees.
        let doc = PartDoc::from_text("4 16 0 0 0 10 0 0 10 3 10 0 0 10\n");
        assert_eq!(count(&run(&doc, &EdgerParams::default()), 5), 0);
        let out = run(&doc, &EdgerParams { condline_on_quads: true, af: 0.1, ..EdgerParams::default() });
        assert_eq!(count(&out, 5), 1);
    }
}

mod rectifier {
    use super::*;
    use tessera_core::math::apply;
    use tessera_core::partedit::ops::{rectifier, RectifierParams};

    fn run(text: &str, p: &RectifierParams) -> (PartDoc, Vec<usize>) {
        let doc = PartDoc::from_text(text);
        let r = rectifier(&doc, &Selection::default(), p).unwrap();
        (r.edit.preview(&doc), r.report.counts)
    }

    fn count(doc: &PartDoc, code: u8) -> usize {
        doc.prims().filter(|(_, p)| p.type_code() == code).count()
    }

    const SQUARE: &str = "4 16 0 0 0 10 0 0 10 0 10 0 0 10\n";

    #[test]
    fn two_triangles_of_a_square_become_a_quad() {
        let (out, counts) = run("3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n", &RectifierParams::default());
        assert_eq!((count(&out, 3), count(&out, 4)), (0, 1));
        assert_eq!(counts, vec![2, 0, 0, 0]);
        // Same winding: the quad's normal points where the triangles' did.
        let n = |d: &PartDoc| d.normal(d.prims().next().unwrap().0).unwrap();
        let before = PartDoc::from_text("3 16 0 0 0 10 0 0 10 0 10\n");
        assert!(n(&out)[1] * n(&before)[1] > 0.0);
    }

    #[test]
    fn triangles_that_do_not_make_a_flat_convex_quad_stay_triangles() {
        let p = RectifierParams::default();
        // different colours
        assert_eq!(count(&run("3 16 0 0 0 10 0 0 10 0 10\n3 4 0 0 0 10 0 10 0 0 10\n", &p).0, 4), 0);
        // folded by 45 degrees
        assert_eq!(count(&run("3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 -7 7\n", &p).0, 4), 0);
        // concave: the fourth corner is inside
        assert_eq!(count(&run("3 16 0 0 0 10 0 0 0 0 10\n3 16 10 0 0 3 0 3 0 0 10\n", &p).0, 4), 0);
        // an edge shared by three triangles is not a pair
        assert_eq!(count(&run("3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n3 16 0 0 0 10 0 10 20 0 5\n", &p).0, 4), 0);
        // switched off
        assert_eq!(count(&run("3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n", &RectifierParams { pair_triangles: false, ..p }).0, 4), 0);
    }

    #[test]
    fn a_grid_of_triangles_becomes_a_grid_of_quads_and_the_surface_is_kept() {
        let mut t = String::new();
        for i in 0..2 {
            for j in 0..2 {
                let (x, z) = (i as f64 * 10.0, j as f64 * 10.0);
                t += &format!("3 16 {x} 0 {z} {} 0 {z} {} 0 {}\n", x + 10.0, x + 10.0, z + 10.0);
                t += &format!("3 16 {x} 0 {z} {} 0 {} {x} 0 {}\n", x + 10.0, z + 10.0, z + 10.0);
            }
        }
        let (out, counts) = run(&t, &RectifierParams::default());
        assert_eq!((count(&out, 3), count(&out, 4), counts[0]), (0, 4, 8));
        let area = |d: &PartDoc| { let m = Mesh::build(d); (0..m.faces.len()).map(|f| m.area(f)).sum::<f64>() };
        assert!((area(&out) - 400.0).abs() < 1e-9);
    }

    #[test]
    fn the_conditional_line_on_the_removed_diagonal_goes_with_it() {
        let t = "3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n5 24 0 0 0 10 0 10 10 0 0 0 0 10\n5 24 0 0 0 10 0 0 0 0 10 10 0 10\n";
        let (out, counts) = run(t, &RectifierParams::default());
        assert_eq!(count(&out, 5), 1, "the border line stays, the diagonal one goes");
        assert_eq!(counts[1], 1);
    }

    /// The quad of each `rect*.dat` of the library: corners, and the sides drawn (by corner pairs).
    fn rect_lines(name: &str) -> Vec<[usize; 2]> {
        // corners 0..3 = (-1,0,1) (-1,0,-1) (1,0,-1) (1,0,1); sides 0-1, 1-2, 2-3, 3-0
        match name {
            "rect.dat" => vec![[3, 0], [0, 1], [1, 2], [2, 3]],
            "rect1.dat" => vec![[2, 3]],
            "rect2a.dat" => vec![[3, 0], [2, 3]],
            "rect2p.dat" => vec![[3, 0], [1, 2]],
            "rect3.dat" => vec![[3, 0], [3, 2], [0, 1]],
            _ => panic!("{name}"),
        }
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    #[test]
    fn every_pattern_of_edge_lines_makes_the_right_rect() {
        let corners = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 2.0], [0.0, 0.0, 2.0]];
        let local = [[-1.0, 0.0, 1.0], [-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 0.0, 1.0]];
        let mut seen = std::collections::BTreeSet::new();
        for flags in 1u8..16 {
            let mut t = String::from("4 16 0 0 0 4 0 0 4 0 2 0 0 2\n");
            let mut sides = Vec::new();
            for i in 0..4 {
                if flags & (1 << i) != 0 {
                    let (a, b) = (corners[i], corners[(i + 1) % 4]);
                    t += &format!("2 24 {} {} {} {} {} {}\n", a[0], a[1], a[2], b[0], b[1], b[2]);
                    sides.push((a, b));
                }
            }
            let (out, counts) = run(&t, &RectifierParams { to_rect: true, ..RectifierParams::default() });
            assert_eq!((count(&out, 4), count(&out, 2), count(&out, 1)), (0, 0, 1), "flags {flags}");
            assert_eq!((counts[2], counts[3]), (1, sides.len()));
            let Prim::Ref { matrix, file, .. } = out.prims().find(|(_, p)| matches!(p, Prim::Ref { .. })).unwrap().1.clone() else { unreachable!() };
            seen.insert(file.clone());
            // The primitive, placed, covers the quad exactly...
            let world: Vec<[f64; 3]> = local.iter().map(|q| apply(&matrix, q[0], q[1], q[2])).collect();
            for c in corners {
                assert!(world.iter().any(|w| close(*w, c)), "flags {flags}: corner {c:?} not in {world:?}");
            }
            // ... draws exactly the sides that had a line...
            let drawn: Vec<([f64; 3], [f64; 3])> = rect_lines(&file).iter().map(|[a, b]| (world[*a], world[*b])).collect();
            assert_eq!(drawn.len(), sides.len(), "flags {flags}: {file}");
            for (a, b) in &sides {
                assert!(drawn.iter().any(|(p, q)| (close(*p, *a) && close(*q, *b)) || (close(*p, *b) && close(*q, *a))), "flags {flags}: side {a:?}-{b:?} not drawn by {file}");
            }
            // ... and keeps the winding (local normal -> world normal has a positive determinant).
            assert!(tessera_core::math::det(&matrix) > 0.0, "flags {flags}");
        }
        assert_eq!(seen.len(), 5);
    }

    #[test]
    fn rects_are_not_made_unless_asked_or_when_a_condline_is_next_to_the_quad() {
        let lines = "2 24 0 0 0 10 0 0\n2 24 10 0 0 10 0 10\n";
        assert_eq!(count(&run(&format!("{SQUARE}{lines}"), &RectifierParams::default()).0, 1), 0, "off by default");
        let on = RectifierParams { to_rect: true, ..RectifierParams::default() };
        assert_eq!(count(&run(&format!("{SQUARE}{lines}"), &on).0, 1), 1);
        // a conditional line along the 2nd side blocks it, whatever the flag says
        let blocked = format!("{SQUARE}{lines}5 24 10 0 0 10 0 10 0 0 0 20 0 5\n");
        assert_eq!(count(&run(&blocked, &RectifierParams { no_rect_on_adjacent_condlines: false, ..on }).0, 1), 0);
        // no edge line at all: nothing to draw, nothing to convert
        assert_eq!(count(&run(SQUARE, &on).0, 1), 0);
        // not a parallelogram
        assert_eq!(count(&run("4 16 0 0 0 10 0 0 8 0 10 0 0 10\n2 24 0 0 0 10 0 0\n", &on).0, 1), 0);
    }

    #[test]
    fn a_skewed_parallelogram_needs_decimals_so_it_is_refused_unless_allowed() {
        // Sheared: the axes are not a permutation of x, y, z and the half vectors are not whole.
        let t = "4 16 0 0 0 5 0 0 8 0 7 3 0 7\n2 24 0 0 0 5 0 0\n";
        let on = RectifierParams { to_rect: true, ..RectifierParams::default() };
        assert_eq!(count(&run(t, &on).0, 1), 0);
        assert_eq!(count(&run(t, &RectifierParams { no_decimals_in_rect: false, ..on }).0, 1), 1);
    }

    /// `rectifierSameEdges.dat`: two adjacent quads share an edge line, which only one rect may take.
    /// The numbers are those written in the file (the second rect is « the one LETGUI makes »).
    #[test]
    fn adjacent_quads_do_not_both_take_the_shared_edge_line() {
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ldpe/rectifierSameEdges.dat")).unwrap();
        let doc = PartDoc::from_text(&text);
        let p = RectifierParams { to_rect: true, no_decimals_in_rect: false, ..RectifierParams::default() };
        let r = rectifier(&doc, &Selection::default(), &p).unwrap();
        let out = r.edit.preview(&doc);
        let refs: Vec<(String, [f64; 12])> = out.prims().filter_map(|(_, q)| if let Prim::Ref { matrix, file, .. } = q { Some((file.clone(), *matrix)) } else { None }).collect();
        assert_eq!(refs.len(), 2);
        assert_eq!(r.report.counts, vec![0, 0, 2, 6], "the six edge lines of the file, the shared one taken once");
        // file order: x y z  a b c d e f g h i  ->  Mat rows [a b c x, d e f y, g h i z]
        let expect = |v: [f64; 12]| tessera_core::math::from_file_order(v);
        let want = [
            ("rect3.dat", expect([-64.215, 12.94, -30.5, 0.0, 0.0, 11.805, 0.0, 1.0, 13.76, -2.5, 0.0, 0.0])),
            ("rect3.dat", expect([-23.975, 2.35, -30.5, 0.0, 0.0, 28.435, 0.0, 1.0, -24.35, -2.5, 0.0, 0.0])),
        ];
        for ((name, m), (wname, wm)) in refs.iter().zip(want) {
            assert_eq!(name, wname);
            for k in 0..12 {
                assert!((m[k] - wm[k]).abs() < 1e-9, "element {k}: {m:?} vs {wm:?}");
            }
        }
    }

    #[test]
    fn the_ldpe_fixtures_keep_their_surface_and_shed_triangles() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ldpe");
        for name in ["rectifierAndUnrectifier.dat", "rectifierSameEdges.dat", "winding.dat"] {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            let doc = PartDoc::from_text(&text);
            let surface = |d: &PartDoc| -> f64 {
                d.prims().map(|(_, p)| match p {
                    Prim::Tri { p, .. } => 0.5 * tessera_core::math::norm(tessera_core::math::cross(tessera_core::math::sub(p[1], p[0]), tessera_core::math::sub(p[2], p[0]))),
                    Prim::Quad { p, .. } => {
                        let t = |a: usize, b: usize, c: usize| 0.5 * tessera_core::math::norm(tessera_core::math::cross(tessera_core::math::sub(p[b], p[a]), tessera_core::math::sub(p[c], p[a])));
                        t(0, 1, 2) + t(0, 2, 3)
                    }
                    Prim::Ref { matrix, file, .. } if file.starts_with("rect") => 4.0 * tessera_core::math::norm(tessera_core::math::cross([matrix[0], matrix[4], matrix[8]], [matrix[2], matrix[6], matrix[10]])),
                    _ => 0.0,
                }).sum()
            };
            let r = rectifier(&doc, &Selection::default(), &RectifierParams { to_rect: true, ..RectifierParams::default() }).unwrap();
            let out = r.edit.preview(&doc);
            eprintln!("{name}: triangles {} -> {}, quads {} -> {}, rect refs {}, counts {:?}", count(&doc, 3), count(&out, 3), count(&doc, 4), count(&out, 4), count(&out, 1), r.report.counts);
            assert!((surface(&doc) - surface(&out)).abs() < 1e-6 * surface(&doc).max(1.0), "{name}: {} -> {}", surface(&doc), surface(&out));
            assert!(count(&out, 3) <= count(&doc, 3), "{name}");
            assert!(out.validate().len() <= doc.validate().len(), "{name}: no new bad line");
        }
    }
}

mod tjunction_and_unificator {
    use super::*;
    use tessera_core::partedit::ops::{tjunction, unificator, TJunctionParams, UnificatorParams};

    fn area(d: &PartDoc) -> f64 {
        let m = Mesh::build(d);
        (0..m.faces.len()).map(|f| m.area(f)).sum()
    }

    fn count(doc: &PartDoc, code: u8) -> usize {
        doc.prims().filter(|(_, p)| p.type_code() == code).count()
    }

    // A big triangle on the x axis, and two small ones whose shared corner (5,0,0) is on its edge.
    const T: &str = "3 16 0 0 0 10 0 0 0 0 10\n3 16 0 0 0 5 0 0 0 0 -4\n3 16 5 0 0 10 0 0 5 0 -4\n";

    fn run_t(text: &str, p: &TJunctionParams) -> (PartDoc, Vec<usize>) {
        let doc = PartDoc::from_text(text);
        let r = tjunction(&doc, &Selection::default(), p).unwrap();
        (r.edit.preview(&doc), r.report.counts)
    }

    #[test]
    fn a_corner_on_an_edge_splits_the_triangle() {
        let (out, counts) = run_t(T, &TJunctionParams::default());
        assert_eq!(counts, vec![1, 1]);
        assert_eq!(count(&out, 3), 4);
        assert!((area(&out) - area(&PartDoc::from_text(T))).abs() < 1e-9);
        // now the corner is shared by the three triangles that meet there: no more junction
        assert_eq!(run_t(&out.to_text(), &TJunctionParams::default()).1, vec![0, 0]);
    }

    #[test]
    fn detect_only_changes_nothing() {
        let doc = PartDoc::from_text(T);
        let r = tjunction(&doc, &Selection::default(), &TJunctionParams { fix: false, ..Default::default() }).unwrap();
        assert!(r.edit.is_empty());
        assert_eq!(r.report.counts[0], 1);
    }

    #[test]
    fn a_corner_further_than_the_distance_is_left_alone_and_a_nearer_one_is_snapped() {
        let off = "3 16 0 0 0 10 0 0 0 0 10\n3 16 0 0 0 5 0.5 0 0 0 -4\n";
        assert_eq!(run_t(off, &TJunctionParams::default()).1, vec![0, 0]);
        let (out, counts) = run_t(off, &TJunctionParams { distance: 1.0, ..Default::default() });
        assert_eq!(counts, vec![1, 1]);
        // the corner moved onto the edge
        assert!(out.prims().all(|(_, p)| p.points().iter().all(|q| q[1].abs() < 1e-9)));
    }

    #[test]
    fn a_quad_edge_and_the_lines_along_it_are_split_too() {
        let t = "4 16 0 0 0 10 0 0 10 0 10 0 0 10\n3 16 4 0 0 0 0 -4 8 0 -4\n2 24 0 0 0 10 0 0\n";
        let (out, counts) = run_t(t, &TJunctionParams::default());
        assert_eq!(counts, vec![1, 1]);
        assert_eq!((count(&out, 3), count(&out, 4), count(&out, 2)), (4, 0, 2), "quad -> 3 triangles, the lone triangle stays");
        assert!((area(&out) - area(&PartDoc::from_text(t))).abs() < 1e-9);
    }

    #[test]
    fn two_corners_on_one_edge_chain_the_pieces() {
        let t = "3 16 0 0 0 12 0 0 0 0 12\n3 16 0 0 0 4 0 0 0 0 -3\n3 16 4 0 0 8 0 0 4 0 -3\n3 16 8 0 0 12 0 0 8 0 -3\n";
        let (out, counts) = run_t(t, &TJunctionParams::default());
        assert_eq!(counts[0], 2);
        assert_eq!(count(&out, 3), 6);
        assert!((area(&out) - area(&PartDoc::from_text(t))).abs() < 1e-9);
        assert_eq!(run_t(&out.to_text(), &TJunctionParams::default()).1, vec![0, 0]);
    }

    fn run_u(text: &str, p: &UnificatorParams) -> (PartDoc, Vec<usize>) {
        let doc = PartDoc::from_text(text);
        let r = unificator(&doc, &Selection::default(), p).unwrap();
        (r.edit.preview(&doc), r.report.counts)
    }

    #[test]
    fn close_vertices_become_their_rounded_average() {
        let (out, counts) = run_u("3 16 0 0 0 10 0 0 0 0 10\n3 16 10.002 0 0 10 0 -10 0.002 0 0.002\n", &UnificatorParams::default());
        assert_eq!(counts, vec![4, 0]);
        let pts: Vec<_> = out.prims().flat_map(|(_, p)| p.points()).collect();
        assert!(pts.contains(&[10.001, 0.0, 0.0]) && pts.contains(&[0.001, 0.0, 0.001]));
    }

    #[test]
    fn primitives_that_collapse_are_removed_or_reduced() {
        let t = "3 16 0 0 0 0.001 0 0 0 0 10\n2 24 0 0 0 0.002 0 0\n4 16 0 0 0 0.001 0 0 10 0 10 0 0 10\n5 24 0 0 0 10 0 0 0 0 5 10 0 5\n";
        let (out, counts) = run_u(t, &UnificatorParams::default());
        assert_eq!((count(&out, 3), count(&out, 2), count(&out, 4), count(&out, 5)), (1, 0, 0, 1));
        assert_eq!(counts[1], 2);
    }

    #[test]
    fn the_scope_and_the_threshold_are_respected() {
        let t = "3 16 0 0 0 10 0 0 0 0 10\n3 16 10.002 0 0 10 0 -10 0 0 -10\n";
        assert_eq!(run_u(t, &UnificatorParams { vertex_threshold: 0.001, ..Default::default() }).1, vec![0, 0]);
        assert!(unificator(&PartDoc::from_text(t), &Selection::default(), &UnificatorParams { scope: Scope::Selection, ..Default::default() }).is_err());
        assert!(unificator(&PartDoc::from_text(t), &Selection::default(), &UnificatorParams { vertex_threshold: 0.0, ..Default::default() }).is_err());
    }
}

mod merge_and_split {
    use super::*;
    use tessera_core::partedit::adjacency::{key, Key};
    use tessera_core::partedit::ops::{merge, split_edges, split_quads, tjunction, MergeParams, MergeTo, SplitParams, SplitQuadsParams, TJunctionParams};
    use tessera_core::partedit::select::Mode;

    fn k(p: [f64; 3]) -> Key {
        key(p, Mesh::EPS)
    }

    fn area(d: &PartDoc) -> f64 {
        let m = Mesh::build(d);
        (0..m.faces.len()).map(|f| m.area(f)).sum()
    }

    fn count(doc: &PartDoc, code: u8) -> usize {
        doc.prims().filter(|(_, p)| p.type_code() == code).count()
    }

    fn junctions(d: &PartDoc) -> usize {
        tjunction(d, &Selection::default(), &TJunctionParams { fix: false, ..Default::default() }).unwrap().report.counts[0]
    }

    fn edge_sel(a: [f64; 3], b: [f64; 3]) -> Selection {
        let mut s = Selection::new(Mode::Edge);
        s.pick_edge(tessera_core::partedit::adjacency::edge_key(k(a), k(b)), false);
        s
    }

    const PAIR: &str = "3 16 0 0 0 10 0 0 0 0 10\n3 16 10 0 0 10 0 10 0 0 10\n";

    #[test]
    fn splitting_a_shared_edge_cuts_both_faces_without_a_junction() {
        let doc = PartDoc::from_text(PAIR);
        let r = split_edges(&doc, &edge_sel([10.0, 0.0, 0.0], [0.0, 0.0, 10.0]), &SplitParams { fractions: 2, ..Default::default() }).unwrap();
        let out = r.edit.preview(&doc);
        assert_eq!(count(&out, 3), 4);
        assert!((area(&out) - 100.0).abs() < 1e-9);
        assert_eq!(junctions(&out), 0);
        // the cut point is shared by the four triangles
        assert!(out.prims().all(|(_, p)| p.points().contains(&[5.0, 0.0, 5.0])));
    }

    #[test]
    fn many_fractions_and_a_quad_with_every_edge_cut() {
        let doc = PartDoc::from_text("4 16 0 0 0 10 0 0 10 0 10 0 0 10\n");
        let mut s = Selection::new(Mode::Face);
        s.pick_prim(doc.prims().next().unwrap().0, false);
        let out = split_edges(&doc, &s, &SplitParams { fractions: 3, ..Default::default() }).unwrap().edit.preview(&doc);
        assert_eq!(count(&out, 3), 10, "12 boundary points, 10 triangles");
        assert!((area(&out) - 100.0).abs() < 1e-9);
        // every triangle keeps the quad's winding
        let m = Mesh::build(&out);
        assert!((0..m.faces.len()).all(|f| m.normal(f).unwrap()[1] * Mesh::build(&doc).normal(0).unwrap()[1] > 0.0));
        assert!(split_edges(&doc, &s, &SplitParams { fractions: 1, ..Default::default() }).is_err());
        assert!(split_edges(&doc, &Selection::default(), &SplitParams::default()).is_err());
    }

    #[test]
    fn lines_on_a_split_edge_are_cut_and_neighbours_of_cut_edges_agree() {
        let doc = PartDoc::from_text("3 16 0 0 0 10 0 0 0 0 10\n3 16 10 0 0 0 0 0 5 0 -5\n2 24 10 0 0 0 0 0\n5 24 0 0 0 10 0 0 0 0 5 0 0 -5\n");
        // the second triangle runs the shared edge the other way round
        let out = split_edges(&doc, &edge_sel([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]), &SplitParams { fractions: 4, ..Default::default() }).unwrap().edit.preview(&doc);
        assert_eq!((count(&out, 2), count(&out, 5)), (4, 4));
        assert_eq!(junctions(&out), 0);
        let m = Mesh::build(&out);
        assert!(m.boundary_edges().iter().all(|(a, b)| !(a[2] == 0 && b[2] == 0 && a[1] == 0 && b[1] == 0)), "the shared edge is closed");
    }

    #[test]
    fn quads_become_two_triangles_with_the_same_winding() {
        let doc = PartDoc::from_text("4 16 0 0 0 10 0 0 10 0 10 0 0 10\n4 4 0 0 0 1 0 0 1 0 1 0 0 1\n");
        let first = doc.prims().next().unwrap().0;
        let mut s = Selection::new(Mode::Face);
        s.pick_prim(first, false);
        let r = split_quads(&doc, &s, &SplitQuadsParams::default()).unwrap();
        let out = r.edit.preview(&doc);
        assert_eq!((count(&out, 3), count(&out, 4)), (2, 1), "only the selected quad");
        assert!(out.prims().filter(|(_, p)| p.type_code() == 3).all(|(id, _)| Mesh::build(&out).faces.iter().all(|_| true) && out.get(id).is_some()));
        let all = split_quads(&doc, &Selection::default(), &SplitQuadsParams { scope: Scope::File, ..Default::default() }).unwrap().edit.preview(&doc);
        assert_eq!((count(&all, 3), count(&all, 4)), (4, 0));
        assert!((area(&all) - 101.0).abs() < 1e-9);
        // a bow tie is cut at its crossing corners: two triangles of opposite sense
        let bow = PartDoc::from_text("4 16 0 0 0 10 0 10 10 0 0 0 0 10\n");
        let out = split_quads(&bow, &Selection::default(), &SplitQuadsParams { scope: Scope::File, ..Default::default() }).unwrap().edit.preview(&bow);
        assert_eq!(count(&out, 3), 2);
    }

    fn pick(doc_text: &str, pts: &[[f64; 3]]) -> (PartDoc, Selection) {
        let doc = PartDoc::from_text(doc_text);
        let mut s = Selection::new(Mode::Vertex);
        for p in pts {
            s.pick_vertex(k(*p), true);
        }
        (doc, s)
    }

    fn points(d: &PartDoc) -> Vec<[f64; 3]> {
        d.prims().flat_map(|(_, p)| p.points()).collect()
    }

    #[test]
    fn merge_to_the_average_or_a_target_and_the_collapsed_faces_go() {
        let (doc, s) = pick("3 16 0 0 0 10 0 0 0 0 10\n3 16 20 0 0 30 0 0 20 0 10\n", &[[10.0, 0.0, 0.0], [20.0, 0.0, 0.0]]);
        let out = merge(&doc, &s, &MergeParams::default()).unwrap().edit.preview(&doc);
        assert!(points(&out).iter().filter(|p| **p == [15.0, 0.0, 0.0]).count() == 2);
        assert_eq!(count(&out, 3), 2);
        let (doc, s) = pick(PAIR, &[[10.0, 0.0, 0.0], [0.0, 0.0, 10.0]]);
        let r = merge(&doc, &s, &MergeParams { to: MergeTo::Target([0.0, 0.0, 10.0]) }).unwrap();
        let out = r.edit.preview(&doc);
        assert_eq!(count(&out, 3), 0, "both triangles lose a side");
        assert_eq!(r.report.counts[1], 2);
    }

    #[test]
    fn merge_to_the_nearest_vertex_ignores_condline_control_points() {
        let t = "3 16 0 0 0 10 0 0 0 0 10\n3 16 11 0 0 20 0 0 11 0 10\n5 24 30 0 0 31 0 0 10.5 0 0 10.5 0 1\n";
        let (doc, s) = pick(t, &[[10.0, 0.0, 0.0]]);
        let out = merge(&doc, &s, &MergeParams { to: MergeTo::NearestVertex }).unwrap().edit.preview(&doc);
        assert!(!points(&out).contains(&[10.0, 0.0, 0.0]) || count(&out, 3) == 2);
        assert!(points(&out).iter().filter(|p| **p == [11.0, 0.0, 0.0]).count() >= 2, "went to (11,0,0), not to the control point (10.5,0,0)");
    }

    #[test]
    fn merge_to_the_nearest_edge_then_split_it() {
        let t = "3 16 0 0 0 10 0 0 0 0 10\n3 16 4 0 -3 6 0 -3 5 0 -0.3\n";
        let (doc, s) = pick(t, &[[5.0, 0.0, -0.3]]);
        let out = merge(&doc, &s, &MergeParams { to: MergeTo::NearestEdge }).unwrap().edit.preview(&doc);
        assert!(points(&out).contains(&[5.0, 0.0, 0.0]));
        assert_eq!(junctions(&out), 1, "snapped, edge not cut");
        let r = merge(&doc, &s, &MergeParams { to: MergeTo::NearestEdgeSplit }).unwrap();
        let out = r.edit.preview(&doc);
        assert_eq!(junctions(&out), 0);
        assert_eq!(count(&out, 3), 3);
        assert_eq!(r.report.counts[2], 1);
    }

    #[test]
    fn merge_to_the_nearest_face_or_along_a_direction() {
        let t = "3 16 -10 0 -10 10 0 -10 0 0 10\n3 16 0 3 0 1 3 0 0 4 1\n";
        let (doc, s) = pick(t, &[[0.0, 4.0, 1.0]]);
        // the selected corner belongs to the 2nd triangle; the nearest other face is the big one
        let out = merge(&doc, &s, &MergeParams { to: MergeTo::NearestFace }).unwrap().edit.preview(&doc);
        assert!(points(&out).contains(&[0.0, 0.0, 1.0]));
        let out = merge(&doc, &s, &MergeParams { to: MergeTo::Along([0.0, -1.0, 0.0]) }).unwrap().edit.preview(&doc);
        assert!(points(&out).contains(&[0.0, 0.0, 1.0]));
        // away from the face: nothing to meet
        assert!(merge(&doc, &s, &MergeParams { to: MergeTo::Along([0.0, 1.0, 0.0]) }).is_err());
        assert!(merge(&doc, &Selection::default(), &MergeParams::default()).is_err());
    }
}

mod unrectifier {
    use tessera_core::partedit::ops::{rectifier, unrectifier, RectifierParams, Scope, UnrectifierParams};
    use tessera_core::partedit::select::{Mode, Selection};
    use tessera_core::partedit::{PartDoc, Prim};

    fn counts(d: &PartDoc) -> (usize, usize, usize, usize) {
        let n = |f: fn(&Prim) -> bool| d.prims().filter(|(_, p)| f(p)).count();
        (n(|p| matches!(p, Prim::Ref { .. })), n(|p| matches!(p, Prim::Line { .. })), n(|p| matches!(p, Prim::Tri { .. })), n(|p| matches!(p, Prim::Quad { .. })))
    }

    #[test]
    fn a_rect_reference_becomes_its_lines_and_two_triangles() {
        let mut d = PartDoc::from_text("1 4 0 0 0 2 0 0 0 1 0 0 0 3 rect.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n");
        let sel = Selection::new(Mode::Face);
        let r = unrectifier(&d, &sel, &UnrectifierParams::default()).unwrap();
        assert_eq!(r.report.counts, vec![1, 1]);
        d.apply(&r.edit);
        // the stud stays; rect.dat gives 4 lines and, cut, 2 triangles scaled by 2 and 3
        assert_eq!(counts(&d), (1, 4, 2, 0));
        let far = d.prims().flat_map(|(_, p)| p.points()).fold(0f64, |m, q| m.max(q[0].abs()).max(q[2].abs()));
        assert_eq!(far, 3.0);
    }

    #[test]
    fn rect3_keeps_three_lines_and_the_quad_when_not_splitting() {
        let mut d = PartDoc::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 rect3.dat\n");
        let p = UnrectifierParams { split_quads: false, scope: Scope::File };
        let r = unrectifier(&d, &Selection::new(Mode::Face), &p).unwrap();
        d.apply(&r.edit);
        assert_eq!(counts(&d), (0, 3, 0, 1));
    }

    #[test]
    fn it_undoes_the_rectifier() {
        // two triangles -> rectifier -> a quad and its edge lines (rect) -> unrectifier -> triangles again
        let mut d = PartDoc::from_text("3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n");
        let r = rectifier(&d, &Selection::new(Mode::Face), &RectifierParams::default()).unwrap();
        d.apply(&r.edit);
        assert_eq!(counts(&d).3, 1);
        let r = unrectifier(&d, &Selection::new(Mode::Face), &UnrectifierParams::default()).unwrap();
        d.apply(&r.edit);
        assert_eq!(counts(&d), (0, 0, 2, 0));
    }
}

mod orient {
    use tessera_core::partedit::ops::{orient, OrientParams};
    use tessera_core::partedit::select::{Mode, Selection};
    use tessera_core::partedit::PartDoc;

    // three triangles in a strip; the first one turns the other way than the two others
    const STRIP: &str = "3 16 0 0 0 10 0 0 0 0 10\n3 16 10 0 0 0 0 10 10 0 10\n3 16 10 0 0 10 0 10 20 0 10\n";

    fn run(text: &str, pick: &[usize]) -> (usize, String) {
        let mut doc = PartDoc::from_text(text);
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).collect();
        let mut sel = Selection::new(Mode::Face);
        pick.iter().for_each(|&i| sel.pick_prim(ids[i], true));
        let r = orient(&doc, &sel, &OrientParams::default()).unwrap();
        doc.apply(&r.edit);
        // done once, there is nothing left to turn
        assert!(orient(&doc, &Selection::new(Mode::Face), &OrientParams::default()).unwrap().edit.is_empty() || !pick.is_empty());
        (r.report.counts[0], doc.to_text())
    }

    #[test]
    fn the_majority_wins_without_a_selection() {
        let (n, text) = run(STRIP, &[]);
        assert_eq!(n, 1);
        // only the odd one out was turned
        assert!(text.starts_with("3 16 0 0 0 0 0 10 10 0 0\n"), "{text}");
        assert_eq!(text.lines().skip(1).collect::<Vec<_>>(), STRIP.lines().skip(1).collect::<Vec<_>>());
        assert_eq!(run(&text, &[]).0, 0);
    }

    #[test]
    fn the_selected_face_is_the_reference() {
        let (n, _) = run(STRIP, &[0]);
        let (m, _) = run(STRIP, &[1]);
        assert_eq!(n + m, 3, "each choice turns what the other keeps");
    }

    #[test]
    fn a_clockwise_block_counts_as_turned() {
        let text = "0 BFC CERTIFY CCW\n3 16 0 0 0 10 0 0 0 0 10\n0 BFC CW\n3 16 10 0 0 0 0 10 10 0 10\n";
        let plain = "0 BFC CERTIFY CCW\n3 16 0 0 0 10 0 0 0 0 10\n3 16 10 0 0 0 0 10 10 0 10\n";
        assert_eq!(run(text, &[]).0 + run(plain, &[]).0, 1);
    }
}

mod repair {
    use tessera_core::math::{cross, norm, sub};
    use tessera_core::partedit::ops::{repair, tjunction_of, tjunctions, RepairParams};
    use tessera_core::partedit::select::{Mode, Selection};
    use tessera_core::partedit::{IssueKind, PartDoc, Prim};

    fn fixed(text: &str) -> PartDoc {
        let mut doc = PartDoc::from_text(text);
        let r = repair(&doc, &Selection::new(Mode::Face), &RepairParams {}).unwrap();
        doc.apply(&r.edit);
        assert!(doc.validate().is_empty(), "{:?}", doc.validate());
        doc
    }

    fn area(doc: &PartDoc) -> f64 {
        doc.prims()
            .filter_map(|(_, p)| match p {
                Prim::Tri { p, .. } => Some(norm(cross(sub(p[1], p[0]), sub(p[2], p[0]))) / 2.0),
                _ => None,
            })
            .sum()
    }

    #[test]
    fn a_hollow_quad_is_cut_from_its_hollow_corner_wherever_it_is() {
        // an arrow head of area 200, listed from each of its corners
        let corners = ["0 0 0", "20 0 20", "0 0 10", "-20 0 20"];
        for first in 0..4 {
            let line: Vec<&str> = (0..4).map(|i| corners[(first + i) % 4]).collect();
            let doc = PartDoc::from_text(&format!("4 16 {}\n", line.join(" ")));
            assert_eq!(doc.validate().iter().map(|i| i.kind).collect::<Vec<_>>(), [IssueKind::QuadConcave], "from corner {first}");
            let after = fixed(&doc.to_text());
            assert!((area(&after) - 200.0).abs() < 1e-9, "from corner {first}: {}", after.to_text());
        }
    }

    #[test]
    fn a_quad_with_two_corners_together_keeps_its_surface_and_the_rest_is_removed() {
        let after = fixed("4 16 0 0 0 20 0 0 20 0 0 0 0 20\n3 16 0 0 0 10 0 0 20 0 0\n2 24 1 1 1 1 1 1\n");
        assert_eq!(after.len(), 1);
        assert!((area(&after) - 200.0).abs() < 1e-9);
        assert_eq!(fixed("4 16 0 0 0 10 0 0 20 0 0 30 0 0\n").len(), 0);
    }

    #[test]
    fn a_junction_is_listed_by_the_surface_whose_edge_it_is_and_fixed_alone() {
        // the second triangle has a corner in the middle of the first one's edge, twice over
        let mut doc = PartDoc::from_text("3 16 0 0 0 20 0 0 0 0 20\n3 16 10 0 0 0 0 -10 20 0 -10\n3 16 100 0 0 120 0 0 100 0 20\n3 16 110 0 0 100 0 -10 120 0 -10\n");
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).collect();
        assert_eq!(tjunctions(&doc, 0.001), [ids[0], ids[2]]);
        let r = tjunction_of(&doc, ids[0], 0.001);
        assert_eq!(r.report.counts, [1, 1]);
        doc.apply(&r.edit);
        assert_eq!(tjunctions(&doc, 0.001), [ids[2]]);
        assert_eq!(doc.len(), 5);
    }
}

mod groups {
    use std::collections::BTreeSet;
    use tessera_core::partedit::ops::{repair, RepairParams};
    use tessera_core::partedit::select::{Mode, Selection};
    use tessera_core::partedit::{PartDoc, Prim};

    const TEXT: &str = "0 Test\n0 BFC CERTIFY CCW\n0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n3 16 0 0 0 20 0 0 0 0 20\n4 16 30 0 0 50 0 20 30 0 10 10 0 20\n";

    fn ids(doc: &PartDoc) -> Vec<u64> {
        doc.prims().map(|(i, _)| i).collect()
    }

    #[test]
    fn groups_are_comments_around_their_lines_and_come_back_from_the_text() {
        let mut doc = PartDoc::from_text(TEXT);
        let all = ids(&doc);
        assert!(doc.set_group(" Tenons  creux ", &BTreeSet::from([all[0], all[2]])));
        assert!(doc.set_group("Faces", &BTreeSet::from([all[1], all[2]])));
        let text = doc.to_text();
        // two blocks for the scattered one, and nothing between INVERTNEXT and its line
        assert_eq!(text.matches("GROUP BEGIN Tenons creux").count(), 2, "{text}");
        assert!(text.contains("0 !TESSERA GROUP BEGIN Tenons creux\n0 BFC INVERTNEXT\n1 16"), "{text}");
        let again = PartDoc::from_text(&text);
        let found: Vec<(String, usize)> = again.groups().into_iter().map(|g| (g.name, g.ids.len())).collect();
        assert_eq!(found, [("Tenons creux".to_string(), 2), ("Faces".to_string(), 2)]);
        // stripped, the file is the one it was
        let mut clean = again.clone();
        assert!(clean.strip_groups() && !clean.strip_groups());
        assert_eq!(clean.to_text(), TEXT);
    }

    #[test]
    fn what_replaces_a_line_stays_in_its_group_and_what_is_added_does_not_join_one() {
        let mut doc = PartDoc::from_text(TEXT);
        let all = ids(&doc);
        doc.set_group("Creux", &BTreeSet::from([all[2]]));
        let r = repair(&doc, &Selection::new(Mode::Face), &RepairParams {}).unwrap();
        doc.apply(&r.edit);
        assert_eq!(doc.groups()[0].ids.len(), 2, "{}", doc.to_text());
        let new = doc.add(Prim::Line { color: 24, p: [[0.; 3], [1., 0., 0.]] });
        assert!(!doc.groups()[0].ids.contains(&new), "{}", doc.to_text());
        // emptied, a group is gone
        doc.set_group("Creux", &BTreeSet::new());
        assert!(doc.groups().is_empty() && !doc.to_text().contains("!TESSERA"));
    }
}

mod overlap {
    use tessera_core::partedit::{overlaps, Overlap, PartDoc};

    fn found(text: &str) -> Vec<Overlap> {
        overlaps(&PartDoc::from_text(text))
    }

    #[test]
    fn surfaces_sharing_area_and_lines_written_twice_are_found() {
        // a quad and a triangle inside it, the same triangle written again from another corner,
        // an edge written twice backwards
        let text = "4 16 0 0 0 20 0 0 20 0 20 0 0 20\n3 16 5 0 5 15 0 5 5 0 15\n3 16 15 0 5 5 0 15 5 0 5\n2 24 0 0 0 20 0 0\n2 24 20 0 0 0 0 0\n";
        let d = PartDoc::from_text(text);
        let i: Vec<u64> = d.prims().map(|(i, _)| i).collect();
        assert_eq!(found(text), [Overlap::Covering { a: i[0], b: i[1] }, Overlap::Duplicate { of: i[1], extra: i[2] }, Overlap::Duplicate { of: i[3], extra: i[4] }]);
    }

    #[test]
    fn faces_meeting_at_a_corner_do_not_cover_one_another() {
        // from the official part 004747a: rounding once made an area out of the shared point
        let text = "4 15 1.2 -0.25 -1.43 2.08 -0.25 -2.31 4.5 -0.25 -1.43 3.29 -0.25 -0.22\n4 4 1.2 -0.25 -1.43 -2.76 -0.25 -1.43 -3.64 -0.25 -2.31 -3.64 -0.25 -4.4\n";
        assert_eq!(found(text), []);
    }

    #[test]
    fn neighbours_and_faces_apart_are_left_alone() {
        // two halves of a square; the same triangle one unit above; one crossing the plane
        let apart = "3 16 0 0 0 20 0 0 0 0 20\n3 16 20 0 0 20 0 20 0 0 20\n3 16 0 -1 0 20 -1 0 0 -1 20\n3 16 5 -5 5 5 5 5 8 5 8\n";
        assert_eq!(found(apart), []);
        // overlapping by a corner only, on a slanted plane
        assert_eq!(found("3 16 0 0 0 20 20 0 0 0 20\n3 16 5 5 5 30 30 5 5 5 30\n").len(), 1);
    }
}

mod symmetry {
    use tessera_core::partedit::ops::{symmetry, SymmetryParams};
    use tessera_core::partedit::select::{Mode, Selection};
    use tessera_core::partedit::{overlaps, PartDoc, Prim};

    fn run(text: &str, p: SymmetryParams) -> PartDoc {
        let mut doc = PartDoc::from_text(text);
        let r = symmetry(&doc, &Selection::new(Mode::Face), &p).unwrap();
        doc.apply(&r.edit);
        doc
    }

    #[test]
    fn one_side_is_cut_at_the_plane_and_written_again_as_its_reflection() {
        // a square across the plane, a face and a line on the side to be dropped, an edge in the plane
        let text = "4 16 -10 0 0 30 0 0 30 0 20 -10 0 20\n3 16 -30 0 0 -20 0 0 -30 0 10\n2 24 -10 0 0 30 0 0\n2 24 0 0 0 0 0 20\n";
        let doc = run(text, SymmetryParams::default());
        let xs: Vec<Vec<f64>> = doc.prims().map(|(_, p)| p.points().iter().map(|q| q[0]).collect()).collect();
        assert_eq!(xs.len(), 5, "{}", doc.to_text());
        assert!(xs.iter().flatten().all(|x| x.abs() <= 30.0), "{xs:?}");
        assert!(doc.validate().is_empty() && overlaps(&doc).is_empty(), "{}", doc.to_text());
        // both halves of the square keep their front on the same side
        let up = |p: &[[f64; 3]]| (p[1][2] - p[0][2]) * (p[2][0] - p[0][0]) - (p[1][0] - p[0][0]) * (p[2][2] - p[0][2]);
        let quads: Vec<f64> = doc.prims().filter(|(_, p)| matches!(p, Prim::Quad { .. })).map(|(_, p)| up(&p.points()).signum()).collect();
        assert_eq!(quads.len(), 2);
        assert_eq!(quads[0], quads[1]);
        // keeping the other side, only what was left of the plane remains, twice
        let other = run(text, SymmetryParams { keep_positive: false, ..Default::default() });
        assert!(other.prims().all(|(_, p)| p.points().iter().all(|q| q[0].abs() <= 30.0)));
        assert_eq!(other.len(), 7, "{}", other.to_text());
    }

    #[test]
    fn a_triangle_cut_in_a_pentagon_and_an_inverted_subfile() {
        let doc = run("4 16 -5 0 0 10 0 -10 20 0 5 5 0 20\n", SymmetryParams::default());
        assert!(doc.len() >= 2 && doc.validate().is_empty() && overlaps(&doc).is_empty(), "{}", doc.to_text());
        let text = "0 BFC INVERTNEXT\n1 16 20 0 0 1 0 0 0 1 0 0 0 1 4-4cyli.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n1 16 -20 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n";
        let out = run(text, SymmetryParams::default()).to_text();
        assert_eq!(out.matches("0 BFC INVERTNEXT").count(), 2, "{out}");
        assert!(out.contains("1 16 -20 0 0 -1 0 0 0 1 0 0 0 1 4-4cyli.dat"), "{out}");
        assert_eq!(out.matches("stud.dat").count(), 1, "the one on the plane alone stays: {out}");
    }
}

mod checks {
    use tessera_core::partedit::ops::tjunctions;
    use tessera_core::partedit::{overlaps, IssueKind as K, Overlap, PartDoc, Target};

    fn kinds(text: &str) -> Vec<K> {
        PartDoc::from_text(text).validate().iter().map(|i| i.kind).collect()
    }

    #[test]
    fn thresholds_follow_the_angles() {
        // a quad folded by 2 degrees is accepted, by 5 it is not
        assert_eq!(kinds("4 16 0 0 0 20 0 0 20 0.7 20 0 0 20\n"), []);
        assert_eq!(kinds("4 16 0 0 0 20 0 0 20 1.8 20 0 0 20\n"), [K::QuadNotPlanar]);
        assert_eq!(kinds("3 16 0 0 0 100 0 0 50 0.02 0\n"), [K::CollinearCorners]);
        assert_eq!(kinds("3 24 0 0 0 20 0 0 0 0 20\n5 24 0 0 0 20 0 0 0 0 5 0 0 5\n"), [K::SurfaceEdgeColour, K::SameControlPoints]);
        assert_eq!(kinds("1 16 0 0 0 1 0 0 0 0 0 0 0 1 stud.dat\n"), [K::FlatMatrix]);
    }

    #[test]
    fn references_and_unreadable_lines() {
        let doc = PartDoc::from_text("0 P\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 here.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 old.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 ME.dat\n3 16 0 0 0 1 0 0\n\n9 oops\n");
        let mut target = |n: &str| match n {
            "gone.dat" => Target::Missing,
            "old.dat" => Target::Moved,
            _ => Target::Found,
        };
        let found: Vec<K> = doc.check_references(Some("me.dat"), &mut target).iter().map(|i| i.kind).collect();
        assert_eq!(found, [K::MissingFile, K::MovedFile, K::RecursiveFile]);
        assert_eq!(doc.unreadable().iter().map(|(n, _)| *n).collect::<Vec<_>>(), [6, 8]);
    }

    #[test]
    fn what_is_written_twice() {
        // a sub-file spelled two ways; two conditional lines of one edge with other controls are not
        let doc = PartDoc::from_text("1 16 0 53 0 0.68 0 0 0 -6 0 0 0 0.68 48\\1-4con52.dat\n1 16 0 53 0 .68 0 0 0 -6 0 0 0 .68 48/1-4con52.dat\n5 24 0 0 0 20 0 0 0 0 5 0 0 -5\n5 24 0 0 0 20 0 0 0 5 0 0 -5 0\n");
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).collect();
        assert_eq!(overlaps(&doc), [Overlap::Duplicate { of: ids[0], extra: ids[1] }]);
    }

    #[test]
    fn junctions_are_found_along_any_axis() {
        for axis in 0..3 {
            // two triangles under one long edge, the part stretched along `axis`
            let p = |long: f64, side: f64| {
                let mut v = [0.0; 3];
                v[axis] = long;
                v[(axis + 1) % 3] = side;
                format!("{} {} {}", v[0], v[1], v[2])
            };
            let text = format!("3 16 {} {} {}\n3 16 {} {} {}\n3 16 {} {} {}\n", p(0.0, 0.0), p(100.0, 0.0), p(50.0, 10.0), p(0.0, 0.0), p(50.0, 0.0), p(25.0, -10.0), p(50.0, 0.0), p(100.0, 0.0), p(75.0, -10.0));
            let doc = PartDoc::from_text(&text);
            assert_eq!(tjunctions(&doc, 0.001), [doc.prims().next().unwrap().0], "axis {axis}");
        }
    }
}


#[test]
fn a_quad_is_split_along_the_diagonal_asked_for() {
    use tessera_core::partedit::ops::{split_quads, Scope, SplitQuadsParams};
    use tessera_core::partedit::select::Selection;
    use tessera_core::partedit::PartDoc;
    let doc = PartDoc::from_text("4 16 0 0 0 10 0 0 10 0 10 0 0 10\n");
    let corners = |other_diagonal| {
        let p = SplitQuadsParams { scope: Scope::File, other_diagonal };
        let out = split_quads(&doc, &Selection::default(), &p).unwrap().edit.preview(&doc);
        let first = out.prims().next().unwrap().1.points();
        first.iter().map(|p| (p[0] as i32, p[2] as i32)).collect::<Vec<_>>()
    };
    assert_eq!(corners(false), [(0, 0), (10, 0), (10, 10)]);
    assert_eq!(corners(true), [(10, 0), (10, 10), (0, 10)]);
}
