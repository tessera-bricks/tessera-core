//! Expands a model into placed parts, grouped for instanced rendering.

use crate::limits::{spend, MAX_DEPTH, MAX_PARTS, MAX_SUBMODELS, MAX_VISITS};
use crate::colors::{INHERIT_COLOR, INHERIT_EDGE_COLOR};
use crate::math::{det, from_ldraw, mul, Mat, IDENTITY};
use crate::parse::{normalize_file_name, parse_data, parse_mpd};
use crate::resolver::{FileResolver, Source};
use crate::types::{Command, LDrawFile};
use std::collections::{BTreeSet, HashMap};

/// One placed part, in the model's world space (LDraw axes, Y down).
#[derive(Debug, Clone, PartialEq)]
pub struct PartInstance {
    /// Stable id for selection / hiding: the index in the model as built. A part of a model (see
    /// [`ModelData::split`]) keeps the ids, so there it is not an index.
    pub id: u32,
    /// Normalised part file name, e.g. `3001.dat`.
    pub part: String,
    /// Colour code (16 if nothing in the model sets one).
    pub color: i32,
    pub matrix: Mat,
    /// 1-based, dense build step.
    pub step: u32,
    /// Negative-determinant transform: the part is a mirror image.
    pub mirrored: bool,
    /// Innermost sub-model this part was placed in: an index into `ModelData::nodes`.
    pub node: usize,
}

/// One placement of a sub-model (the main file is node 0). The same file placed twice gives two
/// nodes, so a left and a right door are told apart. Parts hang off the innermost node.
#[derive(Debug, Clone, PartialEq)]
pub struct SubmodelNode {
    pub id: usize,
    /// Normalised file name, e.g. `42110 - door1.ldr`.
    pub name: String,
    /// Node it was placed in; `None` for the main file.
    pub parent: Option<usize>,
    /// Number of parts in it, sub-models included.
    pub parts: usize,
}

/// All instances sharing (part, colour, mirrored): one instanced draw. Instances are sorted by
/// step (ascending), so the ones visible at step `s` are the first `count_up_to_step(s)`.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceGroup {
    pub part: String,
    pub color: i32,
    /// Mirrored instances have inverted triangle winding: draw with the opposite face side.
    pub mirrored: bool,
    /// 16 floats per instance, column-major 4x4.
    pub matrices: Vec<f32>,
    /// `PartInstance::id` per instance.
    pub ids: Vec<u32>,
    /// Build step per instance, ascending.
    pub steps: Vec<u32>,
}

