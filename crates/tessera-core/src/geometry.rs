//! Flattens LDraw parts (recursively, through sub-files) into per-part geometry.
//!
//! Every file is flattened once and cached (primitives like `stud.dat` are shared by thousands of
//! parts); parents just transform and recolour the cached result.

use crate::limits::{MAX_BUILD_FLOATS, MAX_DEPTH, MAX_PART_FLOATS};
use crate::colors::{resolve_color, ColorTable, DEFAULT_COLOR, DIRECT_COLOR, INHERIT_COLOR, INHERIT_EDGE_COLOR};
use crate::math::{apply, det, from_ldraw, Mat};
use crate::parse::normalize_file_name;
use crate::resolver::{FileResolver, Source, Texture};
use crate::types::{Command, Texmap, Winding};
use std::collections::HashMap;
use std::sync::Arc;

/// Triangles (faces) or line segments (edges) sharing one colour key.
///
/// `color` is an LDraw code in the context of the *root part*: 16 = the instance's main colour,
/// 24 = its edge colour, anything else a fixed colour (table code or direct `0x2RRGGBB`).
#[derive(Debug, Clone, PartialEq)]
pub struct GeometryGroup {
    pub color: i32,
    /// True for geometry that is not BFC-certified (or NOCLIP): render double-sided.
    pub double_sided: bool,
    /// Faces: 9 floats per triangle. Edges: 6 per segment. Conditional: 12 per segment.
    pub positions: Vec<f32>,
    /// The image drawn over the colour (faces only).
    pub texture: Option<Arc<Texture>>,
    /// With `texture`: 2 floats per vertex, (0, 0) the image's top-left corner. Empty otherwise.
    pub uvs: Vec<f32>,
}

/// Part flattened to world-less geometry in LDraw space (LDU, Y pointing down).
/// Triangles are counter-clockwise seen from outside, in LDraw space.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartGeometry {
    pub name: String,
    pub faces: Vec<GeometryGroup>,
    pub edges: Vec<GeometryGroup>,
    /// Conditional (type 5) lines: `p1 p2 p3 p4`, 12 floats per segment.
    pub conditional: Vec<GeometryGroup>,
    /// Sub-files that could not be resolved anywhere.
    pub missing: Vec<String>,
    /// Top studs (`stud*.dat` primitives): the origin of each is on the top surface of the body.
    pub studs: Vec<[f32; 3]>,
    /// The way each stud of `studs` points (a unit vector; `[0, -1, 0]` is up).
    pub stud_axes: Vec<[f32; 3]>,
    /// Underside tubes (`stud3.dat`, `stud4.dat`...): where another part's stud plugs in.
    pub tubes: Vec<[f32; 3]>,
}

/// What a `stud*.dat` primitive is, judged by its name (LDraw primitive naming, public spec).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudKind {
    /// Rises above the top surface of a part.
    Top,
    /// Sits in the underside of a part.
    Tube,
}

/// Classifies a normalised file name: `stud.dat`, `stud2.dat`, `stud6.dat`... are top studs;
/// the tube family (`stud3`, `stud4`, `stud4a`, `stud8`, `stud12`, `stud16`, `stud23`) is the
/// underside. Anything else is not a connection primitive.
pub fn stud_kind(name: &str) -> Option<StudKind> {
    let stem = name.rsplit('/').next()?.strip_suffix(".dat")?.strip_prefix("stud")?;
    if stem.is_empty() {
        return Some(StudKind::Top);
    }
    let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
    let n: u32 = digits.parse().ok()?; // "studa", "stud-x"... are not stud primitives
    Some(if matches!(n, 3 | 4 | 8 | 12 | 16 | 23) { StudKind::Tube } else { StudKind::Top })
}

/// Insertion-ordered groups keyed by (colour, double-sided, image name).
#[derive(Default)]
struct Groups {
    index: HashMap<(i32, bool, Option<String>), usize>,
    list: Vec<GeometryGroup>,
}

impl Groups {
    fn pos(&mut self, color: i32, double_sided: bool) -> &mut Vec<f32> {
        &mut self.group(color, double_sided, None).positions
    }

    fn group(&mut self, color: i32, double_sided: bool, texture: Option<&Arc<Texture>>) -> &mut GeometryGroup {
        let key = (color, double_sided, texture.map(|t| t.name.clone()));
        let i = *self.index.entry(key).or_insert_with(|| {
            self.list.push(GeometryGroup { color, double_sided, positions: Vec::new(), texture: texture.cloned(), uvs: Vec::new() });
            self.list.len() - 1
        });
        &mut self.list[i]
    }

