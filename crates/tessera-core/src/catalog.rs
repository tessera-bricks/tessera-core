//! The numbers the catalogues give to one thing, and how to go from one to another: LDraw files and
//! colour codes, Rebrickable parts and colours, BrickLink's, LEGO's element numbers. Read from
//! Rebrickable's `elements.csv`, `color_mappings.csv` and `part_mappings.csv`; any may be missing,
//! and a number with no row stays as it is.

use crate::text::{csv_cells, strip_bom};
use std::collections::HashMap;

/// The lines of a table after its header, cut into trimmed cells.
pub(crate) fn rows(text: &str) -> impl Iterator<Item = Vec<String>> + '_ {
    strip_bom(text).lines().skip(1).map(|l| csv_cells(l).iter().map(|c| c.trim().to_string()).collect())
}

/// One line of `color_mappings.csv` or `part_mappings.csv`: a Rebrickable id and its number elsewhere.
pub(crate) struct Mapping {
    pub rb: String,
    pub system: String,
    pub ext: String,
    /// Rebrickable writes `ext` for `rb`.
    pub export: bool,
    /// Rebrickable reads `ext` as `rb`.
    pub import: bool,
}

/// The mapping lines of a table. The colour table has a description before its two flags.
pub(crate) fn mappings(text: &str, flags_at: usize) -> impl Iterator<Item = Mapping> + '_ {
    rows(text).filter_map(move |c| {
        let flag = |i: usize| c.get(i).is_some_and(|v| v.eq_ignore_ascii_case("true"));
        Some(Mapping { rb: c.first()?.clone(), system: c.get(1)?.clone(), ext: c.get(2)?.clone(), export: flag(flags_at), import: flag(flags_at + 1) })
    })
}

/// Where the two flags are in `color_mappings.csv` and in `part_mappings.csv`.
pub(crate) const COLOR_FLAGS: usize = 4;
const PART_FLAGS: usize = 3;

/// A one-to-one table made from many-to-many lines: for each key the best ranked value, the first
/// one when several rank the same.
struct Best<K, V>(HashMap<K, (u8, V)>);

impl<K: std::hash::Hash + Eq, V> Best<K, V> {
    fn new() -> Self {
        Best(HashMap::new())
    }

    fn offer(&mut self, key: K, rank: u8, value: V) {
        if self.0.get(&key).is_none_or(|(r, _)| rank > *r) {
            self.0.insert(key, (rank, value));
        }
    }

    fn done(self) -> HashMap<K, V> {
        self.0.into_iter().map(|(k, (_, v))| (k, v)).collect()
    }
}

#[derive(Debug, Default)]
pub struct Catalog {
    /// element id -> (Rebrickable part, Rebrickable colour)
    elements: HashMap<String, (String, i32)>,
    /// (Rebrickable part, Rebrickable colour) -> the lowest element number
    element_of: HashMap<(String, i32), String>,
    rb_to_ldraw_color: HashMap<i32, i32>,
    ldraw_to_rb_color: HashMap<i32, i32>,
    rb_to_bricklink_color: HashMap<i32, i32>,
    bricklink_to_rb_color: HashMap<i32, i32>,
    rb_to_ldraw_part: HashMap<String, String>,
    ldraw_to_rb_part: HashMap<String, String>,
    rb_to_bricklink_part: HashMap<String, String>,
    bricklink_to_rb_part: HashMap<String, String>,
}

