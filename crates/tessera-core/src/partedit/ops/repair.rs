//! Putting right what [`PartDoc::validate`] finds, line by line, without leaving a hole where a
//! surface still has an area: a quad with two corners together becomes the triangle it draws.
//!
//! With lines selected only those are looked at, else the whole file.

use super::{split_quad, OpError, OpResult, Report};
use crate::math::{cross, norm, sub};
use crate::partedit::adjacency::Mesh;
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{IssueKind, PartDoc, Prim, P3};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RepairParams {}

/// What takes the place of a faulty line.
#[derive(Debug, Clone, PartialEq)]
pub enum Repaired {
    Remove,
    Triangle(Prim),
    /// A quad that is not flat or not convex, as two triangles.
    Split(Vec<Prim>),
    /// Only the author can tell how to put it right.
    None,
}

/// The repair of `prim` for the problem `kind`.
pub fn repaired(prim: &Prim, kind: IssueKind) -> Repaired {
    use IssueKind as K;
    if matches!(kind, K::CollinearCorners | K::SurfaceEdgeColour | K::FlatMatrix | K::MissingFile | K::MovedFile | K::RecursiveFile) {
        return Repaired::None;
    }
    let Prim::Quad { color, p } = prim else { return Repaired::Remove };
    match kind {
        IssueKind::QuadConcave | IssueKind::QuadNotPlanar => Repaired::Split(split_quad(*color, p)),
        IssueKind::DegenerateQuad => {
            // the largest of the triangles left by dropping one corner, the others kept in their order
            let area = |t: &[P3; 3]| norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
            let best = (0..4).map(|drop| {
                let kept: Vec<P3> = (0..4).filter(|&i| i != drop).map(|i| p[i]).collect();
                [kept[0], kept[1], kept[2]]
            });
            match best.max_by(|a, b| area(a).total_cmp(&area(b))) {
                Some(t) if area(&t) >= 1e-6 => Repaired::Triangle(Prim::Tri { color: *color, p: t }),
                _ => Repaired::Remove,
            }
        }
        _ => Repaired::Remove,
    }
}

pub fn repair(doc: &PartDoc, sel: &Selection, _: &RepairParams) -> Result<OpResult, OpError> {
    let chosen = sel.affected_prims(doc, Mesh::EPS);
    let mut edit = Edit::default();
    let mut n = 0;
    for issue in doc.validate() {
        if !chosen.is_empty() && !chosen.contains(&issue.prim) {
            continue;
        }
        let Some(prim) = doc.get(issue.prim) else { continue };
        match repaired(prim, issue.kind) {
            Repaired::Remove => edit.remove(issue.prim),
            Repaired::Triangle(t) => edit.set(issue.prim, t),
            Repaired::Split(tris) => edit.replace(issue.prim, tris),
            Repaired::None => continue,
        };
        n += 1;
    }
    Ok(OpResult { edit, report: Report { key: "op.repair.done", counts: vec![n] } })
}