impl InstanceGroup {
    /// Number of instances visible at build step `step`.
    pub fn count_up_to_step(&self, step: u32) -> usize {
        self.steps.partition_point(|&s| s <= step)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelData {
    pub name: String,
    pub instances: Vec<PartInstance>,
    /// The sub-model tree: which part belongs to which assembly.
    pub nodes: Vec<SubmodelNode>,
    pub groups: Vec<InstanceGroup>,
    /// Number of (non-empty) build steps.
    pub step_count: u32,
    /// Sub-models referenced but defined nowhere.
    pub missing: Vec<String>,
    /// References that are drawn but are not pieces: library primitives placed by the model itself (the
    /// segments of a flexible hose or string). They are in `instances` like the rest.
    pub primitives: BTreeSet<String>,
}

impl ModelData {
    /// Whether `instance` is a piece to count and to list, not a bare drawing primitive.
    pub fn is_piece(&self, instance: &PartInstance) -> bool {
        !self.primitives.contains(&instance.part)
    }

    /// Number of pieces in the model.
    pub fn piece_count(&self) -> usize {
        self.instances.iter().filter(|i| self.is_piece(i)).count()
    }

    /// Number of pieces in `node`, sub-models included.
    pub fn node_pieces(&self, node: usize) -> usize {
        let ids: std::collections::HashSet<u32> = self.subtree_instances(node).into_iter().collect();
        self.instances.iter().filter(|i| ids.contains(&i.id) && self.is_piece(i)).count()
    }

    /// `node` and every sub-model placed inside it, at any depth.
    pub fn subtree(&self, node: usize) -> Vec<usize> {
        let mut out = vec![node];
        let mut i = 0;
        while i < out.len() {
            let n = out[i];
            out.extend(self.nodes.iter().filter(|c| c.parent == Some(n)).map(|c| c.id));
            i += 1;
        }
        out
    }

    /// The ids of the parts that belong to `node` or to a sub-model inside it.
    pub fn subtree_instances(&self, node: usize) -> Vec<u32> {
        let nodes: std::collections::HashSet<usize> = self.subtree(node).into_iter().collect();
        self.instances.iter().filter(|i| nodes.contains(&i.node)).map(|i| i.id).collect()
    }

    /// Splits the model in two with the same sub-model tree: (the parts not in `ids`, the parts in
    /// `ids`). Part ids are kept, so a pick in either half names the same part. `recolor` paints
    /// the second half in one colour (a selection highlight); the same instance can then be drawn
    /// twice without fighting.
    pub fn split(&self, ids: &[u32], recolor: Option<i32>) -> (ModelData, ModelData) {
        let chosen: std::collections::HashSet<u32> = ids.iter().copied().collect();
        let make = |keep: bool| {
            let instances: Vec<PartInstance> = self
                .instances
                .iter()
                .filter(|i| chosen.contains(&i.id) == keep)
                .map(|i| PartInstance { color: if keep { recolor.unwrap_or(i.color) } else { i.color }, ..i.clone() })
                .collect();
            ModelData {
                name: self.name.clone(),
                groups: group_instances(&instances),
                instances,
                nodes: self.nodes.clone(),
                step_count: self.step_count,
                missing: self.missing.clone(),
                primitives: self.primitives.clone(),
            }
        };
        (make(false), make(true))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BuildModelOptions {
    /// Colour for parts whose whole ancestor chain uses 16.
    pub default_color: i32,
}

impl Default for BuildModelOptions {
    fn default() -> Self {
        BuildModelOptions { default_color: INHERIT_COLOR }
    }
}

fn is_part(name: &str) -> bool {
    name.ends_with(".dat")
}

struct Walker<'a, S: Source> {
    resolver: &'a mut FileResolver<S>,
    raw: Vec<PartInstance>, // `step` holds the raw (non-dense) step until the end
    nodes: Vec<SubmodelNode>,
    missing: Vec<String>,
    step: u32,
    /// Sub-file references leading to the file being walked, and to every part placed.
    path: Vec<u32>,
    paths: Vec<Vec<u32>>,
    /// Lines that may still be read (see [`MAX_VISITS`]).
    visits: usize,
}

impl<S: Source> Walker<'_, S> {
    fn walk(&mut self, file: &LDrawFile, parent: &Mat, color: i32, stack: &mut Vec<String>, node: usize) -> Result<(), String> {
        // which sub-file reference of this file we are at
        let mut next = 0;
        for cmd in &file.commands {
            if !spend(&mut self.visits) {
                return Err("Model too large: too many lines once its sub-models are expanded".into());
            }
            // a part placed on a `0 !:` line is a part all the same
            let cmd = match cmd {
                Command::Textured(inner) => inner,
                other => other,
            };
            let (c, matrix, name) = match cmd {
                Command::Step => {
                    self.step += 1;
                    continue;
                }
                Command::SubFile { color, matrix, file } => (*color, matrix, file),
                _ => continue,
            };
            let reference = next;
            next += 1;
            let m = mul(parent, &from_ldraw(matrix));
            let child_color = if c == INHERIT_COLOR || c == INHERIT_EDGE_COLOR { color } else { c };
            let key = normalize_file_name(name);

            if is_part(&key) {
                if self.raw.len() >= MAX_PARTS {
                    return Err(format!("Model too large: more than {MAX_PARTS} parts"));
                }
                self.paths.push(self.path.iter().copied().chain([reference]).collect());
                self.raw.push(PartInstance {
                    id: self.raw.len() as u32,
                    part: key,
                    color: child_color,
                    matrix: m,
                    step: self.step,
                    mirrored: det(&m) < 0.0,
                    node,
                });
                continue;
            }
            if stack.contains(&key) {
                continue; // cycle
            }
            match self.resolver.resolve(&key)? {
                None => {
                    if !self.missing.contains(&key) {
                        self.missing.push(key);
                    }
                }
                Some(sub) => {
                    if stack.len() >= MAX_DEPTH {
                        return Err(format!("Model too deep: more than {MAX_DEPTH} sub-models inside each other"));
                    }
                    if self.nodes.len() > MAX_SUBMODELS {
                        return Err(format!("Model too large: more than {MAX_SUBMODELS} sub-models placed"));
                    }
                    let id = self.nodes.len();
                    self.nodes.push(SubmodelNode { id, name: key.clone(), parent: Some(node), parts: 0 });
                    stack.push(key);
                    self.path.push(reference);
                    let r = self.walk(&sub, &m, child_color, stack, id);
                    self.path.pop();
                    stack.pop();
                    r?;
                }
            }
        }
        Ok(())
    }
}

/// Expands a model into placed parts.
///
/// - A reference to a `.dat` is a part. Anything else (`.ldr`, `.mpd`, embedded `0 FILE`
///   sections) is a sub-model and is expanded recursively.
/// - Steps are numbered flat and chronologically: `0 STEP` anywhere, sub-models included,
///   advances the counter. Empty steps are dropped, so numbers are dense.
/// - Colour 16 inherits from the parent; a fixed colour on a sub-model reference applies to
///   everything inside it that inherits.
pub fn build_model<S: Source>(
    resolver: &mut FileResolver<S>,
    main_name: &str,
    options: BuildModelOptions,
) -> Result<ModelData, String> {
    build_with_refs(resolver, main_name, options).map(|(model, _)| model)
}

/// [`build_model`], and for every instance (same order) the references that lead to it: the index,
/// among the sub-file lines of each file from the main one down, of the line that placed it or the
/// sub-model holding it. An editor uses it to find the line behind a part on screen.
fn build_with_refs<S: Source>(
    resolver: &mut FileResolver<S>,
    main_name: &str,
    options: BuildModelOptions,
) -> Result<(ModelData, Vec<Vec<u32>>), String> {
    let main = resolver.resolve(main_name)?.ok_or_else(|| format!("Model not found: {main_name}"))?;

    let mut w = Walker {
        resolver,
        raw: Vec::new(),
        nodes: vec![SubmodelNode { id: 0, name: normalize_file_name(&main.name), parent: None, parts: 0 }],
        missing: Vec::new(),
        step: 1,
        path: Vec::new(),
        paths: Vec::new(),
        visits: MAX_VISITS,
    };
    let mut stack = vec![normalize_file_name(&main.name)];
    w.walk(&main, &IDENTITY, options.default_color, &mut stack, 0)?;
    let Walker { resolver, raw, mut nodes, missing, paths, .. } = w;
    let primitives = raw.iter().map(|r| r.part.as_str()).collect::<BTreeSet<_>>().into_iter().filter(|p| resolver.is_primitive(p)).map(str::to_string).collect();

    for r in &raw {
        // every ancestor of the part's node counts it
        let mut n = Some(r.node);
        while let Some(i) = n {
            nodes[i].parts += 1;
            n = nodes[i].parent;
        }
    }

    // Dense, 1-based step numbers (drops steps that placed nothing).
    let rank: HashMap<u32, u32> =
        raw.iter().map(|r| r.step).collect::<BTreeSet<_>>().into_iter().zip(1..).collect();
    let step_count = rank.len() as u32;
    let instances: Vec<PartInstance> =
        raw.into_iter().map(|r| PartInstance { step: rank[&r.step], ..r }).collect();

    let model = ModelData {
        name: main.name.clone(),
        groups: group_instances(&instances),
        instances,
        nodes,
        step_count,
        missing,
        primitives,
    };
    Ok((model, paths))
}

/// [`build_model_from_text`] with the reference path of every instance (see [`build_with_refs`]).
pub fn build_model_with_refs_from_text<S: Source>(
    resolver: &mut FileResolver<S>,
    text: &str,
    options: BuildModelOptions,
) -> Result<(ModelData, Vec<Vec<u32>>), String> {
    let first = register_text(resolver, text)?;
    build_with_refs(resolver, &first, options)
}

fn register_text<S: Source>(resolver: &mut FileResolver<S>, text: &str) -> Result<String, String> {
    let files = parse_mpd(text);
    let first = files.first().ok_or("Empty model")?.name.clone();
    resolver.register_local(files);
    resolver.register_textures(parse_data(text));
    resolver.register_unofficial(text);
    Ok(first)
}

/// Parses model text, registers its `0 FILE` sections with the resolver and builds the first one.
pub fn build_model_from_text<S: Source>(
    resolver: &mut FileResolver<S>,
    text: &str,
    options: BuildModelOptions,
) -> Result<ModelData, String> {
    let first = register_text(resolver, text)?;
    build_model(resolver, &first, options)
}

/// Column-major 4x4 (the GPU layout) from a row-major 3x4.
pub fn to_column_major_4x4(m: &Mat) -> [f32; 16] {
    let [a, b, c, tx, d, e, f, ty, g, h, i, tz] = m.map(|v| v as f32);
    [a, d, g, 0., b, e, h, 0., c, f, i, 0., tx, ty, tz, 1.]
}

/// Groups instances by (part, colour, mirrored). Input must already be sorted by step.
pub fn group_instances(instances: &[PartInstance]) -> Vec<InstanceGroup> {
    let mut index: HashMap<(&str, i32, bool), usize> = HashMap::new();
    let mut groups: Vec<InstanceGroup> = Vec::new();
    for inst in instances {
        let i = *index.entry((&inst.part, inst.color, inst.mirrored)).or_insert_with(|| {
            groups.push(InstanceGroup {
                part: inst.part.clone(),
                color: inst.color,
                mirrored: inst.mirrored,
                matrices: Vec::new(),
                ids: Vec::new(),
                steps: Vec::new(),
            });
            groups.len() - 1
        });
        let g = &mut groups[i];
        g.matrices.extend(to_column_major_4x4(&inst.matrix));
        g.ids.push(inst.id);
        g.steps.push(inst.step);
    }
    groups
}
