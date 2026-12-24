//! Rounds coordinates to a number of decimals (LDPE: « Round », 5 digits for the whole file).
//! The simplest operation; it is here to prove the pipeline (selection → edit → apply → undo).

use super::{OpError, OpResult, Report, Scope};
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundParams {
    pub decimals: u32,
    pub scope: Scope,
}

impl Default for RoundParams {
    fn default() -> Self {
        RoundParams { decimals: 5, scope: Scope::File }
    }
}

fn r(v: f64, f: f64) -> f64 {
    let x = (v * f).round() / f;
    if x == 0.0 { 0.0 } else { x } // no "-0"
}

pub fn round(doc: &PartDoc, sel: &Selection, p: &RoundParams) -> Result<OpResult, OpError> {
    if p.decimals > 9 {
        return Err(OpError::BadParam("decimals"));
    }
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let f = 10f64.powi(p.decimals as i32);
    let chosen = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, crate::partedit::adjacency::Mesh::EPS));
    let (mut edit, mut n) = (Edit::default(), 0);
    for (id, prim) in doc.prims() {
        if chosen.as_ref().is_some_and(|c| !c.contains(&id)) {
            continue;
        }
        let mut new = prim.clone();
        match &mut new {
            Prim::Ref { matrix, .. } => matrix.iter_mut().for_each(|v| *v = r(*v, f)),
            q => q.points_mut().into_iter().for_each(|pt| pt.iter_mut().for_each(|v| *v = r(*v, f))),
        }
        if &new != prim {
            edit.set(id, new);
            n += 1;
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.round.done", counts: vec![n] } })
}