    fn freeze(self) -> Vec<GeometryGroup> {
        self.list.into_iter().filter(|g| !g.positions.is_empty()).collect()
    }
}

pub struct GeometryBuilder<S: Source> {
    resolver: FileResolver<S>,
    colors: ColorTable,
    cache: HashMap<String, Arc<PartGeometry>>,
    /// Coordinates made by the build going on (see [`MAX_BUILD_FLOATS`]).
    built: usize,
}

/// How many coordinates a geometry holds.
fn floats(g: &PartGeometry) -> usize {
    let groups = g.faces.iter().chain(&g.edges).chain(&g.conditional);
    groups.map(|g| g.positions.len() + g.uvs.len()).sum::<usize>() + 3 * (g.studs.len() + g.tubes.len())
}

impl<S: Source> GeometryBuilder<S> {
    pub fn new(resolver: FileResolver<S>, colors: ColorTable) -> Self {
        GeometryBuilder { resolver, colors, cache: HashMap::new(), built: 0 }
    }

    /// The description of a library part (`Brick 2 x 4`), read from its file.
    pub fn part_description(&self, part: &str) -> Option<String> {
        self.resolver.description(part)
    }

    /// The text of a library file.
    pub fn part_text(&self, part: &str) -> Option<String> {
        self.resolver.raw(part)
    }

    /// Where a part comes from.
    pub fn part_origin(&self, part: &str) -> crate::resolver::PartOrigin {
        self.resolver.origin(part)
    }

    pub fn resolver_mut(&mut self) -> &mut FileResolver<S> {
        &mut self.resolver
    }

    /// Drops what was built under this name: a section of the model that has changed.
    pub fn forget(&mut self, name: &str) {
        self.cache.remove(&normalize_file_name(name));
    }

    /// Runs `export` with the images of the library left out, so that their parts are drawn with
    /// the polygons the library gives for programs without textures: the exports write no image.
    pub(crate) fn without_library_textures<T>(&mut self, export: impl FnOnce(&mut Self) -> T) -> T {
        self.resolver.use_library_textures = false;
        self.cache.clear();
        let out = export(self);
        self.resolver.use_library_textures = true;
        self.cache.clear();
        out
    }

    pub fn build(&mut self, name: &str) -> Result<Arc<PartGeometry>, String> {
        self.built = 0;
        self.flatten(&normalize_file_name(name), &mut Vec::new())
    }

    /// Colour key of the edges of colour `code`, as seen from the parent's context.
    fn edge_key(&self, code: i32) -> i32 {
        if code == INHERIT_COLOR || code == INHERIT_EDGE_COLOR {
            return INHERIT_EDGE_COLOR;
        }
        DIRECT_COLOR | resolve_color(&self.colors, code, DEFAULT_COLOR).edge as i32
    }

    fn flatten(&mut self, key: &str, stack: &mut Vec<String>) -> Result<Arc<PartGeometry>, String> {
        if stack.iter().any(|s| s == key) {
            return Ok(Arc::new(PartGeometry { name: key.into(), ..Default::default() })); // cycle
        }
        if let Some(g) = self.cache.get(key) {
            return Ok(g.clone());
        }
        if stack.len() >= MAX_DEPTH {
            return Err(format!("{key}: more than {MAX_DEPTH} files inside each other"));
        }
        stack.push(key.to_string());
        let result = self.compute(key, stack);
        stack.pop();
        let geo = Arc::new(result?);
        self.cache.insert(key.to_string(), geo.clone());
        Ok(geo)
    }

