# Coordinates and transforms

## Units and axes

Lengths are in **LDU** (1 LDU = 0.4 mm). Stud pitch is 20, a plate 8 high, a brick 24.

LDraw is **Y-down**: up is negative Y, and the ground is `y = 0`.

## Matrices

`math::Mat` is an affine 3x4 matrix, row-major: `[a b c tx, d e f ty, g h i tz]`. It places something: it takes its own coordinates to those of whatever holds it.

## Frames

| `Frame` | Meaning |
|---|---|
| `World` | The model, LDraw axes |
| `Screen` | The model as seen: X right, **Y up**, Z toward the viewer |
| `Local(m)` | The own coordinates of a part or sub-model placed by `m` |

An `Axis` (`X`, `Y`, `Z` or `Along(v)`) taken in a frame is a `Direction`.

## Turning

```rust
use tessera_core::math::IDENTITY;
use tessera_core::transform::{rotate, Axis, Frame, Pivot};

// a part lying on its side
let lying = rotate(&IDENTITY, Axis::Z, -90.0, Pivot::Origin);
// spun about its own vertical, which now points along the world's X
let spun = rotate(&lying, Axis::Y.in_frame(Frame::Local(lying)), 90.0, Pivot::Origin);
assert_eq!(spun, rotate(&lying, Axis::X, 90.0, Pivot::Origin));
```

- A positive turn is counter-clockwise seen from the end the axis points to.
- `Pivot::Origin` is the origin of what is turned, `Point` a point of the world, `Local` a point of the part (a stud, a hole, a corner).
- Quarter turns are exact. Rounding left by a file is removed; sheared and mirrored placements are kept.

## Moving

```rust
use tessera_core::math::IDENTITY;
use tessera_core::transform::{constrain, translate, Axis, Constraint};

let drag = [13.0, 18.0, -26.0];
assert_eq!(constrain(drag, Constraint::Free, Some(10.0)), [10.0, 20.0, -30.0]);
assert_eq!(constrain(drag, Constraint::Plane(Axis::Y.into()), Some(20.0)), [20.0, 0.0, -20.0]);

let moved = translate(&IDENTITY, drag, Constraint::Axis(Axis::Y.into()), Some(8.0));
assert_eq!(moved[7], 16.0);
```

## Changing frame

```rust
use tessera_core::transform::{convert_point, convert_vector, Frame};

let part = [1.0, 0.0, 0.0, 40.0, 0.0, 1.0, 0.0, -24.0, 0.0, 0.0, 1.0, 0.0];
assert_eq!(convert_point([10.0, 0.0, 0.0], Frame::Local(part), Frame::World), Some([50.0, -24.0, 0.0]));
assert_eq!(convert_vector([0.0, 1.0, 0.0], Frame::Screen, Frame::World), Some([0.0, -1.0, 0.0]));
```

`convert_points` converts many at once, and `convert_placement` re-expresses a placement, for a part moved into a sub-model. Conversions return `None` when the target frame is flattened.

## Grid helpers

`edit` keeps the helpers of the grid editor: `snap_delta`, `rest_dy` (drop onto what is below), `rotate_part` (quarter turns that stay on the grid) and `turn_world` (a `rotate` in `Frame::Screen`).
