//! Unrectifier: the reverse of the Rectifier. Port of LDPE's `Unrectifier`: the references to
//! `rect.dat`, `rect1.dat`, `rect2a.dat`, `rect2p.dat` and `rect3.dat` are replaced by what they
//! contain, and the quads can be cut into triangles too. The five files are tiny and fixed, so they
//! are built in: no library is needed.

use super::split::split_quad;
use super::{OpError, OpResult, Report, Scope};
use crate::math::apply;
use crate::partedit::adjacency::Mesh;
use crate::partedit::edit::Edit;
use crate::partedit::select::Selection;
use crate::partedit::{PartDoc, Prim, P3};

#[derive(Debug, Clone, PartialEq)]
pub struct UnrectifierParams {
    /// Cut every quad of the part into two triangles after inlining.
    pub split_quads: bool,
    pub scope: Scope,
}

impl Default for UnrectifierParams {
    fn default() -> Self {
        UnrectifierParams { split_quads: true, scope: Scope::File }
    }
}

const A: P3 = [1.0, 0.0, 1.0];
const B: P3 = [-1.0, 0.0, 1.0];
const C: P3 = [-1.0, 0.0, -1.0];
const D: P3 = [1.0, 0.0, -1.0];

/// What a rect file contains: its edge lines (colour 24), then the quad (colour 16).
fn rect_lines(name: &str) -> Option<Vec<[P3; 2]>> {
    Some(match name {
        "rect.dat" => vec![[A, B], [B, C], [C, D], [D, A]],
        "rect1.dat" => vec![[D, A]],
        "rect2a.dat" => vec![[A, B], [D, A]],
        "rect2p.dat" => vec![[A, B], [C, D]],
        "rect3.dat" => vec![[A, B], [A, D], [B, C]],
        _ => return None,
    })
}

fn short_name(file: &str) -> String {
    file.trim().replace('\\', "/").rsplit('/').next().unwrap_or("").to_lowercase()
}

pub fn unrectifier(doc: &PartDoc, sel: &Selection, p: &UnrectifierParams) -> Result<OpResult, OpError> {
    if p.scope == Scope::Selection && sel.is_empty() {
        return Err(OpError::NothingSelected);
    }
    let chosen = (p.scope == Scope::Selection).then(|| sel.affected_prims(doc, Mesh::EPS));
    let mut edit = Edit::default();
    let (mut rects, mut split) = (0usize, 0usize);
    for (id, prim) in doc.prims() {
        if chosen.as_ref().is_some_and(|c| !c.contains(&id)) {
            continue;
        }
        match prim {
            Prim::Ref { color, matrix, file } => {
                let Some(lines) = rect_lines(&short_name(file)) else { continue };
                let at = |q: P3| apply(matrix, q[0], q[1], q[2]);
                let mut out: Vec<Prim> = lines.iter().map(|l| Prim::Line { color: 24, p: [at(l[0]), at(l[1])] }).collect();
                let quad = [at(B), at(C), at(D), at(A)];
                if p.split_quads {
                    out.extend(split_quad(*color, &quad));
                    split += 1;
                } else {
                    out.push(Prim::Quad { color: *color, p: quad });
                }
                edit.replace(id, out);
                rects += 1;
            }
            Prim::Quad { color, p: v } if p.split_quads => {
                edit.replace(id, split_quad(*color, v));
                split += 1;
            }
            _ => {}
        }
    }
    Ok(OpResult { edit, report: Report { key: "op.unrectifier.done", counts: vec![rects, split] } })
}