impl Catalog {
    /// `elements`: `elements.csv`; `colors`: `color_mappings.csv`; `parts`: `part_mappings.csv`.
    pub fn from_texts(elements: Option<&str>, colors: Option<&str>, parts: Option<&str>) -> Catalog {
        let mut m = Catalog::default();
        for c in rows(elements.unwrap_or("")) {
            let (Some(id), Some(part), Some(color)) = (c.first(), c.get(1), c.get(2).and_then(|c| c.parse::<i32>().ok())) else { continue };
            m.elements.insert(id.clone(), (part.clone(), color));
            let lowest = m.element_of.entry((part.clone(), color)).or_insert_with(|| id.clone());
            if (id.len(), id.as_str()) < (lowest.len(), lowest.as_str()) {
                lowest.clone_from(id);
            }
        }

        // several LDraw codes for one colour (Black is 0 and the rubber 256): the one marked wins
        let (mut ld, mut from_ld, mut bl, mut from_bl) = (Best::new(), Best::new(), Best::new(), Best::new());
        for line in mappings(colors.unwrap_or(""), COLOR_FLAGS) {
            let (Ok(rb), Ok(ext)) = (line.rb.parse::<i32>(), line.ext.parse::<i32>()) else { continue };
            let (to, from) = match line.system.as_str() {
                "LD" => (&mut ld, &mut from_ld),
                "BL" => (&mut bl, &mut from_bl),
                _ => continue,
            };
            to.offer(rb, u8::from(line.export), ext);
            from.offer(ext, u8::from(line.import), rb);
        }
        m.rb_to_ldraw_color = ld.done();
        m.ldraw_to_rb_color = from_ld.done();
        m.rb_to_bricklink_color = bl.done();
        m.bricklink_to_rb_color = from_bl.done();

        // parts: the marked line wins, then the one that keeps the number
        let (mut ld, mut from_ld, mut bl, mut from_bl) = (Best::new(), Best::new(), Best::new(), Best::new());
        for line in mappings(parts.unwrap_or(""), PART_FLAGS) {
            let (to, from) = match line.system.as_str() {
                "LD" => (&mut ld, &mut from_ld),
                "BL" => (&mut bl, &mut from_bl),
                _ => continue,
            };
            let same = u8::from(line.rb.eq_ignore_ascii_case(&line.ext));
            to.offer(line.rb.clone(), 2 * u8::from(line.export) + same, line.ext.clone());
            from.offer(line.ext, 2 * u8::from(line.import) + same, line.rb);
        }
        m.rb_to_ldraw_part = ld.done();
        m.ldraw_to_rb_part = from_ld.done();
        m.rb_to_bricklink_part = bl.done();
        m.bricklink_to_rb_part = from_bl.done();
        m
    }

    pub fn has_elements(&self) -> bool {
        !self.elements.is_empty()
    }

    pub fn has_colors(&self) -> bool {
        !self.rb_to_ldraw_color.is_empty()
    }

    pub fn has_bricklink_colors(&self) -> bool {
        !self.rb_to_bricklink_color.is_empty()
    }

    /// The part and colour (Rebrickable numbers) of a LEGO element.
    pub fn element(&self, id: &str) -> Option<(&str, i32)> {
        self.elements.get(id).map(|(p, c)| (p.as_str(), *c))
    }

    /// The element number of a Rebrickable part in a Rebrickable colour.
    pub fn element_of(&self, rb_part: &str, rb_color: i32) -> Option<&str> {
        self.element_of.get(&(rb_part.to_string(), rb_color)).map(String::as_str)
    }

    pub fn ldraw_color(&self, rb: i32) -> i32 {
        self.rb_to_ldraw_color.get(&rb).copied().unwrap_or(rb)
    }

    pub fn rebrickable_color(&self, ldraw: i32) -> i32 {
        self.ldraw_to_rb_color.get(&ldraw).copied().unwrap_or(ldraw)
    }

    /// No default: BrickLink numbers colours in its own way.
    pub fn bricklink_color(&self, rb: i32) -> Option<i32> {
        self.rb_to_bricklink_color.get(&rb).copied()
    }

    pub fn color_from_bricklink(&self, bricklink: i32) -> Option<i32> {
        self.bricklink_to_rb_color.get(&bricklink).copied()
    }

    /// The LDraw number (no extension) of a Rebrickable part.
    pub fn ldraw_part<'a>(&'a self, rb: &'a str) -> &'a str {
        self.rb_to_ldraw_part.get(rb).map_or(rb, String::as_str)
    }

    pub fn rebrickable_part<'a>(&'a self, ldraw: &'a str) -> &'a str {
        self.ldraw_to_rb_part.get(ldraw).map_or(ldraw, String::as_str)
    }

    pub fn bricklink_part<'a>(&'a self, rb: &'a str) -> &'a str {
        self.rb_to_bricklink_part.get(rb).map_or(rb, String::as_str)
    }

    pub fn part_from_bricklink<'a>(&'a self, bricklink: &'a str) -> &'a str {
        self.bricklink_to_rb_part.get(bricklink).map_or(bricklink, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marked_line_wins_then_the_same_number() {
        let parts = "part_num,ext_system,ext_id,is_export_id,is_import_id\n3001a,LD,3001,True,False\n3001,LD,3001,True,True\n32556,LD,32556b,True,True\n32556a,LD,32556,False,True\n32556a,LD,32556a,True,True\n";
        let c = Catalog::from_texts(None, None, Some(parts));
        assert_eq!((c.ldraw_part("32556"), c.ldraw_part("32556a"), c.ldraw_part("9999")), ("32556b", "32556a", "9999"));
        assert_eq!((c.rebrickable_part("3001"), c.rebrickable_part("32556b"), c.rebrickable_part("32556")), ("3001", "32556", "32556a"));
    }
}
