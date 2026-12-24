//! Anchors of real parts, and lining parts up with them.

mod common;

use tessera_core::anchor::{anchors, snap, turn_onto, Anchor, AnchorKind};
use tessera_core::connect::connectors;
use tessera_core::edit::identity_at;
use tessera_core::math::IDENTITY;
use tessera_core::transform::{Axis, Constraint, Pivot};
use tessera_core::{DirSource, FileResolver, GeometryBuilder};

fn of(part: &str) -> Option<Vec<Anchor>> {
    let dir = common::ldraw_dir();
    if !dir.join("parts").join(part).exists() {
        common::skip("the LDraw library");
        return None;
    }
    let mut builder = GeometryBuilder::new(FileResolver::new(DirSource::new(dir)), Default::default());
    let g = builder.build(part).unwrap();
    let c = connectors(builder.resolver_mut(), part).unwrap();
    Some(anchors(&g, &c))
}

fn count(list: &[Anchor], kind: AnchorKind) -> usize {
    list.iter().filter(|a| a.kind == kind).count()
}

fn has(list: &[Anchor], kind: AnchorKind, at: [f64; 3]) -> bool {
    list.iter().any(|a| a.kind == kind && a.at.iter().zip(at).all(|(x, y)| (x - y).abs() < 0.01))
}

#[test]
fn a_brick_has_studs_sockets_corners_and_edges() {
    let Some(brick) = of("3001.dat") else { return };
    assert_eq!((count(&brick, AnchorKind::Stud), count(&brick, AnchorKind::Socket)), (8, 8));
    assert_eq!((count(&brick, AnchorKind::BoxCorner), count(&brick, AnchorKind::BoxEdge), count(&brick, AnchorKind::Face)), (8, 12, 6));
    // the four corners of the top, and its long edges
    for (x, z) in [(-40.0, -20.0), (40.0, -20.0), (-40.0, 20.0), (40.0, 20.0)] {
        assert!(has(&brick, AnchorKind::Corner, [x, 0.0, z]) && has(&brick, AnchorKind::Corner, [x, 24.0, z]), "{x} {z}");
    }
    assert!(brick.iter().any(|a| a.kind == AnchorKind::Edge && a.half == 40.0));
    // nothing of the studs: no edge or corner above the body
    assert!(brick.iter().filter(|a| matches!(a.kind, AnchorKind::Edge | AnchorKind::Corner)).all(|a| a.ends().iter().all(|p| p[1] > -0.01)));
}

#[test]
fn parts_are_stacked_and_lined_up() {
    let Some(brick) = of("3001.dat") else { return };
    let still: Vec<Anchor> = brick.iter().map(|a| a.placed(&IDENTITY)).collect();
    let at = |x: f64, y: f64, z: f64| brick.iter().map(|a| a.placed(&identity_at(x, y, z))).collect::<Vec<_>>();
    // dropped a little off, on top: it clicks onto the studs
    let on = snap(&at(23.0, -27.0, 2.0), &still, 8.0, Constraint::Free).unwrap();
    assert!(on.connects);
    assert_eq!(on.delta, [-3.0, 3.0, -2.0]);
    // beside, a few units off: its corners line up with those of the other
    let beside = snap(&at(83.0, 1.0, 2.0), &still, 6.0, Constraint::Free).unwrap();
    assert!(!beside.connects);
    assert_eq!(beside.delta, [-3.0, -1.0, -2.0]);
    // far along Z, held on Z: only the faces are brought into one plane
    let row = snap(&at(120.0, 0.0, 3.0), &still, 6.0, Constraint::Axis(Axis::Z.into())).unwrap();
    assert_eq!(row.delta, [0.0, 0.0, -3.0]);
    // far on every axis: nothing; far on one only, its faces are already in the planes of the other
    assert_eq!(snap(&at(400.0, 400.0, 400.0), &still, 6.0, Constraint::Free), None);
    assert_eq!(snap(&at(400.0, 0.0, 0.0), &still, 6.0, Constraint::Free).unwrap().delta, [0.0; 3]);
}

#[test]
fn a_pin_goes_into_the_hole_of_a_beam() {
    let (Some(pin), Some(beam)) = (of("2780.dat"), of("32316.dat")) else { return };
    let hole = beam.iter().find(|a| a.kind == AnchorKind::Hole { cross: false }).unwrap();
    let shaft = pin.iter().find(|a| matches!(a.kind, AnchorKind::Shaft { .. })).unwrap();
    // turned along the hole, then brought near it
    let turned = turn_onto(&IDENTITY, shaft.dir, hole.dir, Pivot::Origin);
    let from = shaft.placed(&turned).at;
    let near = tessera_core::transform::translate(&turned, [0, 1, 2].map(|k| hole.at[k] - from[k] + 1.0), Constraint::Free, None);
    let moving: Vec<Anchor> = pin.iter().map(|a| a.placed(&near)).collect();
    let found = snap(&moving, &beam, 4.0, Constraint::Free).unwrap();
    assert!(found.connects, "{found:?}");
}

#[test]
fn a_ball_snaps_into_a_socket_middle_to_middle_whichever_way_it_faces() {
    // the ball of one plate and the socket of another, a quarter turn apart
    let (Some(ball), Some(socket)) = (of("3170.dat"), of("14418.dat")) else { return };
    let ball_at = ball.iter().find(|a| a.kind == AnchorKind::Ball).expect("a ball");
    let socket_at = socket.iter().find(|a| a.kind == AnchorKind::BallSocket).expect("a socket");
    let ball = ball_at.placed(&identity_at(100.0, 0.0, 0.0));
    let found = snap(&[ball], &[*socket_at], 200.0, Constraint::Free).expect("they meet");
    assert!(found.connects);
    // the middles come together
    let moved: Vec<f64> = (0..3).map(|i| ball.at[i] + found.delta[i] - socket_at.at[i]).collect();
    assert!(moved.iter().all(|d| d.abs() < 1e-6), "{moved:?}");
}
