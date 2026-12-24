//! How far a file is followed. An LDraw file is a few lines that can name each other: a couple of
//! kilobytes can ask for billions of parts, or for a chain deep enough to overflow the stack. No
//! real model comes near these.

/// Files inside files, the main one included.
pub const MAX_DEPTH: usize = 128;

/// Parts placed in one model.
pub const MAX_PARTS: usize = 1_000_000;

/// Sub-models placed in one model.
pub const MAX_SUBMODELS: usize = 50_000;

/// Lines read while walking a model or a part, each file counted as often as it is placed.
pub const MAX_VISITS: usize = 20_000_000;

/// Coordinates of one part once flattened (5 million triangles make 45 million of them).
pub const MAX_PART_FLOATS: usize = 60_000_000;

/// Coordinates made by one build, the sub-files it keeps included.
pub const MAX_BUILD_FLOATS: usize = 200_000_000;

/// Takes one off `budget`; `false` when there is nothing left.
pub(crate) fn spend(budget: &mut usize) -> bool {
    let left = budget.checked_sub(1);
    *budget = left.unwrap_or(0);
    left.is_some()
}
