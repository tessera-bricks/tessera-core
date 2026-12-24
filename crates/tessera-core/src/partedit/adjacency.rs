//! Vertex welding and the edge/face graph of a part.
//!
//! Ported in spirit from LDPartEditor's `VM03Adjacency`: LDraw has no shared vertices, every line
//! repeats its coordinates, so any tool that reasons about a surface first has to find which
//! points coincide. [`Mesh`] does that once and answers neighbour questions in O(1).

use super::{PartDoc, Prim, P3};
use crate::math::{cross, norm, sub};
use std::collections::{BTreeMap, HashMap};

/// A welded point: the coordinates rounded to [`Mesh::EPS`], so it is stable across edits (a
/// selection of keys survives the document being rebuilt).
pub type Key = [i64; 3];

pub fn key(p: P3, eps: f64) -> Key {
    [(p[0] / eps).round() as i64, (p[1] / eps).round() as i64, (p[2] / eps).round() as i64]
}

/// An edge, its two keys in increasing order.
pub type EdgeKey = (Key, Key);

pub fn edge_key(a: Key, b: Key) -> EdgeKey {
    if a <= b { (a, b) } else { (b, a) }
}

/// A triangle or quad of the part, with its welded corners.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub prim: u64,
    pub corners: Vec<Key>,
}

impl Face {
    /// Edges in winding order (a quad has four), each as `(from, to)` before ordering.
    pub fn edges(&self) -> impl Iterator<Item = (Key, Key)> + '_ {
        let n = self.corners.len();
        (0..n).map(move |i| (self.corners[i], self.corners[(i + 1) % n]))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub eps: f64,
    pub faces: Vec<Face>,
    /// Faces sharing each edge (indices into `faces`).
    pub edge_faces: BTreeMap<EdgeKey, Vec<usize>>,
    /// Type 2 lines on each edge, by line id.
    pub edge_lines: BTreeMap<EdgeKey, Vec<u64>>,
    /// Type 5 lines on each edge, by line id.
    pub edge_conds: BTreeMap<EdgeKey, Vec<u64>>,
    /// Faces touching each welded point.
    pub vertex_faces: HashMap<Key, Vec<usize>>,
    positions: HashMap<Key, P3>,
}

impl Mesh {
    /// Welding tolerance, in LDU: LDraw files are written with four decimals.
    pub const EPS: f64 = 1e-4;

    pub fn build(doc: &PartDoc) -> Mesh {
        Mesh::with_eps(doc, Mesh::EPS)
    }

    pub fn with_eps(doc: &PartDoc, eps: f64) -> Mesh {
        let mut m = Mesh { eps, ..Mesh::default() };
        for (id, p) in doc.prims() {
            match p {
                Prim::Tri { p, .. } => m.add_face(id, p),
                Prim::Quad { p, .. } => m.add_face(id, p),
                Prim::Line { p, .. } => {
                    let (a, b) = (m.weld(p[0]), m.weld(p[1]));
                    m.edge_lines.entry(edge_key(a, b)).or_default().push(id);
                }
                Prim::Cond { p, .. } => {
                    let (a, b) = (m.weld(p[0]), m.weld(p[1]));
                    m.edge_conds.entry(edge_key(a, b)).or_default().push(id);
                }
                Prim::Ref { .. } => {}
            }
        }
        m
    }

    fn weld(&mut self, p: P3) -> Key {
        let k = key(p, self.eps);
        self.positions.entry(k).or_insert(p);
        k
    }

    fn add_face(&mut self, prim: u64, pts: &[P3]) {
        let corners: Vec<Key> = pts.iter().map(|p| self.weld(*p)).collect();
        let i = self.faces.len();
        for (a, b) in (0..corners.len()).map(|j| (corners[j], corners[(j + 1) % corners.len()])) {
            if a != b {
                self.edge_faces.entry(edge_key(a, b)).or_default().push(i);
            }
        }
        for c in &corners {
            let v = self.vertex_faces.entry(*c).or_default();
            if !v.contains(&i) {
                v.push(i);
            }
        }
        self.faces.push(Face { prim, corners });
    }

