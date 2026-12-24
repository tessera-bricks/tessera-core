//! The model as it stands: every part where the chain of sub-models puts it.

use super::Document;
use crate::limits::{spend, MAX_DEPTH, MAX_PARTS, MAX_VISITS};
use crate::math::{mul, Mat, IDENTITY};

/// A part of the model placed in the world (see [`Document::world_parts`]).
#[derive(Debug, Clone)]
pub struct WorldPart {
    pub file: usize,
    pub id: u64,
    pub part: String,
    /// Where it stands in the world.
    pub matrix: Mat,
    /// The matrix of the group it is in (the identity in the main file).
    pub parent: Mat,
    /// The placements of the sub-models between the main file and it: two parts with the same
    /// path are in the same copy of a group.
    pub path: Vec<u64>,
}

impl Document {
    /// Where file `file` ends up in the main file: one matrix per copy (the main file is one copy,
    /// the identity). A sub-model placed twice gives two, one placed inside another sub-model that is
    /// itself placed twice gives two as well, and so on. A file nobody places gives none. Editing a
    /// sub-model changes every one of these copies, so `instances_of(f).len()` is how many the
    /// editor should warn about.
    pub fn instances_of(&self, file: usize) -> Vec<Mat> {
        let mut out = Vec::new();
        self.walk_instances(&mut vec![0], file, IDENTITY, &mut out, &mut { MAX_VISITS });
        out
    }

    /// `above` holds the files that lead here, the last one being read: a file that places itself
    /// is not entered again.
    fn walk_instances(&self, above: &mut Vec<usize>, target: usize, at: Mat, out: &mut Vec<Mat>, budget: &mut usize) {
        let Some(&file) = above.last() else { return };
        if file == target {
            if out.len() < MAX_PARTS {
                out.push(at);
            }
            return;
        }
        for p in self.parts_of(file) {
            if !spend(budget) {
                return;
            }
            if let Some(child) = self.section_of(&p.part).filter(|c| above.len() < MAX_DEPTH && !above.contains(c)) {
                above.push(child);
                self.walk_instances(above, target, mul(&at, &p.matrix), out, budget);
                above.pop();
            }
        }
    }

    /// Every part of the model as it stands in the world: the sub-models placed from the main
    /// file are walked through, so a part of a group comes with the matrix of the whole chain.
    /// A sub-model placed twice gives its parts twice (told apart by `path`).
    pub fn world_parts(&self) -> Vec<WorldPart> {
        let mut out = Vec::new();
        self.walk_world(&mut vec![0], IDENTITY, &mut Vec::new(), &mut out, &mut { MAX_VISITS });
        out
    }

    fn walk_world(&self, above: &mut Vec<usize>, at: Mat, path: &mut Vec<u64>, out: &mut Vec<WorldPart>, budget: &mut usize) {
        let Some(&file) = above.last() else { return };
        for p in self.parts_of(file) {
            if out.len() >= MAX_PARTS || !spend(budget) {
                return;
            }
            // a section named `*.dat` is a part the model brings with it, not a group
            match self.section_of(&p.part).filter(|&c| !self.file_keys()[c].ends_with(".dat")) {
                Some(child) => {
                    if above.len() < MAX_DEPTH && !above.contains(&child) {
                        above.push(child);
                        path.push(p.id);
                        self.walk_world(above, mul(&at, &p.matrix), path, out, budget);
                        path.pop();
                        above.pop();
                    }
                }
                None => out.push(WorldPart { file, id: p.id, part: p.part.clone(), matrix: mul(&at, &p.matrix), parent: at, path: path.clone() }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_every_group_are_found_in_the_world_and_pushed_apart() {
        let text = "0 FILE main.ldr\n1 4 100 0 0 1 0 0 0 1 0 0 0 1 a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n0 FILE a.ldr\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
        let d = Document::from_text(text);
        let w = d.world_parts();
        assert_eq!(w.len(), 2);
        assert!(w.iter().any(|p| p.file == 1 && p.matrix[3] == 100.0 && p.path.len() == 1));
        let a = crate::edit::Aabb { min: [0.0, -24.0, 0.0], max: [40.0, 0.0, 20.0], top: -24.0 };
        let b = crate::edit::Aabb { min: [30.0, -24.0, 0.0], max: [70.0, 0.0, 20.0], top: -24.0 };
        let v = a.push_out(&b, 0.5).unwrap();
        assert_eq!(v, [-10.5, 0.0, 0.0]);
        assert!(a.push_out(&crate::edit::Aabb { min: [40.0, -24.0, 0.0], max: [80.0, 0.0, 20.0], top: -24.0 }, 0.5).is_none());
    }
}
