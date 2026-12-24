//! Editing: an LDraw document of placed parts with undo/redo, plus the geometry helpers an editor
//! needs (boxes, grid snapping, resting on the part below, rotating by quarter turns, picking).
//!
//! Units are LDU. Standard brick sizes (LDraw spec): stud pitch 20, plate height 8, brick height 24.
//! LDraw is Y-down: "up" is negative Y, the ground is `y = 0`, parts rest on it with their bottom
//! (their largest Y) at 0.

use crate::history::History;

mod bounds;
mod document;
mod files;
pub mod fit;
mod groups;
mod header;
mod lines;
mod lint;
mod place;
mod steps;
pub mod technic;
mod world;

pub use crate::pick::{ray_aabb, ray_plane_y};
pub use bounds::{Aabb, PartInfo};
pub use document::{Document, Placed};
pub use files::same_part;
pub use groups::BodyLine;
pub use header::{Header, LineView};
pub use lint::{check, gap_category, CheckEnv, Fix, Issue, Severity};
pub use place::{grid_faces, identity_at, rest_dy, rot_y_quarters, rotate_part, snap_delta, spin_pivot, translated, turn_world, turn_world_degrees};
pub use world::WorldPart;

use document::Entry;
use lines::Lines;

pub const STUD_PITCH: f64 = 20.0;

pub const PLATE_HEIGHT: f64 = 8.0;

pub const BRICK_HEIGHT: f64 = 24.0;

/// A part dropped next to a stack can climb at most this far onto it (three bricks).
pub const MAX_CLIMB: f64 = 3.0 * BRICK_HEIGHT;

/// A model document with undo/redo.
pub type Editor = History<Document>;