    /// Position of a welded point (the first one met).
    pub fn position(&self, k: Key) -> Option<P3> {
        self.positions.get(&k).copied()
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Edges used by exactly one face: the border of the surface.
    pub fn boundary_edges(&self) -> Vec<EdgeKey> {
        self.edge_faces.iter().filter(|(_, f)| f.len() == 1).map(|(e, _)| *e).collect()
    }

    /// Edges shared by three faces or more: not a manifold surface.
    pub fn non_manifold_edges(&self) -> Vec<EdgeKey> {
        self.edge_faces.iter().filter(|(_, f)| f.len() > 2).map(|(e, _)| *e).collect()
    }

    /// Faces sharing an edge with `face`, without duplicates.
    pub fn neighbours(&self, face: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for (a, b) in self.faces[face].edges() {
            if let Some(fs) = self.edge_faces.get(&edge_key(a, b)) {
                for &f in fs {
                    if f != face && !out.contains(&f) {
                        out.push(f);
                    }
                }
            }
        }
        out
    }

    /// Connected groups of faces (sharing edges), each a list of indices into `faces`.
    pub fn components(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.faces.len()];
        let mut out = Vec::new();
        for start in 0..self.faces.len() {
            if seen[start] {
                continue;
            }
            let (mut stack, mut group) = (vec![start], Vec::new());
            seen[start] = true;
            while let Some(f) = stack.pop() {
                group.push(f);
                for n in self.neighbours(f) {
                    if !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
            group.sort_unstable();
            out.push(group);
        }
        out
    }

    /// Unit normal of a face from its winding, `None` for a degenerate one.
    pub fn normal(&self, face: usize) -> Option<P3> {
        let c = &self.faces[face].corners;
        let p: Vec<P3> = c.iter().map(|k| self.positions[k]).collect();
        if p.len() < 3 {
            return None;
        }
        // Newell's method: right for a (slightly) non-planar quad too.
        let mut n = [0.0; 3];
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let l = norm(n);
        (l > 1e-12).then(|| [n[0] / l, n[1] / l, n[2] / l])
    }

    /// Angle in degrees between the two faces on `edge` (0 = coplanar and continuing), `None`
    /// unless exactly two faces share it. Used by the edge detection (Edger2).
    pub fn dihedral(&self, edge: EdgeKey) -> Option<f64> {
        let fs = self.edge_faces.get(&edge)?;
        let [a, b] = fs[..] else { return None };
        let (na, nb) = (self.normal(a)?, self.normal(b)?);
        // Two faces wound consistently traverse a shared edge in opposite directions; when they
        // do not, one of them is flipped and the angle would be off by 180 degrees.
        let dir = |f: usize| self.faces[f].edges().find(|&(x, y)| edge_key(x, y) == edge).map(|(x, _)| x == edge.0);
        let same = dir(a)? == dir(b)?;
        let d = (na[0] * nb[0] + na[1] * nb[1] + na[2] * nb[2]).clamp(-1.0, 1.0);
        let ang = d.acos().to_degrees();
        Some(if same { 180.0 - ang } else { ang })
    }

    /// Area of a face (a quad as two triangles).
    pub fn area(&self, face: usize) -> f64 {
        let p: Vec<P3> = self.faces[face].corners.iter().map(|k| self.positions[k]).collect();
        (1..p.len().saturating_sub(1)).map(|i| 0.5 * norm(cross(sub(p[i], p[0]), sub(p[i + 1], p[0])))).sum()
    }
}

/// Welds points by distance, the way LDPE's tools do (`vertexWithinDist`): a point within `eps` of
/// an earlier representative joins it, otherwise it becomes one. Cluster ids are dense indices.
/// Unlike [`key`], two points a hair apart on either side of a rounding boundary still merge.
#[derive(Debug, Clone)]
pub struct Welder {
    eps: f64,
    cells: HashMap<[i64; 3], Vec<usize>>,
    reps: Vec<P3>,
}

impl Welder {
    pub fn new(eps: f64) -> Welder {
        Welder { eps: eps.max(1e-9), cells: HashMap::new(), reps: Vec::new() }
    }

    fn cell(&self, p: P3) -> [i64; 3] {
        [(p[0] / self.eps).floor() as i64, (p[1] / self.eps).floor() as i64, (p[2] / self.eps).floor() as i64]
    }

    /// Cluster of `p`, created if it is far from every representative.
    pub fn weld(&mut self, p: P3) -> usize {
        let c = self.cell(p);
        let mut best: Option<usize> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(ids) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &i in ids {
                            let r = self.reps[i];
                            let d = (r[0] - p[0]).powi(2) + (r[1] - p[1]).powi(2) + (r[2] - p[2]).powi(2);
                            if d < self.eps * self.eps && best.is_none_or(|b| i < b) {
                                best = Some(i);
                            }
                        }
                    }
                }
            }
        }
        best.unwrap_or_else(|| {
            self.reps.push(p);
            self.cells.entry(c).or_default().push(self.reps.len() - 1);
            self.reps.len() - 1
        })
    }

    /// The first point of a cluster.
    pub fn rep(&self, cluster: usize) -> P3 {
        self.reps[cluster]
    }

    pub fn len(&self) -> usize {
        self.reps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.reps.is_empty()
    }
}