    fn compute(&mut self, key: &str, stack: &mut Vec<String>) -> Result<PartGeometry, String> {
        let Some(file) = self.resolver.resolve(key)? else {
            return Ok(PartGeometry { name: key.into(), missing: vec![key.into()], ..Default::default() });
        };

        let (mut faces, mut edges, mut conditional) = (Groups::default(), Groups::default(), Groups::default());
        let mut missing: Vec<String> = Vec::new();
        let (mut studs, mut tubes): (Vec<[f32; 3]>, Vec<[f32; 3]>) = (Vec::new(), Vec::new());
        let mut stud_axes: Vec<[f32; 3]> = Vec::new();

        // BFC state of *this* file.
        let (mut certified, mut ccw, mut clip, mut invert_next) = (false, true, true, false);

        // The `!TEXMAP` blocks open here. A mapping whose image is missing is kept too, so that its
        // END closes the right block.
        let mut maps: Vec<OpenMap> = Vec::new();

        let mut expanded = 0usize;

        for cmd in &file.commands {
            match cmd {
                Command::Texmap { next, map } => {
                    let texture = self.resolver.texture(&map.image);
                    maps.push(OpenMap { map: map.clone(), texture, next: *next, fallback: false });
                    continue;
                }
                Command::TexmapFallback => {
                    if let Some(m) = maps.last_mut() {
                        m.fallback = true;
                    }
                    continue;
                }
                Command::TexmapEnd => {
                    maps.pop();
                    continue;
                }
                _ => {}
            }
            let active = maps.last().and_then(|m| m.texture.as_ref().map(|t| (m.map.clone(), t.clone(), m.fallback)));
            if maps.last().is_some_and(|m| m.next) {
                maps.pop();
            }
            let cmd = match (cmd, &active) {
                (_, Some((_, _, true))) => continue, // fallback of a texture that is shown
                (Command::Textured(inner), Some(_)) => inner,
                (Command::Textured(_), None) => continue,
                (other, _) => other,
            };
            let mapping = active.as_ref().map(|(m, t, _)| (m, t));
            match cmd {
                Command::Bfc(b) => {
                    if let Some(c) = b.certified {
                        certified = c;
                    }
                    if let Some(w) = b.winding {
                        ccw = w == Winding::Ccw;
                    }
                    if let Some(c) = b.clip {
                        clip = c;
                    }
                    if b.invert_next {
                        invert_next = true;
                    }
                }
                Command::Triangle { color, points } => {
                    let flip = certified && !ccw;
                    let group = faces.group(*color, !(certified && clip), mapping.map(|m| m.1));
                    let from = group.positions.len();
                    push_tri(&mut group.positions, points, [0, 1, 2], flip);
                    if let Some((map, _)) = mapping {
                        map_uvs(map, &group.positions[from..], &mut group.uvs);
                    }
                }
                Command::Quad { color, points } => {
                    let flip = certified && !ccw;
                    let group = faces.group(*color, !(certified && clip), mapping.map(|m| m.1));
                    let from = group.positions.len();
                    push_tri(&mut group.positions, points, [0, 1, 2], flip);
                    push_tri(&mut group.positions, points, [0, 2, 3], flip);
                    if let Some((map, _)) = mapping {
                        map_uvs(map, &group.positions[from..], &mut group.uvs);
                    }
                }
                Command::Line { color, points } => edges.pos(*color, false).extend_from_slice(points),
                Command::Conditional { color, points } => {
                    conditional.pos(*color, false).extend_from_slice(points)
                }
                Command::SubFile { color, matrix, file } => {
                    let m = from_ldraw(matrix);
                    let invert = (det(&m) < 0.0) != invert_next;
                    invert_next = false;
                    let child = self.flatten(&normalize_file_name(file), stack)?;
                    // sub-files are what multiplies: their size is counted before it is copied
                    expanded = expanded.saturating_add(floats(&child));
                    if expanded > MAX_PART_FLOATS {
                        return Err(format!("{key}: too much geometry once its sub-files are expanded"));
                    }
                    for name in &child.missing {
                        if !missing.contains(name) {
                            missing.push(name.clone());
                        }
                    }
                    self.merge(&mut faces, &child.faces, &m, invert, *color, mapping);
                    self.merge(&mut edges, &child.edges, &m, false, *color, None);
                    self.merge(&mut conditional, &child.conditional, &m, false, *color, None);
                    let to_world = |p: &[f32; 3]| apply(&m, p[0] as f64, p[1] as f64, p[2] as f64).map(|c| c as f32);
                    studs.extend(child.studs.iter().map(to_world));
                    let zero = to_world(&[0.0; 3]);
                    let turned = |d: &[f32; 3]| {
                        let to = to_world(d);
                        let v = [0, 1, 2].map(|i| to[i] - zero[i]);
                        let long = v.iter().map(|c| c * c).sum::<f32>().sqrt();
                        if long > 1e-6 { v.map(|c| c / long) } else { *d }
                    };
                    stud_axes.extend(child.stud_axes.iter().map(turned));
                    tubes.extend(child.tubes.iter().map(to_world));
                    // A connection primitive is itself a connection point, at its own origin.
                    let origin = to_world(&[0.0; 3]);
                    match stud_kind(&normalize_file_name(file)) {
                        // a stud primitive stands up its own -Y
                        Some(StudKind::Top) => {
                            studs.push(origin);
                            stud_axes.push(turned(&[0.0, -1.0, 0.0]));
                        }
                        Some(StudKind::Tube) => tubes.push(origin),
                        None => {}
                    }
                }
                Command::Step | Command::Texmap { .. } | Command::TexmapFallback | Command::TexmapEnd | Command::Textured(_) => {}
            }
        }

        let geometry = PartGeometry {
            name: key.into(),
            faces: faces.freeze(),
            edges: edges.freeze(),
            conditional: conditional.freeze(),
            missing,
            studs,
            stud_axes,
            tubes,
        };
        // every file kept counts: a chain of files can each hold a copy of the same large one
        self.built = self.built.saturating_add(floats(&geometry));
        if self.built > MAX_BUILD_FLOATS {
            return Err(format!("{key}: too much geometry once its sub-files are expanded"));
        }
        Ok(geometry)
    }

