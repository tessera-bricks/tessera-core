//! A stock of parts to build from: the inventory of a set, read from a CSV, and how much of it a
//! model already uses.

use crate::limits::{spend, MAX_DEPTH, MAX_VISITS};
use crate::colors::{parse_color, INHERIT_COLOR};
use crate::edit::Document;
use crate::parse::normalize_file_name;
use crate::text::{csv_cells, is_meta, strip_bom};
use std::collections::HashMap;

/// One line of an inventory: so many of a part in a colour.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StockLine {
    /// LEGO's element number, as printed in the instructions (empty when unknown).
    pub element: String,
    /// The library file, normalised (`3001.dat`).
    pub part: String,
    pub name: String,
    /// LDraw colour code; `None` when the list does not give one.
    pub color: Option<i32>,
    pub color_name: String,
    pub rgb: Option<u32>,
    pub quantity: u32,
    pub spare: bool,
}

/// Reads an inventory. The columns are found by their names, so both the hub's part list of a set
/// (`part_num,ldraw_part,…,ldraw_color,quantity,is_spare,element_id`) and a bill of materials
/// (`part,color_code,color_name,count`) are understood. Lines of the same element, part, colour
/// and kind (spare or not) are added up.
///
/// A bare `color` column is refused: other tools number colours differently from LDraw.
pub fn parse_stock(text: &str) -> Result<Vec<StockLine>, String> {
    let mut lines = strip_bom(text).lines().filter(|l| !l.trim().is_empty());
    let header: Vec<String> = csv_cells(lines.next().ok_or("empty file")?).iter().map(|c| c.trim().to_lowercase()).collect();
    let column = |names: &[&str]| names.iter().find_map(|n| header.iter().position(|h| h == n));
    let ldraw = column(&["ldraw_part"]);
    let part = column(&["part", "part_num"]);
    if ldraw.is_none() && part.is_none() {
        return Err("no part column".into());
    }
    let color = column(&["ldraw_color", "color_code"]).ok_or("no LDraw colour column (ldraw_color or color_code)")?;
    let quantity = column(&["quantity", "count", "qty"]).ok_or("no quantity column")?;
    let (element, name, color_name, rgb, spare) = (column(&["element_id", "element"]), column(&["name"]), column(&["color_name"]), column(&["color_rgb"]), column(&["is_spare", "spare"]));
    let mut out: Vec<StockLine> = Vec::new();
    let mut seen: HashMap<(String, String, Option<i32>, bool), usize> = HashMap::new();
    for (n, line) in lines.enumerate() {
        let c = csv_cells(line);
        let at = |i: Option<usize>| i.and_then(|i| c.get(i)).map_or("", |s| s.trim());
        let number = Some(at(ldraw)).filter(|s| !s.is_empty()).unwrap_or_else(|| at(part));
        if number.is_empty() {
            return Err(format!("line {}: no part", n + 2));
        }
        let quantity: u32 = at(Some(quantity)).parse().map_err(|_| format!("line {}: bad quantity", n + 2))?;
        let mut file = normalize_file_name(number);
        if !file.ends_with(".dat") && !file.ends_with(".ldr") {
            file.push_str(".dat");
        }
        let line = StockLine {
            element: at(element).to_string(),
            part: file,
            name: at(name).to_string(),
            color: parse_color(at(Some(color))).filter(|c| *c >= 0),
            color_name: at(color_name).to_string(),
            rgb: u32::from_str_radix(at(rgb).trim_start_matches('#'), 16).ok(),
            quantity,
            spare: matches!(at(spare).to_lowercase().as_str(), "true" | "t" | "1" | "yes"),
        };
        match seen.entry((line.element.clone(), line.part.clone(), line.color, line.spare)) {
            std::collections::hash_map::Entry::Occupied(e) => out[*e.get()].quantity += line.quantity,
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(out.len());
                out.push(line);
            }
        }
    }
    if out.is_empty() {
        return Err("no line".into());
    }
    Ok(out)
}

/// How many of each (part file, colour) the model holds: the sub-models of the file are counted as
/// often as they are placed. A section named `*.dat` is a part of its own, not a sub-model.
pub fn piece_counts(doc: &Document) -> HashMap<(String, i32), u32> {
    let mut out = HashMap::new();
    walk(doc, &mut vec![0], INHERIT_COLOR, &mut out, &mut { MAX_VISITS });
    out
}

