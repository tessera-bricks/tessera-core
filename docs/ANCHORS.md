# Anchors, snapping and connectors

An **anchor** is a place of a part that something can be put against. The same anchors serve to snap parts, line them up, and as rotation pivots.

| `AnchorKind` | What it is |
|---|---|
| `Stud`, `Socket` | A stud, and where one goes in on an underside |
| `Hole`, `Shaft` | The axis of a hole, or of a pin or axle (`cross` for axle profiles) |
| `Corner`, `Edge` | The straight edges of the shape and where they end |
| `BoxCorner`, `BoxEdge`, `Face` | The box of the body (studs left out), for every part |

`anchors(&geometry, &connectors)` returns them in the part's coordinates; `Anchor::placed` puts them where the part is.

## Snapping

`snap(moving, targets, tolerance, constraint)` finds the move that brings an anchor of one onto an anchor of the other.

```rust
use tessera_core::anchor::{anchors, snap, Anchor};
use tessera_core::edit::identity_at;
use tessera_core::math::IDENTITY;
use tessera_core::transform::Constraint;
use tessera_core::{FileResolver, GeometryBuilder, MemSource};

// the top face of a cube, enough for its box
let library = MemSource::new();
library.add("parts/cube.dat", "4 16 -10 0 -10 10 0 -10 10 0 10 -10 0 10\n4 16 -10 20 -10 -10 20 10 10 20 10 10 20 -10\n");
let mut builder = GeometryBuilder::new(FileResolver::new(library), Default::default());
let cube = anchors(&*builder.build("cube.dat")?, &[]);

let still: Vec<Anchor> = cube.iter().map(|a| a.placed(&IDENTITY)).collect();
let moving: Vec<Anchor> = cube.iter().map(|a| a.placed(&identity_at(23.0, 1.0, 2.0))).collect();
let found = snap(&moving, &still, 6.0, Constraint::Free).unwrap();

assert_eq!(found.delta, [-3.0, -1.0, -2.0]); // corner to corner
assert!(!found.connects);
# Ok::<(), String>(())
```

When several pairs are within reach, the one that says the most wins, then the shortest move:

1. things that connect (stud and socket, shaft and hole);
2. two corners of the box;
3. other corners;
4. a corner onto an edge, or two parallel edges onto one line;
5. two parallel faces into one plane.

A constraint holds the move to an axis or a plane, which lines parts up along it however far apart they are on the others. Pass the **parts around** as targets, not the whole model: the search compares every pair.

`turn_onto(m, from, to, pivot)` turns a placement so that one of its directions matches another.

## Technic connectors

`connect::connectors(&mut resolver, part)` reads the holes, pins and axles of a part from the library primitives it uses (`peghole*`, `axlehol*`, `confric*`, `connect*`…). `confric` primitives are pins with friction, `connect` ones without. `pin_sides` gives the stretches of a pin between its collars.

A few parts draw their holes with plain polygons and are described by hand (`3648b`, `32556b`).

## Limits

- Sockets are **deduced from the grid**, assuming a flat underside. Cells under an arch are left out; unusual shapes may mislead the rule.
- Round parts may have no corners or edges: their box anchors remain.
- Mobility (which parts can turn or slide) is not computed yet.