    /// Appends `src` into `dst`, transformed by `m` and recoloured for parent colour `code`.
    /// `mapping` is the parent's texture around the reference: it covers what has none of its own.
    fn merge(&self, dst: &mut Groups, src: &[GeometryGroup], m: &Mat, flip: bool, code: i32, mapping: Option<(&Texmap, &Arc<Texture>)>) {
        for g in src {
            let color = match g.color {
                INHERIT_COLOR => code,
                INHERIT_EDGE_COLOR => self.edge_key(code),
                c => c,
            };
            let mapping = if g.texture.is_some() { None } else { mapping };
            let group = dst.group(color, g.double_sided, g.texture.as_ref().or(mapping.map(|m| m.1)));
            let from = group.positions.len();
            // image coordinates follow their vertices, swapped like them
            if flip {
                for tri in g.uvs.as_chunks::<6>().0 {
                    for v in [0, 2, 1] {
                        group.uvs.extend_from_slice(&tri[v * 2..v * 2 + 2]);
                    }
                }
            } else {
                group.uvs.extend_from_slice(&g.uvs);
            }
            let out = &mut group.positions;
            let s = &g.positions;
            let pt = |o: usize| apply(m, s[o] as f64, s[o + 1] as f64, s[o + 2] as f64);
            if flip {
                for tri in (0..s.len() / 9).map(|n| n * 9) {
                    // triangle v0 v1 v2 -> v0 v2 v1
                    for v in [0, 2, 1] {
                        out.extend(pt(tri + v * 3).map(|c| c as f32));
                    }
                }
            } else {
                for o in (0..s.len()).step_by(3) {
                    out.extend(pt(o).map(|c| c as f32));
                }
            }
            if let Some((map, _)) = mapping {
                map_uvs(map, &group.positions[from..], &mut group.uvs);
            }
        }
    }
}

struct OpenMap {
    map: Texmap,
    texture: Option<Arc<Texture>>,
    /// `TEXMAP NEXT`: closes after one command.
    next: bool,
    fallback: bool,
}

/// Image coordinates of `positions` (xyz triples) under a planar mapping: each point is projected
/// onto the plane of the three corners and expressed along the image's top and left edges. This is
/// the specification's rule when the edges are at right angles, and stays exact when they are not.
fn map_uvs(map: &Texmap, positions: &[f32], uvs: &mut Vec<f32>) {
    let p = &map.points;
    let a = [p[3] - p[0], p[4] - p[1], p[5] - p[2]];
    let b = [p[6] - p[0], p[7] - p[1], p[8] - p[2]];
    let dot = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let (aa, ab, bb) = (dot(a, a), dot(a, b), dot(b, b));
    let det = aa * bb - ab * ab;
    for v in positions.as_chunks::<3>().0 {
        let d = [v[0] - p[0], v[1] - p[1], v[2] - p[2]];
        let (da, db) = (dot(d, a), dot(d, b));
        let uv = if det.abs() > f32::EPSILON { [(bb * da - ab * db) / det, (aa * db - ab * da) / det] } else { [0.0, 0.0] };
        uvs.extend_from_slice(&uv);
    }
}

fn push_tri(out: &mut Vec<f32>, p: &[f32], idx: [usize; 3], flip: bool) {
    let [a, b, c] = idx;
    let order = if flip { [a, c, b] } else { [a, b, c] };
    for i in order {
        out.extend_from_slice(&p[i * 3..i * 3 + 3]);
    }
}
