//! Selection of a part by vertex, edge, face or sub-file.
//!
//! Vertices and edges are held as welded [`Key`]s (not line ids) so that selecting a corner
//! selects every line that meets there, and the selection survives an operation rebuilding lines.

use super::adjacency::{edge_key, key, EdgeKey, Key, Mesh};
use super::{PartDoc, Prim, P3};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    Vertex,
    Edge,
    #[default]
    Face,
    Subfile,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub mode: Mode,
    pub vertices: BTreeSet<Key>,
    pub edges: BTreeSet<EdgeKey>,
    /// Faces (type 3, 4), lines (2, 5) and sub-files (1) by line id.
    pub prims: BTreeSet<u64>,
}

impl Selection {
    pub fn new(mode: Mode) -> Selection {
        Selection { mode, ..Selection::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() && self.edges.is_empty() && self.prims.is_empty()
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
        self.edges.clear();
        self.prims.clear();
    }

    /// Selects one thing, alone or added to the selection (shift / ⌘); adding what is already
    /// there removes it. One kind of thing at a time: picking another kind starts over.
    pub fn pick_vertex(&mut self, k: Key, add: bool) {
        if !add {
            self.clear();
        }
        self.edges.clear();
        self.prims.clear();
        flip(&mut self.vertices, k, add);
    }

    pub fn pick_edge(&mut self, e: EdgeKey, add: bool) {
        if !add {
            self.clear();
        }
        self.vertices.clear();
        self.prims.clear();
        flip(&mut self.edges, e, add);
    }

    pub fn pick_prim(&mut self, id: u64, add: bool) {
        if !add {
            self.clear();
        }
        self.vertices.clear();
        self.edges.clear();
        flip(&mut self.prims, id, add);
    }

    /// Welded points concerned, whatever the mode: the vertices, the ends of the edges, the corners
    /// of the selected lines.
    pub fn points(&self, doc: &PartDoc, eps: f64) -> BTreeSet<Key> {
        let mut out = self.vertices.clone();
        for (a, b) in &self.edges {
            out.insert(*a);
            out.insert(*b);
        }
        for id in &self.prims {
            if let Some(p) = doc.get(*id) {
                out.extend(corners(p, eps));
            }
        }
        out
    }

    /// Lines that move or change when the selection does: with vertices or edges selected, every
    /// line having a selected corner; otherwise the selected lines.
    pub fn affected_prims(&self, doc: &PartDoc, eps: f64) -> BTreeSet<u64> {
        let mut out = self.prims.clone();
        let pts = self.points(doc, eps);
        if !self.vertices.is_empty() || !self.edges.is_empty() {
            for (id, p) in doc.prims() {
                if !matches!(p, Prim::Ref { .. }) && corners(p, eps).iter().any(|k| pts.contains(k)) {
                    out.insert(id);
                }
            }
        }
        out
    }

    /// Selects every face of the connected surface around face `prim` (double click).
    pub fn select_connected(&mut self, mesh: &Mesh, prim: u64) {
        let Some(start) = mesh.faces.iter().position(|f| f.prim == prim) else { return };
        if let Some(group) = mesh.components().into_iter().find(|g| g.contains(&start)) {
            self.prims.extend(group.into_iter().map(|i| mesh.faces[i].prim));
        }
    }

    /// Selects the faces having the same colour as `prim`.
    pub fn select_same_colour(&mut self, doc: &PartDoc, prim: u64) {
        let Some(c) = doc.get(prim).map(Prim::color) else { return };
        self.prims.extend(doc.prims().filter(|(_, p)| p.color() == c && matches!(p, Prim::Tri { .. } | Prim::Quad { .. })).map(|(i, _)| i));
    }

    /// Selects what lies inside the screen rectangle: `project` maps a point to the screen (None
    /// when behind the camera), `rect` is `[x0, y0, x1, y1]`. Vertices and faces are taken when
    /// all their points are inside (a face) or the point is (a vertex); edges when both ends are.
    pub fn select_rect(&mut self, doc: &PartDoc, rect: [f32; 4], project: impl Fn(P3) -> Option<[f32; 2]>, eps: f64) {
        let inside = |p: P3| project(p).is_some_and(|s| s[0] >= rect[0] && s[0] <= rect[2] && s[1] >= rect[1] && s[1] <= rect[3]);
        let mesh = Mesh::with_eps(doc, eps);
        match self.mode {
            Mode::Vertex => {
                for k in mesh.vertex_faces.keys().chain(mesh.edge_lines.keys().flat_map(|(a, b)| [a, b])) {
                    if mesh.position(*k).is_some_and(inside) {
                        self.vertices.insert(*k);
                    }
                }
            }
            Mode::Edge => {
                for e in mesh.edge_faces.keys().chain(mesh.edge_lines.keys()).chain(mesh.edge_conds.keys()) {
                    if mesh.position(e.0).is_some_and(inside) && mesh.position(e.1).is_some_and(inside) {
                        self.edges.insert(*e);
                    }
                }
            }
            Mode::Face | Mode::Subfile => {
                for (id, p) in doc.prims() {
                    let take = match (self.mode, p) {
                        (Mode::Face, Prim::Tri { .. } | Prim::Quad { .. }) => p.points().into_iter().all(inside),
                        (Mode::Subfile, Prim::Ref { .. }) => p.points().into_iter().all(inside),
                        _ => false,
                    };
                    if take {
                        self.prims.insert(id);
                    }
                }
            }
        }
    }

    /// Drops what no longer exists (after an operation removed lines).
    pub fn retain_existing(&mut self, doc: &PartDoc) {
        self.prims.retain(|i| doc.get(*i).is_some());
    }
}

/// Adds `v`; when `add` is set and it was there, removes it instead.
fn flip<T: Ord>(set: &mut BTreeSet<T>, v: T, add: bool) {
    if add && set.contains(&v) {
        set.remove(&v);
    } else {
        set.insert(v);
    }
}

fn corners(p: &Prim, eps: f64) -> Vec<Key> {
    p.points().into_iter().map(|q| key(q, eps)).collect()
}

/// `edge_key` re-exported for callers building an edge from two points.
pub fn edge_of(a: P3, b: P3, eps: f64) -> EdgeKey {
    edge_key(key(a, eps), key(b, eps))
}
