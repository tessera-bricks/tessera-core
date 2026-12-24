//! Which colours a part officially exists in, read from Rebrickable's `elements.csv`
//! (`element_id,part_num,color_id,design_id`: one line per part/colour pair that was ever sold).
//!
//! The colour ids read are Rebrickable's. Most official colours have the same number in LDraw;
//! [`ElementColors::to_ldraw`] converts the others.
//! Part numbers are matched by their LDraw file stem (`3001.dat` → `3001`), case-insensitively.

use crate::catalog;
use crate::text::{csv_cells, strip_bom};
use std::collections::HashMap;

/// The `(child, parent)` of the mould (`M`) lines of `part_relationships.csv`, in lower case.
fn mould_lines(relationships: &str) -> impl Iterator<Item = (String, String)> + '_ {
    catalog::rows(relationships).filter_map(|f| match f.as_slice() {
        [kind, child, parent, ..] if kind == "M" => Some((child.to_lowercase(), parent.to_lowercase())),
        _ => None,
    })
}

/// The head of the group `name` is in; the way to it is shortened as it is walked.
fn root(up: &mut HashMap<String, String>, mut name: String) -> String {
    while let Some(next) = up.get(&name).cloned() {
        if let Some(further) = up.get(&next).cloned() {
            up.insert(name, further);
        }
        name = next;
    }
    name
}

#[derive(Debug, Clone, Default)]
pub struct ElementColors {
    parts: HashMap<String, Vec<i32>>,
    /// How many part/colour pairs were read.
    pub pairs: usize,
}

impl ElementColors {
    /// Reads the CSV text; a file without the expected columns gives an empty table.
    pub fn parse(text: &str) -> ElementColors {
        let header = csv_cells(strip_bom(text).lines().next().unwrap_or(""));
        let column = |name: &str| header.iter().position(|c| c.trim() == name);
        let (Some(pc), Some(cc)) = (column("part_num"), column("color_id")) else { return ElementColors::default() };
        let mut out = ElementColors::default();
        for f in catalog::rows(text) {
            let (Some(part), Some(color)) = (f.get(pc), f.get(cc).and_then(|c| c.parse::<i32>().ok())) else { continue };
            let list = out.parts.entry(part.to_lowercase()).or_default();
            if !list.contains(&color) {
                list.push(color);
                out.pairs += 1;
            }
        }
        out
    }

    /// Turns the Rebrickable colour numbers into LDraw codes with `color_mappings.csv` (`id,ext_system,ext_id,...`; the
    /// rows of system `LD`). The two numberings differ (Rebrickable 182 Trans-Orange is LDraw 57, Rebrickable 57
    /// Trans-Neon Orange is LDraw 38); a colour that has no row keeps its number. Returns how many colours it maps.
    pub fn to_ldraw(&mut self, mappings: &str) -> usize {
        let mut map: HashMap<i32, Vec<i32>> = HashMap::new();
        for line in catalog::mappings(mappings, catalog::COLOR_FLAGS).filter(|l| l.system == "LD") {
            if let (Ok(id), Ok(ext)) = (line.rb.parse::<i32>(), line.ext.parse::<i32>()) {
                let list = map.entry(id).or_default();
                if !list.contains(&ext) {
                    list.push(ext);
                }
            }
        }
        for colors in self.parts.values_mut() {
            let mut out: Vec<i32> = Vec::with_capacity(colors.len());
            for c in colors.iter() {
                for ld in map.get(c).map_or(std::slice::from_ref(c), Vec::as_slice) {
                    if !out.contains(ld) {
                        out.push(*ld);
                    }
                }
            }
            *colors = out;
        }
        map.len()
    }

    /// Gives a variant colour (`.0`: a rubber one) the parts that exist in its base colour (`.1`).
    pub fn add_equivalents(&mut self, pairs: &[(i32, i32)]) {
        for colors in self.parts.values_mut() {
            for (variant, base) in pairs {
                if colors.contains(base) && !colors.contains(variant) {
                    colors.push(*variant);
                }
            }
        }
    }