/// `above` holds the files that lead here, the last one being read.
fn walk(doc: &Document, above: &mut Vec<usize>, inherited: i32, out: &mut HashMap<(String, i32), u32>, budget: &mut usize) {
    let Some(&file) = above.last() else { return };
    for p in doc.parts_of(file) {
        if !spend(budget) {
            return;
        }
        let name = normalize_file_name(&p.part);
        let color = if p.color == INHERIT_COLOR { inherited } else { p.color };
        match doc.section_of(&name) {
            Some(sub) if !name.ends_with(".dat") => {
                if above.len() < MAX_DEPTH && !above.contains(&sub) {
                    above.push(sub);
                    walk(doc, above, color, out, budget);
                    above.pop();
                }
            }
            _ => *out.entry((name, color)).or_default() += 1,
        }
    }
}

/// How many of each line of the stock the model uses. Lines of the same part and colour (two element
/// numbers for one thing, spares) are filled one after the other, spares last; what is used beyond
/// all of them is counted on the last one filled.
pub fn stock_used(lines: &[StockLine], counts: &HashMap<(String, i32), u32>) -> Vec<u32> {
    let mut left = counts.clone();
    let mut out = vec![0; lines.len()];
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&i| lines[i].spare);
    let mut last: HashMap<(&str, i32), usize> = HashMap::new();
    for i in order {
        let l = &lines[i];
        let Some(color) = l.color else { continue };
        if let Some(n) = left.get_mut(&(l.part.clone(), color)) {
            out[i] = (*n).min(l.quantity);
            *n -= out[i];
        }
        if !l.spare || !last.contains_key(&(l.part.as_str(), color)) {
            last.insert((l.part.as_str(), color), i);
        }
    }
    for ((part, color), i) in last {
        out[i] += left.get(&(part.to_string(), color)).copied().unwrap_or(0);
    }
    out
}

/// The parts a printed or assembled one is made on, most likely first: `3037pr0021.dat` gives
/// `3037.dat`, `973c23h02pr9953.dat` gives `973c23h02.dat` then `973.dat`. The library may have
/// none of them.
pub fn base_parts(part: &str) -> Vec<String> {
    let name = normalize_file_name(part);
    let stem = name.strip_suffix(".dat").unwrap_or(&name);
    let bytes = stem.as_bytes();
    // where a suffix starting with one of these, then a digit, begins (after the number)
    let cut = |marks: &[&str], within: &str| (1..within.len()).find(|&i| bytes[i - 1].is_ascii_alphanumeric() && marks.iter().any(|m| within[i..].strip_prefix(m).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))));
    let plain = cut(&["pr", "pat", "pb", "ps", "p"], stem).map_or(stem, |i| &stem[..i]);
    let mut out = Vec::new();
    for candidate in [Some(plain), cut(&["c"], plain).map(|i| &plain[..i])].into_iter().flatten() {
        let file = format!("{candidate}.dat");
        if file != name && !out.contains(&file) {
            out.push(file);
        }
    }
    out
}

/// Takes the part numbered `number` out of a file, as sections to add to a model, the part named
/// `<number>.dat`. A file without sections is the part itself; of a multi-part file, the `.dat`
/// section whose name has the number is taken, with the sections it uses.
pub fn extract_part(text: &str, number: &str) -> Result<String, String> {
    let as_name = format!("{number}.dat");
    let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
    for line in strip_bom(text).lines() {
        if is_meta(line, "FILE") {
            sections.push((line.split_whitespace().skip(2).collect::<Vec<_>>().join(" "), Vec::new()));
        } else if let Some(s) = sections.last_mut() {
            s.1.push(line);
        }
    }
    let draws = |lines: &[&str]| lines.iter().any(|l| matches!(l.split_whitespace().next(), Some("1" | "3" | "4")));
    if sections.is_empty() {
        let lines: Vec<&str> = strip_bom(text).lines().collect();
        return if draws(&lines) { Ok(format!("0 FILE {as_name}\n{}\n", lines.join("\n"))) } else { Err("no part in this file".into()) };
    }
    let keys: Vec<String> = sections.iter().map(|s| normalize_file_name(&s.0)).collect();
    let wanted = normalize_file_name(number);
    let main = keys
        .iter()
        .position(|k| k.ends_with(".dat") && !k.starts_with("s/") && k.trim_end_matches(".dat").split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == wanted))
        .ok_or_else(|| format!("no part {number} in this file"))?;
    // the sections it uses, whatever their depth
    let reference = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        (words.first() == Some(&"1") && words.len() > 14).then(|| normalize_file_name(&words[14..].join(" ")))
    };
    let mut taken = vec![main];
    let mut at = 0;
    while at < taken.len() {
        for line in &sections[taken[at]].1 {
            if let Some(i) = reference(line).and_then(|r| keys.iter().position(|k| *k == r)) {
                if !taken.contains(&i) {
                    taken.push(i);
                }
            }
        }
        at += 1;
    }
    if !draws(&sections[main].1) {
        return Err(format!("part {number} is empty in this file"));
    }
    let mut out = String::new();
    for &i in &taken {
        out.push_str(&format!("0 FILE {}\n", if i == main { as_name.as_str() } else { sections[i].0.as_str() }));
        for line in &sections[i].1 {
            out.push_str(line);
            out.push('\n');
        }
    }
    Ok(out)
}

