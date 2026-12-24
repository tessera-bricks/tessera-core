mod common;

use tessera_core::connect::{connectors, pin_sides, Connector, ConnectorKind};
use tessera_core::memsource::MemSource;
use tessera_core::resolver::{DirSource, FileResolver};
use ConnectorKind::{Axle, CrossHole, Pin, RoundHole};

/// `(kind, from, to)` rounded, the two ends in order: which end is which means nothing.
fn plain(list: &[Connector]) -> Vec<(ConnectorKind, [i64; 3], [i64; 3])> {
    let mut out: Vec<_> = list
        .iter()
        .map(|c| {
            let (a, b) = (c.from.map(|v| v.round() as i64), c.to.map(|v| v.round() as i64));
            (c.kind, a.min(b), a.max(b))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn two_rims_make_one_hole_only_with_a_wall_between_them() {
    let rim = "0 rim\n3 16 8 0 0 0 0 8 -8 0 0\n";
    // two rims facing each other, 40 apart
    let rims = "1 16 0 0 0 1 0 0 0 1 0 0 0 1 peghole.dat\n1 16 0 40 0 1 0 0 0 -1 0 0 0 1 peghole.dat\n";
    let wall = "4 16 6 2 0 0 2 6 0 38 6 6 38 0\n";
    let source = MemSource::new();
    source.add("p/peghole.dat", rim);
    source.add("parts/open.dat", rims);
    source.add("parts/bored.dat", &format!("{rims}{wall}"));
    let mut r = FileResolver::new(source);
    assert_eq!(plain(&connectors(&mut r, "bored.dat").unwrap()), [(RoundHole, [0, 0, 0], [0, 40, 0])]);
    // nothing between them: the mouths of two holes of unknown depth
    assert_eq!(plain(&connectors(&mut r, "open.dat").unwrap()), [(RoundHole, [0, 0, 0], [0, 10, 0]), (RoundHole, [0, 30, 0], [0, 40, 0])]);
}

#[test]
fn what_fits_what() {
    assert!(Pin.fits(RoundHole) && Axle.fits(RoundHole) && Axle.fits(CrossHole));
    assert!(!Pin.fits(CrossHole) && !RoundHole.fits(Pin) && !Pin.fits(Axle));
}

#[test]
fn the_library_parts_say_where_they_connect() {
    let dir = common::ldraw_dir();
    if !dir.join("parts/32523.dat").exists() {
        return common::skip("the LDraw library");
    }
    let mut r = FileResolver::new(DirSource::new(dir));
    let mut of = |part: &str| plain(&connectors(&mut r, part).unwrap());
    let beam: Vec<_> = [-20, 0, 20].map(|z| (RoundHole, [0, -10, z], [0, 10, z])).into();
    assert_eq!(of("32523.dat"), beam);
    assert_eq!(of("3701.dat").len(), 3);
    assert_eq!(of("2780.dat"), [(Pin, [-20, 0, 0], [20, 0, 0])]);
    assert_eq!(of("6558.dat"), [(Pin, [-30, 0, 0], [30, 0, 0])]);
    assert_eq!(of("3705.dat"), [(Axle, [-40, 0, 0], [40, 0, 0])]);
    // the notches of this one do not cut it in pieces
    assert_eq!(of("32062.dat"), [(Axle, [-20, 0, 0], [20, 0, 0])]);
    assert_eq!(of("3749.dat"), [(Pin, [-20, 0, 0], [0, 0, 0]), (Axle, [0, 0, 0], [20, 0, 0])]);
    assert_eq!(of("3647.dat"), [(CrossHole, [0, 0, -10], [0, 0, 10])]);
    // drawn with plain polygons: described by hand, under its old number too
    let gear: Vec<_> = [(-10, -10), (-10, 10), (10, -10), (10, 10)].map(|(x, y)| (RoundHole, [x, y, -10], [x, y, 10])).into_iter().chain([(CrossHole, [0, 0, -10], [0, 0, 10])]).collect();
    assert_eq!(of("3648b.dat"), gear);
    assert_eq!(of("3648.dat"), gear);
    assert_eq!(of("6536.dat"), [(RoundHole, [0, 20, -10], [0, 20, 10]), (CrossHole, [-10, 0, 0], [10, 0, 0])]);
    // the two sides of the turntable: shallow holes, not one hole right across
    assert!(of("18938.dat").iter().all(|c| c.0 == RoundHole && c.2[0] - c.1[0] == 10));
    // an ordinary brick has none
    assert_eq!(of("3005.dat"), []);
    // pins have their collar in the middle, or one stud from an end on the long ones
    let mut sides = |part: &str| plain(&pin_sides(&mut r, part).unwrap());
    assert_eq!(sides("2780.dat"), [(Pin, [-20, 0, 0], [0, 0, 0]), (Pin, [0, 0, 0], [20, 0, 0])]);
    assert_eq!(sides("6558.dat"), [(Pin, [-30, 0, 0], [-10, 0, 0]), (Pin, [-10, 0, 0], [30, 0, 0])]);
}

#[test]
fn a_cross_hole_goes_out_to_the_face_it_opens_on_past_a_collar() {
    let dir = common::ldraw_dir();
    if !dir.join("parts/32013.dat").exists() {
        return common::skip("the LDraw library");
    }
    let mut r = FileResolver::new(DirSource::new(dir));
    // the profile of the angle connector stops 1 short of its face: a shaft meets the part at the face
    let list = plain(&connectors(&mut r, "32013.dat").unwrap());
    assert!(list.contains(&(CrossHole, [0, 0, -30], [0, 0, -10])), "{list:?}");
    // a plain axle hole is not stretched
    assert_eq!(plain(&connectors(&mut r, "3647.dat").unwrap()), [(CrossHole, [0, 0, -10], [0, 0, 10])]);
}

#[test]
fn the_slotted_pin_without_friction_is_a_pin_like_the_one_with_friction() {
    let dir = common::ldraw_dir();
    if !dir.join("parts/32556b.dat").exists() {
        return common::skip("the LDraw library");
    }
    let mut r = FileResolver::new(DirSource::new(dir));
    let both = [(Pin, [-30, 0, 0], [-10, 0, 0]), (Pin, [10, 0, 0], [30, 0, 0])];
    assert_eq!(plain(&connectors(&mut r, "32556b.dat").unwrap()), both);
    assert_eq!(plain(&connectors(&mut r, "32556.dat").unwrap()), both);
    // a part with holes goes onto it against the collar, as on the pin with friction
    let sides = |r: &mut FileResolver<DirSource>, p: &str| plain(&pin_sides(r, p).unwrap());
    assert_eq!(sides(&mut r, "32556.dat").len(), 2);
    // and the middle between its two collars, from either one
    assert_eq!(sides(&mut r, "32556b.dat").len(), 4);
    assert!(sides(&mut r, "32556b.dat").contains(&(Pin, [-10, 0, 0], [10, 0, 0])));
}

#[test]
fn a_ball_and_a_socket_are_points_turned_the_way_of_their_stem_and_their_opening() {
    use ConnectorKind::{Ball, BallSocket};
    let source = MemSource::new();
    // the Joint-8 primitives are only markers here; a sphere of 8 is a towball, one of 4 is nothing
    source.add("p/joint8ball.dat", "0 ball\n");
    source.add("p/joint8socket1.dat", "0 socket\n");
    source.add("p/joint8socket2.dat", "0 square socket\n");
    source.add("p/8-8sphe.dat", "3 16 1 0 0 0 1 0 0 0 1\n");
    // the stem goes along +Z, the opening toward -Z; the part is turned a quarter about Y to prove it
    source.add("parts/ball.dat", "1 16 30 4 0 0 0 -1 0 1 0 1 0 0 joint8ball.dat\n");
    source.add("parts/socket.dat", "1 16 -30 4 0 0 0 -1 0 1 0 1 0 0 joint8socket1.dat\n1 16 0 4 -20 1 0 0 0 1 0 0 0 1 joint8socket2.dat\n");
    source.add("parts/towball.dat", "1 16 0 0 0 8 0 0 0 8 0 0 0 8 8-8sphe.dat\n3 16 10 0 -3 10 3 0 10 0 3\n");
    source.add("parts/bead.dat", "1 16 0 0 0 4 0 0 0 4 0 0 0 4 8-8sphe.dat\n");
    let mut r = FileResolver::new(source);
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
    let ball = connectors(&mut r, "ball.dat").unwrap();
    assert_eq!(ball.len(), 1);
    assert!(ball[0].kind == Ball && near(ball[0].from, [30.0, 4.0, 0.0]), "{ball:?}");
    // matrix columns: local +Z goes to world -X: the stem points toward the middle of the part
    assert!(near(ball[0].direction(), [-1.0, 0.0, 0.0]), "{ball:?}");
    let socket = connectors(&mut r, "socket.dat").unwrap();
    assert_eq!(socket.iter().map(|c| c.kind).collect::<Vec<_>>(), [BallSocket, BallSocket]);
    let square = socket.iter().find(|c| near(c.from, [0.0, 4.0, -20.0])).unwrap();
    // open on two sides: no way
    assert!(near(square.to, square.from));
    let one = socket.iter().find(|c| near(c.from, [-30.0, 4.0, 0.0])).unwrap();
    // local -Z goes to world +X: the opening faces outward
    assert!(near(one.direction(), [1.0, 0.0, 0.0]) && (one.length() - 10.0).abs() < 1e-6, "{one:?}");
    // a sphere of radius 8 is a ball whose stem leaves it where the rest of the part is; the small one is nothing
    let towball = connectors(&mut r, "towball.dat").unwrap();
    assert_eq!(towball.len(), 1, "{towball:?}");
    assert!(towball[0].kind == Ball && near(towball[0].from, [0.0; 3]));
    assert!(towball[0].direction()[0] > 0.9, "{towball:?}");
    assert!(connectors(&mut r, "bead.dat").unwrap().is_empty());
    // a ball goes in a socket, and nothing else does
    assert!(Ball.fits(BallSocket) && !BallSocket.fits(Ball) && !Ball.fits(RoundHole) && !Pin.fits(BallSocket));
}

#[test]
fn the_balls_of_the_library_are_found_with_their_sockets() {
    use ConnectorKind::{Ball, BallSocket};
    let dir = common::ldraw_dir();
    if !dir.join("parts/6628.dat").exists() {
        return common::skip("the LDraw library");
    }
    let mut r = FileResolver::new(DirSource::new(dir));
    let kinds = |r: &mut FileResolver<DirSource>, p: &str| -> Vec<ConnectorKind> { connectors(r, p).unwrap().iter().map(|c| c.kind).collect() };
    // the pin with a towball: the pin and, ten from its collar, the ball
    assert_eq!(kinds(&mut r, "6628.dat"), [Pin, Ball]);
    let ball = connectors(&mut r, "6628.dat").unwrap().into_iter().find(|c| c.kind == Ball).unwrap();
    assert_eq!(ball.from.map(|v| v.round() as i64), [-10, 0, 0]);
    // 1 x 2 plates with a Joint-8 ball at one end, a socket at the other, or both
    assert_eq!(kinds(&mut r, "3170.dat"), [Ball, Ball]);
    assert_eq!(kinds(&mut r, "14418.dat"), [BallSocket]);
    assert_eq!(kinds(&mut r, "14419.dat"), [Ball, BallSocket]);
    // a plate with a towball, and the steering arm with three
    assert_eq!(kinds(&mut r, "3731.dat"), [Ball]);
    assert_eq!(kinds(&mut r, "32186.dat").iter().filter(|k| **k == Ball).count(), 3);
}
