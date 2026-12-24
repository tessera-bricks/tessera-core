//! Building-instruction data derived from a model: what each build step adds, the parts needed per
//! step and overall, repeated sub-assemblies ("x2") and page layout. No rendering here.

use crate::bom::{bill, BomLine};
use crate::model::{ModelData, PartInstance};
use std::collections::{BTreeMap, HashMap};

/// A sub-model built several times within one step (e.g. two identical wheels): shown once with a
/// "xN" multiplier in the instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubAssembly {
    /// Normalised file name of the sub-model.
    pub name: String,
    /// How many times it is placed in the step.
    pub count: usize,
    /// The sub-model placements (`ModelData::nodes` ids), ascending.
    pub nodes: Vec<usize>,
}

/// What one build step adds.
#[derive(Debug, Clone, PartialEq)]
pub struct StepInfo {
    /// 1-based.
    pub step: u32,
    /// Ids of the parts added in this step, ascending.
    pub added: Vec<u32>,
    /// Parts needed by this step (the callout box: "1x, 1x, 2x").
    pub bom: Vec<BomLine>,
    pub sub_assemblies: Vec<SubAssembly>,
}

fn instances_of_step(model: &ModelData, step: u32) -> impl Iterator<Item = &PartInstance> {
    model.instances.iter().filter(move |i| i.step == step)
}

/// Ids of the parts added exactly at `step`.
pub fn added_in_step(model: &ModelData, step: u32) -> Vec<u32> {
    let mut ids: Vec<u32> = instances_of_step(model, step).map(|i| i.id).collect();
    ids.sort_unstable();
    ids
}

/// Ids of the parts already placed before `step` (drawn faded in the instructions).
pub fn existing_before(model: &ModelData, step: u32) -> Vec<u32> {
    let mut ids: Vec<u32> = model.instances.iter().filter(|i| i.step < step).map(|i| i.id).collect();
    ids.sort_unstable();
    ids
}

/// The model restricted to the parts of `step` only, built with [`ModelData::split`] semantics.
/// Returns (parts before the step, parts added by the step).
pub fn split_at_step(model: &ModelData, step: u32) -> (ModelData, ModelData) {
    let (rest, added) = model.split(&added_in_step(model, step), None);
    // `rest` also holds the later steps: keep only the earlier ones.
    let instances: Vec<PartInstance> = rest.instances.iter().filter(|i| i.step < step).cloned().collect();
    let before = ModelData { groups: crate::model::group_instances(&instances), instances, ..rest };
    (before, added)
}

/// Bill of materials of the parts added at `step`.
pub fn step_bom(model: &ModelData, step: u32) -> Vec<BomLine> {
    bill(model, instances_of_step(model, step))
}

/// Sub-models placed more than once in `step` with all their parts in that step (a sub-model
/// split across steps is not a repeatable unit). Only the repeated ones are returned.
pub fn sub_assemblies(model: &ModelData, step: u32) -> Vec<SubAssembly> {
    // A node counts for this step if every part of its subtree is added in this step.
    let mut parts_in_step: HashMap<usize, usize> = HashMap::new();
    for i in instances_of_step(model, step) {
        // credit the part to its node and every ancestor
        let mut n = Some(i.node);
        while let Some(id) = n {
            *parts_in_step.entry(id).or_default() += 1;
            n = model.nodes.get(id).and_then(|x| x.parent);
        }
    }
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for node in model.nodes.iter().skip(1) {
        let full = parts_in_step.get(&node.id).copied().unwrap_or(0);
        if node.parts > 0 && full == node.parts {
            // keep only outermost units: skip nodes whose parent is entirely in this step too
            let parent_full = node
                .parent
                .filter(|&p| p != 0)
                .is_some_and(|p| parts_in_step.get(&p).copied().unwrap_or(0) == model.nodes[p].parts);
            if !parent_full {
                by_name.entry(node.name.as_str()).or_default().push(node.id);
            }
        }
    }
    by_name
        .into_iter()
        .filter(|(_, nodes)| nodes.len() > 1)
        .map(|(name, nodes)| SubAssembly { name: name.to_string(), count: nodes.len(), nodes })
        .collect()
}

/// One [`StepInfo`] per build step, in order.
pub fn steps(model: &ModelData) -> Vec<StepInfo> {
    (1..=model.step_count)
        .map(|step| StepInfo {
            step,
            added: added_in_step(model, step),
            bom: step_bom(model, step),
            sub_assemblies: sub_assemblies(model, step),
        })
        .collect()
}

