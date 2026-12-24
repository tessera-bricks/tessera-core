//! Operations on a part, ported from the tools of LDPartEditor.
//!
//! Every operation is a function `fn(&PartDoc, &Selection, &Params) -> OpResult`: it reads, it
//! never writes. The caller applies the [`Edit`] (`History::edit(|d| d.apply(&edit))`), or shows
//! [`Edit::preview`] first.

mod edger;
mod extrude;
mod merge;
mod orient;
mod rectifier;
mod repair;
mod round;
mod shell;
mod split;
mod symmetry;
mod tjunction;
mod unificator;
mod unrectifier;

pub use merge::{merge, MergeParams, MergeTo};
pub use orient::{orient, OrientParams};
pub use rectifier::{rectifier, RectifierParams};
pub use repair::{repair, repaired, RepairParams, Repaired};
pub(crate) use split::split_quad;
use super::hollow;
pub use split::{split_edges, split_quads, SplitParams, SplitQuadsParams};
pub use symmetry::{symmetry, SymmetryParams};
pub use tjunction::{tjunction, tjunction_of, tjunctions, TJunctionParams};
pub use unificator::{unificator, UnificatorParams};
pub use unrectifier::{unrectifier, UnrectifierParams};
pub use edger::{edger2, EdgerParams, Unmatched};
pub use round::{round, RoundParams};
pub use shell::{shell, ShellParams};
pub use extrude::{extrude, extruded_edges, loop_of, Direction, Edge, ExtrudeParams};

use super::edit::Edit;

/// What an operation works on, the same switch as « Portée » in LDPE's dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Selection,
    File,
}

/// What an operation did, in numbers. The UI formats it through the translation key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Catalogue key, e.g. `op.round.done`.
    pub key: &'static str,
    pub counts: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpResult {
    pub edit: Edit,
    pub report: Report,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OpError {
    /// Nothing selected for an operation needing a selection (key for the message).
    NothingSelected,
    /// A parameter is out of range.
    BadParam(&'static str),
}