/// The words a model keeps a substitution under, in a comment other programs ignore:
/// `0 !TESSERA SUBSTITUTE <colour> | <used> | <original> | <element or -> | <count>`.
const SUBSTITUTE: &str = "!TESSERA SUBSTITUTE ";

/// A part of a set that the model is built with another one in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Substitute {
    pub color: i32,
    /// The part the model has.
    pub used: String,
    /// The part of the set.
    pub original: String,
    /// The set's element number for it (may be empty).
    pub element: String,
    /// How many the set has.
    pub count: u32,
}

impl Substitute {
    /// The comment line the model keeps it as.
    pub fn line(&self) -> String {
        let element = if self.element.is_empty() { "-" } else { &self.element };
        format!("0 {SUBSTITUTE}{} | {} | {} | {element} | {}", self.color, self.used, self.original, self.count)
    }

    /// Reads a line of a model, if it is one of these.
    pub fn parse(line: &str) -> Option<Substitute> {
        let rest = line.trim().strip_prefix('0')?.trim_start().strip_prefix(SUBSTITUTE)?;
        let mut f = rest.split('|').map(str::trim);
        let color = parse_color(f.next()?)?;
        let (used, original, element) = (f.next()?, f.next()?, f.next()?);
        let count = f.next()?.parse().ok()?;
        Some(Substitute { color, used: used.into(), original: original.into(), element: if element == "-" { String::new() } else { element.into() }, count })
    }
}

/// The substitutions a model's text records.
pub fn parse_substitutes(text: &str) -> Vec<Substitute> {
    text.lines().filter_map(Substitute::parse).collect()
}