/// A chapter of the instructions: consecutive steps that build the same assembly (a "block" of the
/// model: the front axle, the roof, a door...).
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    /// The assembly's name, from its file name (`frontaxle`): what the chapter is called unless the
    /// author gave it another title.
    pub name: String,
    /// 1-based, both included.
    pub first_step: u32,
    pub last_step: u32,
    /// The blocks (sub-model nodes) the chapter builds: more than one when short blocks were joined.
    pub blocks: Vec<usize>,
    /// The node the blocks hang under (see [`chapters`]).
    pub root: usize,
}

impl Chapter {
    /// How many steps the chapter has.
    pub fn len(&self) -> u32 {
        self.last_step + 1 - self.first_step
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Whether a part belongs to one of the chapter's blocks, so a picture of the chapter can leave out
    /// the rest of the model. The root assembly's own parts are a block like another (the frame the
    /// others hang on): they are shown for the chapters that build them, and for those only.
    pub fn shows(&self, model: &ModelData, inst: &PartInstance) -> bool {
        self.blocks.contains(&block_of(model, self.root, inst.node))
    }
}

/// The block of a node: the child of `root` it hangs under, or `root` itself for the root's own parts.
fn block_of(model: &ModelData, root: usize, mut node: usize) -> usize {
    while let Some(parent) = model.nodes.get(node).and_then(|n| n.parent) {
        if parent == root {
            return node;
        }
        node = parent;
    }
    root
}

/// A readable name for a sub-model file: no extension, and no leading `<model> - ` prefix
/// (`42110 - frontaxle.ldr` is `frontaxle`).
pub fn block_name(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    stem.split_once(" - ").map_or(stem, |(_, rest)| rest).trim().to_string()
}

/// The chapters of the instructions, from the model's blocks: the sub-models placed in the first
/// assembly that holds several (a model whose main file only places one sub-model, which places
/// others, is read from that one). Each step belongs to the block most of its parts come from;
/// consecutive steps of one block make a chapter. A block of fewer than `min_steps` steps is not a
/// chapter of its own: it joins the one before it (or after it, at the start).
pub fn chapters(model: &ModelData, min_steps: u32) -> Vec<Chapter> {
    let Some((root, blocks)) = step_blocks(model) else { return vec![] };
    // Runs of steps from the same block.
    let mut runs: Vec<(usize, u32, u32)> = vec![];
    for (i, &block) in blocks.iter().enumerate() {
        let step = i as u32 + 1;
        match runs.last_mut() {
            Some((b, _, last)) if *b == block => *last = step,
            _ => runs.push((block, step, step)),
        }
    }
    // Short runs join their neighbour.
    let min = min_steps.max(1);
    // (blocks, first step, last step): the blocks of the runs that were joined, the first one names it
    let mut merged: Vec<(Vec<usize>, u32, u32)> = vec![];
    for run in runs {
        let short = run.2 + 1 - run.1 < min;
        match merged.last_mut() {
            Some(prev) if short || prev.0.contains(&run.0) => {
                prev.2 = run.2;
                if !prev.0.contains(&run.0) {
                    prev.0.push(run.0);
                }
            }
            _ => merged.push((vec![run.0], run.1, run.2)),
        }
    }
    // A short first chapter joins the next one.
    if merged.len() > 1 && merged[0].2 + 1 - merged[0].1 < min {
        let first = merged.remove(0);
        merged[0].1 = first.1;
        for b in first.0 {
            if !merged[0].0.contains(&b) {
                merged[0].0.push(b);
            }
        }
    }
    merged.into_iter().map(|(blocks, first, last)| Chapter { name: block_title(model, blocks[0]), first_step: first, last_step: last, blocks, root }).collect()
}

fn block_title(model: &ModelData, block: usize) -> String {
    if block == 0 { block_name(&model.name) } else { block_name(&model.nodes[block].name) }
}

/// The node the blocks hang under, and the block each step belongs to (the one most of its parts come from;
/// index 0 is step 1). `None` when the model has no sub-models or no steps. A main file that only places one
/// sub-model is skipped: the root is the first assembly that holds several things.
fn step_blocks(model: &ModelData) -> Option<(usize, Vec<usize>)> {
    if model.nodes.is_empty() || model.step_count == 0 {
        return None;
    }
    let children = |n: usize| model.nodes.iter().filter(move |c| c.parent == Some(n)).map(|c| c.id).collect::<Vec<_>>();
    let mut root = 0;
    loop {
        let kids = children(root);
        let own = model.instances.iter().filter(|i| i.node == root).count();
        if kids.len() == 1 && own == 0 {
            root = kids[0];
        } else {
            break;
        }
    }
    let mut blocks = Vec::with_capacity(model.step_count as usize);
    for step in 1..=model.step_count {
        let mut votes: Vec<(usize, usize)> = vec![];
        for i in instances_of_step(model, step) {
            let b = block_of(model, root, i.node);
            match votes.iter_mut().find(|(v, _)| *v == b) {
                Some((_, n)) => *n += 1,
                None => votes.push((b, 1)),
            }
        }
        // a step with no part (it cannot happen in a dense model) follows the step before it
        let block = votes.iter().max_by_key(|(_, n)| *n).map(|(b, _)| *b).or_else(|| blocks.last().copied()).unwrap_or(root);
        blocks.push(block);
    }
    Some((root, blocks))
}

/// The chapters when the author chose where they start: `starts` are the first steps of the chapters
/// (1 is always one; steps out of range and doubles are ignored). Each chapter builds the blocks its steps
/// belong to, and is named after the one that has most of its steps.
pub fn chapters_from_starts(model: &ModelData, starts: &[u32]) -> Vec<Chapter> {
    let Some((root, blocks)) = step_blocks(model) else { return vec![] };
    let mut firsts: Vec<u32> = starts.iter().copied().filter(|&s| s >= 1 && s <= model.step_count).collect();
    firsts.push(1);
    firsts.sort_unstable();
    firsts.dedup();
    firsts
        .iter()
        .enumerate()
        .map(|(k, &first)| {
            let last = firsts.get(k + 1).map_or(model.step_count, |n| n - 1);
            let mut seen: Vec<(usize, usize)> = vec![];
            for step in first..=last {
                let b = blocks[step as usize - 1];
                match seen.iter_mut().find(|(x, _)| *x == b) {
                    Some((_, n)) => *n += 1,
                    None => seen.push((b, 1)),
                }
            }
            // the block with most steps names it (the first of them when equal)
            let main = seen.iter().fold((seen[0].0, 0), |best, &(b, n)| if n > best.1 { (b, n) } else { best }).0;
            Chapter { name: block_title(model, main), first_step: first, last_step: last, blocks: seen.iter().map(|(b, _)| *b).collect(), root }
        })
        .collect()
}

/// The parts of the sub-assemblies `chapter` finishes, to be put on the rest of the model: the chapter's blocks
/// (not the root's own parts) that no later step adds to. `None` when there is none, or nothing built yet to
/// put them on. Ids ascending.
pub fn attachment(model: &ModelData, chapter: &Chapter) -> Option<Vec<u32>> {
    let done: Vec<usize> = chapter
        .blocks
        .iter()
        .copied()
        .filter(|&b| b != chapter.root && !model.instances.iter().any(|i| i.step > chapter.last_step && block_of(model, chapter.root, i.node) == b))
        .collect();
    let (mut attached, mut parent) = (vec![], false);
    for i in model.instances.iter().filter(|i| i.step <= chapter.last_step) {
        if done.contains(&block_of(model, chapter.root, i.node)) {
            attached.push(i.id);
        } else {
            parent = true;
        }
    }
    attached.sort_unstable();
    (parent && !attached.is_empty()).then_some(attached)
}

/// Where the author wants pages of steps to begin, and which steps keep a page to themselves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageBreaks {
    /// First steps of pages the author set, with how many steps each takes (`None`: the general number).
    /// A page that was not set stops before one of these.
    pub pinned: BTreeMap<u32, Option<u32>>,
    /// Last steps of chapters whose attach page the author turned off: each stays alone on its page.
    pub alone: Vec<u32>,
}

