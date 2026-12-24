//! Making the faces of a surface turn the same way: two faces sharing an edge go through it in
//! opposite directions.
//!
//! With faces selected they are the reference, and their way is carried to the faces connected to
//! them. With nothing selected each connected surface follows the way of most of its faces. Edges
//! shared by three faces or more carry nothing. `0 BFC CW` blocks are taken into account.

use super::{OpError, OpResult, Report};
use crate::partedit::adjacency::{edge_key, Mesh};
use crate::partedit::bfc::Winding;
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OrientParams {}

pub fn orient(doc: &PartDoc, sel: &Selection, _: &OrientParams) -> Result<OpResult, OpError> {
    let mesh = Mesh::build(doc);
    let windings = doc.windings();
    let selected = sel.affected_prims(doc, Mesh::EPS);
    let clockwise: Vec<bool> = mesh.faces.iter().map(|f| windings.get(&f.prim) == Some(&Winding::Cw)).collect();
    // does `f` go through the edge from the lower point to the upper one, as it is seen?
    let ascending = |f: usize, a, b| {
        let (lo, hi) = edge_key(a, b);
        mesh.faces[f].edges().any(|e| e == (lo, hi)) != clockwise[f]
    };
    let mut flip: Vec<Option<bool>> = vec![None; mesh.faces.len()];
    let mut edit = Edit::default();
    let mut flipped = 0;
    for group in mesh.components() {
        let seeds: Vec<usize> = group.iter().copied().filter(|&f| selected.contains(&mesh.faces[f].prim)).collect();
        if !selected.is_empty() && seeds.is_empty() {
            continue;
        }
        let mut queue: std::collections::VecDeque<usize> = if seeds.is_empty() { group[..1].iter().copied().collect() } else { seeds.iter().copied().collect() };
        queue.iter().for_each(|&f| flip[f] = Some(false));
        // the faces reached only through an edge of three or more start their own walk
        let mut rest = group.iter();
        loop {
            while let Some(f) = queue.pop_front() {
                for (a, b) in mesh.faces[f].edges() {
                    let Some(around) = mesh.edge_faces.get(&edge_key(a, b)).filter(|x| x.len() == 2) else { continue };
                    for &n in around.iter().filter(|&&n| n != f) {
                        if flip[n].is_none() {
                            // the same direction as seen from both: one of them is the wrong way
                            let same = ascending(f, a, b) == ascending(n, a, b);
                            flip[n] = Some(flip[f].unwrap_or(false) != same);
                            queue.push_back(n);
                        }
                    }
                }
            }
            let Some(&next) = rest.find(|&&f| flip[f].is_none()) else { break };
            flip[next] = Some(false);
            queue.push_back(next);
        }
        let turned = group.iter().filter(|&&f| flip[f] == Some(true)).count();
        // nobody is the reference: keep the way of the majority
        let invert = seeds.is_empty() && turned * 2 > group.len();
        for &f in &group {
            if flip[f].unwrap_or(false) != invert {
                let id = mesh.faces[f].prim;
                let mut prim = doc.get(id).cloned().ok_or(OpError::NothingSelected)?;
                match &mut prim {
                    Prim::Tri { p, .. } => p.swap(1, 2),
                    Prim::Quad { p, .. } => p.swap(1, 3),
                    _ => continue,
                }
                edit.set(id, prim);
                flipped += 1;
            }
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.orient.done", counts: vec![flipped] } })
}