/// How many of the `count` pieces of (`part`, `color`) in a model stand for another part, and
/// which: (the substitution, how many of these pieces).
pub fn substituted<'a>(subs: &'a [Substitute], part: &str, color: i32, count: usize) -> Vec<(&'a Substitute, usize)> {
    let part = normalize_file_name(part);
    let mut left = count;
    let mut out = Vec::new();
    for s in subs.iter().filter(|s| s.color == color && normalize_file_name(&s.used) == part) {
        let n = left.min(s.count as usize);
        if n > 0 {
            out.push((s, n));
            left -= n;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: &str = "part_num,ldraw_part,name,color_id,color_name,color_rgb,ldraw_color,quantity,is_spare,element_id
3023,28653,\"Plate 1 x 2, rounded\",28,Dark Tan,958A73,28,3,false,4528604
3023,28653,\"Plate 1 x 2, rounded\",28,Dark Tan,958A73,28,1,true,4528604
2780,,Pin,0,Black,05131D,0,5,false,4121715
2780,2780,Pin,0,Black,05131D,0,2,false,9999999
";

    #[test]
    fn a_model_keeps_what_it_is_built_with_instead() {
        let sub = Substitute { color: 71, used: "3037.dat".into(), original: "3037pr0021.dat".into(), element: "6328203".into(), count: 2 };
        assert_eq!(Substitute::parse(&sub.line()), Some(sub.clone()));
        let spaced = Substitute { used: "a set - 1.dat".into(), element: String::new(), ..sub.clone() };
        assert_eq!(parse_substitutes(&format!("0 title\n{}\n1 71 0 0 0 1 0 0 0 1 0 0 0 1 3037.dat\n", spaced.line())), vec![spaced]);
        assert_eq!(substituted(std::slice::from_ref(&sub), "3037.DAT", 71, 5), vec![(&sub, 2)]);
        assert_eq!(substituted(std::slice::from_ref(&sub), "3037.dat", 71, 1), vec![(&sub, 1)]);
        assert!(substituted(&[sub], "3037.dat", 4, 5).is_empty());

        let mut d = crate::Document::from_text("0 FILE main.ldr\n0 Name: main.ldr\n1 71 0 0 0 1 0 0 0 1 0 0 0 1 3037.dat\n0 FILE b.ldr\n");
        let sub = Substitute { color: 71, used: "3037.dat".into(), original: "x.dat".into(), element: "1".into(), count: 1 };
        assert!(d.set_substitutes(std::slice::from_ref(&sub)));
        assert!(!d.set_substitutes(std::slice::from_ref(&sub)), "the same again changes nothing");
        assert_eq!(d.substitutes(), vec![sub.clone()]);
        assert!(d.to_text().starts_with(&format!("0 FILE main.ldr\n0 Name: main.ldr\n{}\n1 ", sub.line())), "{}", d.to_text());
        assert!(d.set_substitutes(&[]) && d.substitutes().is_empty() && !d.to_text().contains("SUBSTITUTE"));
    }

    #[test]
    fn reads_the_part_list_of_a_set() {
        let s = parse_stock(HUB).unwrap();
        assert_eq!(s.len(), 4);
        assert_eq!((s[0].element.as_str(), s[0].part.as_str(), s[0].color, s[0].quantity), ("4528604", "28653.dat", Some(28), 3));
        assert_eq!(s[0].name, "Plate 1 x 2, rounded");
        assert_eq!(s[0].rgb, Some(0x958A73));
        assert!(s[1].spare);
        assert_eq!(s[2].part, "2780.dat", "without an LDraw number, the part's own");
    }

    #[test]
    fn reads_a_bill_of_materials_and_adds_up_repeated_lines() {
        let s = parse_stock("part,color_code,color_name,count\n3001.dat,4,Red,2\n3001.dat,4,Red,3\n").unwrap();
        assert_eq!((s.len(), s[0].part.as_str(), s[0].quantity), (1, "3001.dat", 5));
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        assert!(parse_stock("").is_err());
        assert!(parse_stock("Part,Color,Quantity\n3001,4,2\n").is_err(), "another tool's colour numbers");
        assert!(parse_stock("part,color_code,count\n3001,4,two\n").is_err());
        assert!(parse_stock("part,color_code,count\n").is_err());
    }

    #[test]
    fn counts_what_the_model_uses_through_its_sub_models() {
        let doc = Document::from_text("0 FILE main.ldr\n1 0 0 0 0 1 0 0 0 1 0 0 0 1 2780.dat\n1 28 0 0 0 1 0 0 0 1 0 0 0 1 g.ldr\n1 4 40 0 0 1 0 0 0 1 0 0 0 1 g.ldr\n0 FILE g.ldr\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 28653.dat\n1 0 0 8 0 1 0 0 0 1 0 0 0 1 2780.DAT\n");
        let c = piece_counts(&doc);
        assert_eq!(c[&("28653.dat".to_string(), 28)], 1, "colour 16 takes the colour of the placement");
        assert_eq!(c[&("28653.dat".to_string(), 4)], 1);
        assert_eq!(c[&("2780.dat".to_string(), 0)], 3);
    }

    #[test]
    fn fills_the_lines_of_one_thing_in_turn() {
        let s = parse_stock(HUB).unwrap();
        let counts = HashMap::from([(("2780.dat".to_string(), 0), 6), (("28653.dat".to_string(), 28), 4)]);
        assert_eq!(stock_used(&s, &counts), vec![3, 1, 5, 1]);
        // beyond everything there is
        let counts = HashMap::from([(("2780.dat".to_string(), 0), 9), (("28653.dat".to_string(), 28), 6)]);
        assert_eq!(stock_used(&s, &counts), vec![5, 1, 5, 4]);
    }

    #[test]
    fn finds_what_a_printed_part_is_made_on() {
        assert_eq!(base_parts("3037pr0021.dat"), ["3037.dat"]);
        assert_eq!(base_parts("3626cpr1792.dat"), ["3626c.dat"]);
        assert_eq!(base_parts("973c23h02pr9953.dat"), ["973c23h02.dat", "973.dat"]);
        assert_eq!(base_parts("970c07.dat"), ["970.dat"]);
        assert_eq!(base_parts("20952p02.dat"), ["20952.dat"]);
        assert!(base_parts("3001.dat").is_empty() && base_parts("3626c.dat").is_empty());
    }

    #[test]
    fn takes_a_part_and_what_it_uses_out_of_a_model() {
        let text = "0 FILE x - main.ldr\n1 71 0 0 0 1 0 0 0 1 0 0 0 1 75297-1 - 42863.dat\n0 FILE 75297-1 - 42863.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\42863s01.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 stud.dat\n0 FILE s\\42863s01.dat\n3 16 0 0 0 1 0 0 0 1 0\n";
        let got = extract_part(text, "42863").unwrap();
        assert!(got.starts_with("0 FILE 42863.dat\n"));
        assert!(got.contains("0 FILE s\\42863s01.dat\n3 16") && !got.contains("main.ldr"));
        assert!(extract_part(text, "9999").is_err());
        assert!(extract_part("0 a part\n3 16 0 0 0 1 0 0 0 1 0\n", "5").unwrap().starts_with("0 FILE 5.dat"));

        let mut doc = Document::from_text("1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n");
        doc.append_sections(&got);
        assert_eq!(doc.parts().count(), 1, "the main file is what it was");
        assert_eq!(doc.file_names(), ["main.ldr", "42863.dat", "s\\42863s01.dat"]);
    }
}