/// What a page of the instructions is.
#[derive(Debug, Clone, PartialEq)]
pub enum PageKind {
    /// The cover: the finished model.
    Cover,
    /// The first page of a chapter: the whole model in outline, the chapter's block in colour.
    ChapterOpener { chapter: usize, first_step: u32 },
    /// Build steps (1-based), one or several to a page, never from two chapters.
    Steps(Vec<u32>),
    /// The last step of a chapter, sharing its page with the picture of its sub-assembly put on the model.
    Attach { chapter: usize, step: u32 },
    /// A page of the parts list (0-based among them).
    PartsList(usize),
    /// The table of contents, after the cover: one page whatever the number of chapters.
    Contents,
    /// The credits, last: who made the model, the notice and the parts.
    Credits,
    /// A page the author laid out (index in the notice's list of custom pages).
    Custom(usize),
}

/// Where a custom page goes in the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomAnchor {
    /// First of all, before the cover.
    Start,
    AfterCover,
    AfterContents,
    /// Before the opener of the chapter that begins at this step (or before its first page without openers).
    BeforeChapter(u32),
    /// Right after the opener of the chapter that begins at this step.
    AfterOpener(u32),
    /// After the page this step is on.
    AfterStep(u32),
    BeforeParts,
    /// Last, before the credits.
    End,
}

/// All the pages of the instructions in order, and which step is on which page. Pure: the engine draws it
/// and the studio lists it, from the same plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PageMap {
    pub pages: Vec<PageKind>,
}