    /// Pools the colours of the moulds of one part: Rebrickable's `part_relationships.csv` says with `M` lines
    /// that a part (`32123b`) is a mould variant of another (`32123a`); LDraw keeps both as files, but the
    /// colours the design came in belong to all of them. Chains (`a`~`b`~`c`) pool together.
    /// Returns how many mould links the file holds.
    pub fn pool_moulds(&mut self, relationships: &str) -> usize {
        let mut links = 0;
        // the moulds that go together, as trees: each name points to another of its group
        let mut up: HashMap<String, String> = HashMap::new();
        for (child, parent) in mould_lines(relationships) {
            links += 1;
            let (child, parent) = (root(&mut up, child), root(&mut up, parent));
            if child != parent {
                up.insert(child, parent);
            }
        }
        let mut groups: HashMap<String, Vec<String>> = HashMap::new();
        for name in up.keys().cloned().collect::<Vec<_>>() {
            let head = root(&mut up, name.clone());
            groups.entry(head.clone()).or_insert_with(|| vec![head]).push(name);
        }
        for g in groups.into_values() {
            let mut all: Vec<i32> = g.iter().filter_map(|p| self.parts.get(p)).flatten().copied().collect();
            all.sort_unstable();
            all.dedup();
            if all.is_empty() {
                continue;
            }
            for p in g {
                self.parts.insert(p, all.clone());
            }
        }
        self.pairs = self.parts.values().map(Vec::len).sum();
        links
    }

    /// How many mould (`M`) links a `part_relationships.csv` holds, without using them.
    pub fn mould_links(relationships: &str) -> usize {
        mould_lines(relationships).count()
    }

    /// The colours a part (`3001.dat`, `3001`) exists in; none when it is not in the file.
    pub fn colors_of(&self, part: &str) -> Option<&[i32]> {
        let lower = part.to_lowercase();
        let stem = lower.rsplit_once('.').map_or(lower.as_str(), |s| s.0);
        self.parts.get(stem).map(Vec::as_slice)
    }

    /// The colour of a part that exists in one colour only.
    pub fn only_color(&self, part: &str) -> Option<i32> {
        match self.colors_of(part)? {
            [c] => Some(*c),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn parts(&self) -> usize {
        self.parts.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "element_id,part_num,color_id,design_id\n300121,3001,4,3001\n300126,3001,1,3001\n6000001,973pr1,15,973\n6000002,973PR1,15,973\n";

    #[test]
    fn reads_the_colours_of_each_part() {
        let e = ElementColors::parse(CSV);
        assert_eq!(e.colors_of("3001.dat"), Some(&[4, 1][..]));
        assert_eq!((e.pairs, e.parts()), (3, 2));
    }

    #[test]
    fn rebrickable_colour_numbers_become_ldraw_codes() {
        let mut e = ElementColors::parse("element_id,part_num,color_id,design_id\n1,58176,182,\n2,58176,0,\n3,58176,5,\n");
        let n = e.to_ldraw("id,ext_system,ext_id,ext_descr,is_export_id,is_import_id\n182,BL,98,x,True,True\n182,LD,57,x,True,True\n0,LD,0,x,True,True\n0,LD,256,x,False,True\n");
        assert_eq!(n, 2);
        assert_eq!(e.colors_of("58176.dat").map(|c| c.to_vec()), Some(vec![57, 0, 256, 5]), "182 -> 57, 0 -> 0 and the rubber 256, 5 stays");
    }

    #[test]
    fn a_rubber_colour_counts_as_its_solid_colour() {
        let mut e = ElementColors::parse("element_id,part_num,color_id,design_id\n1,89201,0,\n");
        e.add_equivalents(&[(256, 0), (273, 1)]);
        assert_eq!(e.colors_of("89201.dat").map(|c| c.to_vec()), Some(vec![0, 256]));
    }

    #[test]
    fn mould_variants_share_their_colours() {
        let mut e = ElementColors::parse("element_id,part_num,color_id,design_id\n1,32123a,0,\n2,32123b,0,\n3,32123b,71,\n4,9999,4,\n");
        assert_eq!(e.colors_of("32123a.dat"), Some(&[0][..]));
        let rel = "rel_type,child_part_num,parent_part_num\nM,32123b,32123a\nP,9999pr1,9999\nA,9999,32123a\n";
        assert_eq!(ElementColors::mould_links(rel), 1);
        assert_eq!(e.pool_moulds(rel), 1);
        assert_eq!(e.colors_of("32123a.dat"), Some(&[0, 71][..]), "the older mould gets the colours of the newer one");
        assert_eq!(e.colors_of("9999.dat"), Some(&[4][..]), "only mould (M) lines pool");
    }

    #[test]
    fn a_part_in_one_colour_only_has_a_colour_to_force() {
        let e = ElementColors::parse(CSV);
        assert_eq!(e.only_color("973pr1.dat"), Some(15));
        assert_eq!(e.only_color("3001.dat"), None, "several colours: nothing to force");
        assert_eq!(e.only_color("9999.dat"), None, "unknown part");
    }

    #[test]
    fn a_file_without_the_columns_is_empty() {
        assert!(ElementColors::parse("a,b\n1,2\n").is_empty());
        assert!(ElementColors::parse("").is_empty());
    }
}
