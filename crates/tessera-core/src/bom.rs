//! Bill of materials: how many of each part, in each colour, a model needs.

use crate::colors::ColorTable;
use crate::model::{ModelData, PartInstance};
use crate::text::csv_field;
use std::collections::HashMap;

/// One line of the bill: `count` pieces of `part` in colour `color` (LDraw code).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BomLine {
    pub part: String,
    pub color: i32,
    pub count: usize,
}

/// The parts of the model grouped by (part, colour), the most numerous first, then by part file
/// name and colour code so the order is stable. Bare drawing primitives are not on the bill.
pub fn bom(model: &ModelData) -> Vec<BomLine> {
    bill(model, model.instances.iter())
}

/// [`bom`] of some of the instances of `model`.
pub(crate) fn bill<'a>(model: &ModelData, instances: impl Iterator<Item = &'a PartInstance>) -> Vec<BomLine> {
    let mut counts: HashMap<(&str, i32), usize> = HashMap::new();
    for i in instances.filter(|i| model.is_piece(i)) {
        *counts.entry((i.part.as_str(), i.color)).or_default() += 1;
    }
    let mut lines: Vec<BomLine> =
        counts.into_iter().map(|((part, color), count)| BomLine { part: part.to_string(), color, count }).collect();
    lines.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.part.cmp(&b.part)).then(a.color.cmp(&b.color)));
    lines
}

/// Total number of pieces on the bill.
pub fn bom_total(lines: &[BomLine]) -> usize {
    lines.iter().map(|l| l.count).sum()
}

/// The bill as CSV: `part,color_code,color_name,count`. The colour name comes from the table
/// (empty when the code is unknown, e.g. a direct colour).
pub fn bom_csv(lines: &[BomLine], colors: &ColorTable) -> String {
    let mut out = String::from("part,color_code,color_name,count\n");
    for l in lines {
        let name = colors.get(&l.color).map_or("", |c| c.name.as_str());
        out.push_str(&format!("{},{},{},{}\n", csv_field(&l.part), l.color, csv_field(name), l.count));
    }
    out
}

/// [`bom_csv`], with what each line stands for: two more columns, `replaces` (`2x 3037pr0021`) and
/// `element`, when the model records substitutions.
pub fn bom_csv_with(lines: &[BomLine], colors: &ColorTable, subs: &[crate::Substitute]) -> String {
    let plain = bom_csv(lines, colors);
    if subs.is_empty() {
        return plain;
    }
    let mut rows = plain.lines();
    let mut out = format!("{},replaces,element\n", rows.next().unwrap_or_default());
    for (row, l) in rows.zip(lines) {
        let found = crate::substituted(subs, &l.part, l.color, l.count);
        let replaces: Vec<String> = found.iter().map(|(s, n)| format!("{n}x {}", s.original.trim_end_matches(".dat"))).collect();
        let elements: Vec<&str> = found.iter().map(|(s, _)| s.element.as_str()).filter(|e| !e.is_empty()).collect();
        out.push_str(&format!("{row},{},{}\n", csv_field(&replaces.join("; ")), csv_field(&elements.join("; "))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::{ColorDef, ColorTable};

    fn inst(id: u32, part: &str, color: i32) -> PartInstance {
        PartInstance { id, part: part.into(), color, matrix: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.], step: 1, mirrored: false, node: 0 }
    }

    fn model(instances: Vec<PartInstance>) -> ModelData {
        ModelData { name: "m".into(), instances, nodes: vec![], groups: vec![], step_count: 1, missing: vec![], primitives: Default::default() }
    }

    #[test]
    fn groups_by_part_and_colour_most_numerous_first() {
        let m = model(vec![inst(0, "3001.dat", 4), inst(1, "3024.dat", 1), inst(2, "3001.dat", 4), inst(3, "3001.dat", 1)]);
        let b = bom(&m);
        assert_eq!(b[0], BomLine { part: "3001.dat".into(), color: 4, count: 2 });
        assert_eq!(b.len(), 3);
        assert_eq!(bom_total(&b), 4);
        // ties: by part name, then colour
        assert_eq!((b[1].part.as_str(), b[1].color), ("3001.dat", 1));
        assert_eq!((b[2].part.as_str(), b[2].color), ("3024.dat", 1));
    }

    #[test]
    fn drawing_primitives_are_not_pieces() {
        let mut m = model(vec![inst(0, "3001.dat", 4), inst(1, "4-4cyli.dat", 0), inst(2, "4-4cyli.dat", 0)]);
        m.primitives.insert("4-4cyli.dat".into());
        assert_eq!(bom_total(&bom(&m)), 1);
        assert_eq!(m.piece_count(), 1);
        assert_eq!(m.instances.len(), 3);
    }

    #[test]
    fn empty_model_has_an_empty_bill() {
        assert!(bom(&model(vec![])).is_empty());
    }

    #[test]
    fn csv_names_colours_and_quotes_fields() {
        let mut colors = ColorTable::new();
        colors.insert(4, ColorDef { code: 4, name: "Red, bright".into(), value: 0xC91A09, edge: 0, alpha: 1.0, luminance: None, finish: None });
        let m = model(vec![inst(0, "3001.dat", 4), inst(1, "3001.dat", 99)]);
        let csv = bom_csv(&bom(&m), &colors);
        assert_eq!(csv, "part,color_code,color_name,count\n3001.dat,4,\"Red, bright\",1\n3001.dat,99,,1\n");
    }
}