impl PageMap {
    /// The plan for `step_count` steps in `chapters` (none: one run), `per` steps to a page, `parts_pages`
    /// pages of parts list, with a `cover` and, for each chapter, an `opener` page when asked. The last step of
    /// each chapter listed in `attach` gets an [`PageKind::Attach`] page of its own. `breaks` are the pages the
    /// author set by hand.
    pub fn new(step_count: u32, chapters: &[Chapter], per: u32, parts_pages: usize, cover: bool, openers: bool, attach: &[usize], breaks: &PageBreaks) -> PageMap {
        let per = per.max(1) as usize;
        let mut pages = vec![];
        if cover {
            pages.push(PageKind::Cover);
        }
        let run = |first: u32, last: u32, pages: &mut Vec<PageKind>| {
            let mut s = first;
            while s <= last {
                let chosen = breaks.pinned.get(&s).copied().flatten();
                let mut end = s.saturating_add(chosen.map_or(per, |n| n.max(1) as usize) as u32 - 1).min(last);
                // a page the author did not size stops before the next one he set, or one that stays alone
                let stop = |t: u32| breaks.alone.contains(&t) || (chosen.is_none() && breaks.pinned.contains_key(&t));
                if let Some(t) = (s + 1..=end).find(|&t| stop(t)) {
                    end = t - 1;
                }
                pages.push(PageKind::Steps((s..=end).collect()));
                s = end + 1;
            }
        };
        if chapters.len() > 1 {
            for (i, c) in chapters.iter().enumerate() {
                if openers {
                    pages.push(PageKind::ChapterOpener { chapter: i, first_step: c.first_step });
                }
                if attach.contains(&i) {
                    // (an empty run when the chapter is a single step)
                    run(c.first_step, c.last_step - 1, &mut pages);
                    pages.push(PageKind::Attach { chapter: i, step: c.last_step });
                } else {
                    run(c.first_step, c.last_step, &mut pages);
                }
            }
        } else if step_count > 0 {
            run(1, step_count, &mut pages);
        }
        pages.extend((0..parts_pages).map(PageKind::PartsList));
        PageMap { pages }
    }

    /// The plan with a table of contents after the cover (or first, with no cover) and the credits at the end.
    pub fn with_extras(mut self, contents: bool, credits: bool) -> PageMap {
        if contents {
            let at = usize::from(self.pages.first() == Some(&PageKind::Cover));
            self.pages.insert(at, PageKind::Contents);
        }
        if credits {
            self.pages.push(PageKind::Credits);
        }
        self
    }

    /// Puts the custom pages in: page `i` of the list at the place `anchors[i]` says; those with the same place keep
    /// their order. A place that is not in the plan any more (a step that is gone) is the end.
    pub fn with_customs(mut self, anchors: &[CustomAnchor]) -> PageMap {
        for (i, anchor) in anchors.iter().enumerate() {
            let pages = &self.pages;
            let end = if pages.last() == Some(&PageKind::Credits) { pages.len() - 1 } else { pages.len() };
            let after = |pred: &dyn Fn(&PageKind) -> bool| pages.iter().position(pred).map(|p| p + 1);
            let mut at = match *anchor {
                CustomAnchor::Start => 0,
                CustomAnchor::AfterCover => after(&|k| *k == PageKind::Cover).unwrap_or(0),
                CustomAnchor::AfterContents => after(&|k| *k == PageKind::Contents).or_else(|| after(&|k| *k == PageKind::Cover)).unwrap_or(0),
                CustomAnchor::BeforeChapter(first) => pages
                    .iter()
                    .position(|k| matches!(k, PageKind::ChapterOpener { first_step, .. } if *first_step == first))
                    .or_else(|| self.page_of_step(first))
                    .unwrap_or(end),
                CustomAnchor::AfterOpener(first) => after(&|k| matches!(k, PageKind::ChapterOpener { first_step, .. } if *first_step == first)).unwrap_or(end),
                CustomAnchor::AfterStep(step) => self.page_of_step(step).map_or(end, |p| p + 1),
                CustomAnchor::BeforeParts => pages.iter().position(|k| matches!(k, PageKind::PartsList(_))).unwrap_or(end),
                CustomAnchor::End => end,
            };
            // behind the custom pages already put at that same place
            while let Some(PageKind::Custom(j)) = self.pages.get(at) {
                if anchors[*j] == *anchor { at += 1 } else { break }
            }
            self.pages.insert(at, PageKind::Custom(i));
        }
        self
    }

    pub fn len(&self) -> usize {
        self.pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// The page a step is on.
    pub fn page_of_step(&self, step: u32) -> Option<usize> {
        self.pages.iter().position(|p| match p {
            PageKind::Steps(s) => s.contains(&step),
            PageKind::Attach { step: s, .. } => *s == step,
            _ => false,
        })
    }

    /// The opener page of a chapter, when there is one.
    pub fn opener_of(&self, chapter: usize) -> Option<usize> {
        self.pages.iter().position(|p| matches!(p, PageKind::ChapterOpener { chapter: c, .. } if *c == chapter))
    }

    pub fn cover(&self) -> Option<usize> {
        self.pages.iter().position(|p| *p == PageKind::Cover)
    }

    /// The first step a page leads to: its first step, the chapter's first step for an opener, `None` for
    /// the cover and the parts list.
    pub fn step_of_page(&self, page: usize) -> Option<u32> {
        match self.pages.get(page)? {
            PageKind::Steps(s) => s.first().copied(),
            PageKind::ChapterOpener { first_step, .. } => Some(*first_step),
            PageKind::Attach { step, .. } => Some(*step),
            _ => None,
        }
    }
}

/// Number of steps shown per page for a given layout: steps are cut into pages of `per_page`.
/// Returns, for each page, the 1-based steps it holds. `per_page == 0` is treated as 1.
pub fn paginate(step_count: u32, per_page: u32) -> Vec<Vec<u32>> {
    let per = per_page.max(1);
    (1..=step_count).collect::<Vec<_>>().chunks(per as usize).map(|c| c.to_vec()).collect()
}

/// Page of `(page number, steps)`; the page number is 1-based.
pub fn page_of_step(step: u32, per_page: u32) -> u32 {
    (step.max(1) - 1) / per_page.max(1) + 1
}

/// Splits the global bill into parts-list pages of `per_page` references (12 by default in the
/// design: a 4x3 grid).
pub fn parts_list_pages(lines: &[BomLine], per_page: usize) -> Vec<Vec<BomLine>> {
    lines.chunks(per_page.max(1)).map(|c| c.to_vec()).collect()
}

/// Label of a parts-list cell: `8x · 3001` (quantity, then the part number without `.dat`).
pub fn parts_label(line: &BomLine) -> String {
    let code = line.part.strip_suffix(".dat").or_else(|| line.part.strip_suffix(".DAT")).unwrap_or(&line.part);
    format!("{}x · {}", line.count, code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{group_instances, SubmodelNode};

    fn inst(id: u32, part: &str, color: i32, step: u32, node: usize) -> PartInstance {
        PartInstance { id, part: part.into(), color, matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.], step, mirrored: false, node }
    }

    fn model(instances: Vec<PartInstance>, nodes: Vec<SubmodelNode>, step_count: u32) -> ModelData {
        ModelData { name: "m".into(), groups: group_instances(&instances), instances, nodes, step_count, missing: vec![], primitives: Default::default() }
    }

    fn root() -> SubmodelNode {
        SubmodelNode { id: 0, name: "main".into(), parent: None, parts: 0 }
    }

    /// main -> chassis -> (axle, roof): steps 1-2 are the chassis's own, 3-7 the axle, 8 the chassis's, 9-14 the roof.
    fn blocks_model() -> ModelData {
        let nodes = vec![
            SubmodelNode { id: 0, name: "m - main.ldr".into(), parent: None, parts: 14 },
            SubmodelNode { id: 1, name: "m - chassis.ldr".into(), parent: Some(0), parts: 14 },
            SubmodelNode { id: 2, name: "m - axle.ldr".into(), parent: Some(1), parts: 5 },
            SubmodelNode { id: 3, name: "m - roof.ldr".into(), parent: Some(1), parts: 6 },
        ];
        let owner = |step: u32| match step { 1 | 2 | 8 => 1, 3..=7 => 2, _ => 3 };
        let instances: Vec<PartInstance> = (1..=14).map(|s| inst(s - 1, "3001.dat", 4, s, owner(s))).collect();
        ModelData { name: "m - main.ldr".into(), groups: group_instances(&instances), instances, nodes, step_count: 14, missing: vec![], primitives: Default::default() }
    }

    #[test]
    fn chapters_follow_the_blocks_and_skip_a_main_that_places_one_sub_model() {
        let c = chapters(&blocks_model(), 1);
        let got: Vec<(&str, u32, u32)> = c.iter().map(|c| (c.name.as_str(), c.first_step, c.last_step)).collect();
        assert_eq!(got, vec![("chassis", 1, 2), ("axle", 3, 7), ("chassis", 8, 8), ("roof", 9, 14)]);
    }

    #[test]
    fn short_blocks_join_the_chapter_before_them_or_after_them_at_the_start() {
        let c = chapters(&blocks_model(), 3);
        let got: Vec<(&str, u32, u32)> = c.iter().map(|c| (c.name.as_str(), c.first_step, c.last_step)).collect();
        // steps 1-2 (short, first) join the axle; step 8 (short) joins the axle too
        assert_eq!(got, vec![("axle", 1, 8), ("roof", 9, 14)]);
        // every step is in exactly one chapter
        assert_eq!(c.iter().map(Chapter::len).sum::<u32>(), 14);
    }

    #[test]
    fn a_chapter_shows_the_parts_of_its_block_only() {
        let m = blocks_model();
        let c = chapters(&m, 1);
        let shown = |ch: &Chapter| m.instances.iter().filter(|i| ch.shows(&m, i)).map(|i| i.id).collect::<Vec<u32>>();
        // chapter 2 is the axle (node 2): its parts, steps 3 to 7
        assert_eq!(c[1].blocks, vec![2]);
        assert_eq!(shown(&c[1]), vec![2, 3, 4, 5, 6]);
        // chapter 4 is the roof (node 3)
        assert_eq!(shown(&c[3]).len(), 6);
        // chapter 1 is the chassis' own parts (steps 1, 2 and, in chapter 3, 8): the frame, and not the axle or the roof
        assert_eq!(shown(&c[0]), vec![0, 1, 7]);
        assert_eq!(shown(&c[2]), vec![0, 1, 7]);
    }

    #[test]
    fn joined_blocks_are_all_shown_by_the_chapter_that_took_them() {
        let m = blocks_model();
        let c = chapters(&m, 3);
        let shown = |ch: &Chapter| m.instances.iter().filter(|i| ch.shows(&m, i)).count();
        // "axle" took the short chassis runs (steps 1-2 and 8): its own parts and the frame
        assert_eq!(c[0].name, "axle");
        assert!(c[0].blocks.contains(&2) && c[0].blocks.contains(&1));
        assert_eq!(shown(&c[0]), 5 + 3);
        // "roof" is only the roof
        assert_eq!(c[1].blocks, vec![3]);
        assert_eq!(shown(&c[1]), 6);
    }

    fn chapter(first: u32, last: u32) -> Chapter {
        Chapter { name: format!("c{first}"), first_step: first, last_step: last, blocks: vec![], root: 0 }
    }

    #[test]
    fn the_page_plan_keeps_chapters_apart_and_finds_a_step_s_page() {
        // no chapters: steps in pages of two, then the parts list
        let plain = PageMap::new(5, &[], 2, 1, false, false, &[], &PageBreaks::default());
        assert_eq!(plain.pages, vec![PageKind::Steps(vec![1, 2]), PageKind::Steps(vec![3, 4]), PageKind::Steps(vec![5]), PageKind::PartsList(0)]);
        // two chapters, a cover and openers: a page never holds steps of two chapters
        let ch = [chapter(1, 3), chapter(4, 5)];
        let map = PageMap::new(5, &ch, 2, 1, true, true, &[], &PageBreaks::default());
        assert_eq!(
            map.pages,
            vec![
                PageKind::Cover,
                PageKind::ChapterOpener { chapter: 0, first_step: 1 },
                PageKind::Steps(vec![1, 2]),
                PageKind::Steps(vec![3]),
                PageKind::ChapterOpener { chapter: 1, first_step: 4 },
                PageKind::Steps(vec![4, 5]),
                PageKind::PartsList(0),
            ]
        );
        assert_eq!(map.page_of_step(3), Some(3));
        assert_eq!(map.page_of_step(5), Some(5));
        assert_eq!(map.page_of_step(9), None);
        assert_eq!((map.cover(), map.opener_of(0), map.opener_of(1), map.opener_of(2)), (Some(0), Some(1), Some(4), None));
        // what a page leads to
        assert_eq!((map.step_of_page(0), map.step_of_page(1), map.step_of_page(2), map.step_of_page(4), map.step_of_page(6)), (None, Some(1), Some(1), Some(4), None));
        // a single chapter is no chapter: no opener
        assert_eq!(PageMap::new(3, &[chapter(1, 3)], 1, 0, false, true, &[], &PageBreaks::default()).pages.len(), 3);
        // the options turn the extra pages off
        assert_eq!(PageMap::new(5, &ch, 2, 1, false, false, &[], &PageBreaks::default()).len(), 3 + 1, "three pages of steps and the parts list");
    }

    #[test]
    fn a_finished_sub_assembly_is_put_on_what_is_already_built() {
        let m = blocks_model();
        let c = chapters(&m, 1);
        // the frame's own chapters have nothing to put on; the axle and the roof do
        assert_eq!(attachment(&m, &c[0]), None);
        assert_eq!(attachment(&m, &c[1]), Some(vec![2, 3, 4, 5, 6]));
        assert_eq!(attachment(&m, &c[2]), None);
        assert_eq!(attachment(&m, &c[3]).map(|a| a.len()), Some(6));
        // a block cut in two is only put on once it is finished
        let cut = chapters_from_starts(&m, &[3, 5, 8]);
        assert_eq!(attachment(&m, &cut[1]), None);
        assert_eq!(attachment(&m, &cut[2]), Some(vec![2, 3, 4, 5, 6]));
    }

    #[test]
    fn the_last_step_of_an_attached_chapter_has_its_own_page() {
        let ch = [chapter(1, 3), chapter(4, 4)];
        let map = PageMap::new(4, &ch, 2, 0, false, false, &[0, 1], &PageBreaks::default());
        assert_eq!(map.pages, vec![PageKind::Steps(vec![1, 2]), PageKind::Attach { chapter: 0, step: 3 }, PageKind::Attach { chapter: 1, step: 4 }]);
        assert_eq!((map.page_of_step(3), map.page_of_step(4), map.step_of_page(1)), (Some(1), Some(2), Some(3)));
    }

    #[test]
    fn the_pages_the_author_set_hold_and_the_others_flow_round_them() {
        let steps = |map: &PageMap| map.pages.iter().map(|p| match p { PageKind::Steps(s) => s.clone(), _ => vec![] }).collect::<Vec<_>>();
        let plan = |per, b: &PageBreaks| steps(&PageMap::new(8, &[], per, 0, false, false, &[], b));
        let mut b = PageBreaks::default();
        b.pinned.insert(3, Some(3));
        assert_eq!(plan(1, &b), vec![vec![1], vec![2], vec![3, 4, 5], vec![6], vec![7], vec![8]]);
        // the page before stops short of it
        assert_eq!(plan(4, &b), vec![vec![1, 2], vec![3, 4, 5], vec![6, 7, 8]]);
        // a page set for its cut only keeps the general number; a step left alone ends the page before it
        b.pinned.insert(3, None);
        b.alone.push(6);
        assert_eq!(plan(2, &b), vec![vec![1, 2], vec![3, 4], vec![5], vec![6, 7], vec![8]]);
    }

    #[test]
    fn chapters_can_start_where_the_author_says() {
        let m = blocks_model();
        // the automatic ones are 1-2, 3-7, 8, 9-14; the author cuts at 5 and at 10 instead
        let c = chapters_from_starts(&m, &[5, 10]);
        let got: Vec<(u32, u32)> = c.iter().map(|c| (c.first_step, c.last_step)).collect();
        assert_eq!(got, vec![(1, 4), (5, 9), (10, 14)]);
        // a chapter builds the blocks its steps belong to: steps 1-4 are the chassis' own (1, 2) and the axle (3, 4)
        assert_eq!(c[0].blocks, vec![1, 2]);
        assert_eq!(c[0].name, "chassis", "named after the block with most steps: the tie goes to the first");
        // steps 10-14 are all the roof
        assert_eq!((c[2].blocks.clone(), c[2].name.as_str()), (vec![3], "roof"));
        // 1 is always a start, doubles and out-of-range steps are ignored
        let again = chapters_from_starts(&m, &[10, 10, 99, 0]);
        assert_eq!(again.iter().map(|c| c.first_step).collect::<Vec<_>>(), vec![1, 10]);
        // the chapters tile the steps
        assert_eq!(c.iter().map(Chapter::len).sum::<u32>(), 14);
        // no sub-models, no chapters
        let flat = ModelData { name: "x.ldr".into(), instances: vec![], nodes: vec![], groups: vec![], step_count: 0, missing: vec![], primitives: Default::default() };
        assert!(chapters_from_starts(&flat, &[3]).is_empty());
    }

    #[test]
    fn a_model_without_sub_models_has_no_chapters() {
        let m = ModelData { name: "x.ldr".into(), instances: vec![], nodes: vec![], groups: vec![], step_count: 0, missing: vec![], primitives: Default::default() };
        assert!(chapters(&m, 3).is_empty());
    }

    #[test]
    fn block_names_drop_the_extension_and_the_model_prefix() {
        assert_eq!(block_name("42110 - frontaxle.ldr"), "frontaxle");
        assert_eq!(block_name("door.ldr"), "door");
        assert_eq!(block_name("A - B - c.ldr"), "B - c");
    }

    #[test]
    fn added_and_existing_per_step() {
        let m = model(vec![inst(0, "3001.dat", 4, 1, 0), inst(1, "3001.dat", 4, 2, 0), inst(2, "3024.dat", 1, 2, 0), inst(3, "3001.dat", 1, 3, 0)], vec![root()], 3);
        assert_eq!(added_in_step(&m, 2), vec![1, 2]);
        assert_eq!(existing_before(&m, 3), vec![0, 1, 2]);
        assert!(existing_before(&m, 1).is_empty());
        let (before, added) = split_at_step(&m, 2);
        assert_eq!(before.instances.len(), 1);
        assert_eq!(added.instances.len(), 2);
        let s = steps(&m);
        assert_eq!(s.len(), 3);
        assert_eq!(s[1].bom.len(), 2);
    }

    #[test]
    fn repeated_submodel_gives_a_multiplier() {
        let nodes = vec![
            SubmodelNode { parts: 4, ..root() },
            SubmodelNode { id: 1, name: "wheel.ldr".into(), parent: Some(0), parts: 2 },
            SubmodelNode { id: 2, name: "wheel.ldr".into(), parent: Some(0), parts: 2 },
        ];
        let m = model(vec![inst(0, "a.dat", 1, 1, 1), inst(1, "b.dat", 1, 1, 1), inst(2, "a.dat", 1, 1, 2), inst(3, "b.dat", 1, 1, 2)], nodes, 1);
        let sa = sub_assemblies(&m, 1);
        assert_eq!(sa, vec![SubAssembly { name: "wheel.ldr".into(), count: 2, nodes: vec![1, 2] }]);
    }

    #[test]
    fn submodel_split_across_steps_is_not_repeatable() {
        let nodes = vec![
            SubmodelNode { parts: 4, ..root() },
            SubmodelNode { id: 1, name: "w.ldr".into(), parent: Some(0), parts: 2 },
            SubmodelNode { id: 2, name: "w.ldr".into(), parent: Some(0), parts: 2 },
        ];
        let m = model(vec![inst(0, "a.dat", 1, 1, 1), inst(1, "b.dat", 1, 2, 1), inst(2, "a.dat", 1, 1, 2), inst(3, "b.dat", 1, 2, 2)], nodes, 2);
        assert!(sub_assemblies(&m, 1).is_empty());
    }

    #[test]
    fn pagination() {
        assert_eq!(paginate(5, 2), vec![vec![1, 2], vec![3, 4], vec![5]]);
        assert_eq!(paginate(0, 2), Vec::<Vec<u32>>::new());
        assert_eq!(paginate(3, 0), vec![vec![1], vec![2], vec![3]]);
        assert_eq!(page_of_step(1, 2), 1);
        assert_eq!(page_of_step(3, 2), 2);
    }

    #[test]
    fn parts_list_grid_and_label() {
        let lines: Vec<BomLine> = (0..13).map(|i| BomLine { part: format!("{}.dat", 3000 + i), color: 1, count: 8 }).collect();
        let pages = parts_list_pages(&lines, 12);
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].len(), 12);
        assert_eq!(parts_label(&lines[1]), "8x · 3001");
    }

    #[test]
    fn the_contents_follow_the_cover_and_the_credits_come_last() {
        let ch = [chapter(1, 2), chapter(3, 4)];
        let map = PageMap::new(4, &ch, 2, 1, true, false, &[], &PageBreaks::default()).with_extras(true, true);
        assert_eq!(map.pages.first(), Some(&PageKind::Cover));
        assert_eq!(map.pages[1], PageKind::Contents);
        assert_eq!(map.pages.last(), Some(&PageKind::Credits));
        let bare = PageMap::new(4, &ch, 2, 0, false, false, &[], &PageBreaks::default()).with_extras(true, false);
        assert_eq!(bare.pages[0], PageKind::Contents);
    }

    #[test]
    fn custom_pages_go_where_they_are_anchored_and_keep_their_order() {
        let ch = [chapter(1, 2), chapter(3, 4)];
        let base = PageMap::new(4, &ch, 2, 1, true, true, &[], &PageBreaks::default()).with_extras(true, true);
        let map = base.with_customs(&[CustomAnchor::Start, CustomAnchor::AfterCover, CustomAnchor::AfterCover, CustomAnchor::AfterStep(1), CustomAnchor::End, CustomAnchor::BeforeParts]);
        let kinds: Vec<_> = map.pages.iter().map(|k| match k { PageKind::Custom(i) => format!("c{i}"), PageKind::Cover => "cover".into(), PageKind::Contents => "toc".into(), PageKind::Credits => "credits".into(), PageKind::PartsList(_) => "parts".into(), PageKind::ChapterOpener { .. } => "open".into(), PageKind::Steps(_) => "steps".into(), PageKind::Attach { .. } => "attach".into() }).collect();
        assert_eq!(kinds, ["c0", "cover", "c1", "c2", "toc", "open", "steps", "c3", "open", "steps", "c5", "parts", "c4", "credits"]);
    }
}
