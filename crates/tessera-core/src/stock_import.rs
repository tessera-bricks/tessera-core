//! Part lists from other tools, turned into the stock CSV the editor reads (`element_id,ldraw_part,ldraw_color,
//! quantity,is_spare`): LDCad's parts bin (`.pbg`), Rebrickable's CSV, the LEGO Pick-a-Brick CSV and BrickStore's
//! `.bsx`. The numbers of colours and parts differ from one catalogue to the next, so the Rebrickable data (its
//! `elements.csv`, `color_mappings.csv` and `part_mappings.csv`) is what converts them; without it, the formats that
//! cannot be read without it say so, and the others are read as they are.

pub use crate::catalog::Catalog as Maps;
use crate::colors::parse_color;
use crate::text::{csv_cells, csv_field, strip_bom};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// The stock CSV itself, or a bill of materials (columns `ldraw_color` / `color_code`).
    Stock,
    /// LDCad's parts bin: `3001.dat:[sourceInv=parts] [color=4] [count=2]`. LDraw numbers, nothing to convert.
    LdcadBin,
    /// `Part,Color,Quantity,Is Spare`: Rebrickable numbers.
    Rebrickable,
    /// `elementId,quantity`: LEGO's element numbers.
    PickABrick,
    /// BrickStore / BrickLink XML: BrickLink numbers.
    BrickStore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The format cannot be read without the Rebrickable data (which one is missing: a file name).
    NeedsRebrickable(&'static str),
    Bad(String),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::NeedsRebrickable(file) => write!(f, "needs {file} of the Rebrickable data"),
            ImportError::Bad(e) => f.write_str(e),
        }
    }
}

/// What a conversion gives.
#[derive(Debug, Default)]
pub struct Converted {
    /// The stock CSV.
    pub csv: String,
    /// Lines left out (an element or a part the data does not know, a minifigure, a set...).
    pub skipped: usize,
    /// The colours were taken for LDraw codes as they came (the Rebrickable data is off): a few differ.
    pub colors_unconverted: bool,
}

/// The format of a file, from its name and its start.
pub fn detect(file_name: &str, text: &str) -> Format {
    let lower = file_name.to_lowercase();
    let head = strip_bom(text).trim_start();
    if lower.ends_with(".pbg") || head.starts_with("[options]") {
        return Format::LdcadBin;
    }
    if lower.ends_with(".bsx") || lower.ends_with(".xml") || head.starts_with("<BrickStoreXML") || head.starts_with("<?xml") {
        return Format::BrickStore;
    }
    let header = head.lines().next().unwrap_or("").to_lowercase();
    let h: Vec<String> = csv_cells(&header).iter().map(|c| c.trim().to_string()).collect();
    if h.iter().any(|c| c == "elementid") && h.iter().any(|c| c == "quantity") {
        return Format::PickABrick;
    }
    if h.iter().any(|c| c == "color") && h.iter().any(|c| c == "part") && !h.iter().any(|c| c == "color_code" || c == "ldraw_color") {
        return Format::Rebrickable;
    }
    Format::Stock
}

/// A set's number and name from the name of the file: `rebrickable_parts_42088-1-cherry-picker(1).csv` gives
/// `42088-1-cherry-picker`.
pub fn list_name(file_stem: &str) -> String {
    let mut s = file_stem.trim();
    for prefix in ["rebrickable_parts_", "brickstore_parts_", "ldcad_parts_bin_", "lego_pab_parts_"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
        }
    }
    if let Some(open) = s.rfind('(') {
        if s.ends_with(')') && s[open + 1..s.len() - 1].bytes().all(|b| b.is_ascii_digit()) {
            s = s[..open].trim_end();
        }
    }
    s.to_string()
}

fn field<'a>(item: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = item.find(&open)? + open.len();
    let end = item[start..].find(&format!("</{tag}>"))? + start;
    Some(item[start..end].trim())
}

struct Out {
    csv: String,
    conv: Converted,
}

impl Out {
    fn new() -> Out {
        Out { csv: String::from("element_id,ldraw_part,ldraw_color,quantity,is_spare\n"), conv: Converted::default() }
    }
    fn add(&mut self, element: &str, part: &str, color: i32, quantity: u32, spare: bool) {
        self.csv.push_str(&format!("{},{},{color},{quantity},{spare}\n", csv_field(element), csv_field(part)));
    }
    fn finish(mut self) -> Result<Converted, ImportError> {
        if self.csv.lines().count() <= 1 {
            return Err(ImportError::Bad("no line".into()));
        }
        self.conv.csv = self.csv;
        Ok(self.conv)
    }
}

/// Reads `text` (of `format`) and gives the stock CSV.
pub fn convert(format: Format, text: &str, maps: &Maps) -> Result<Converted, ImportError> {
    let text = strip_bom(text);
    let mut out = Out::new();
    match format {
        Format::Stock => {
            // already a stock: the editor reads it as it is
            out.conv.csv = text.to_string();
            return Ok(out.conv);
        }
        Format::LdcadBin => {
            for line in text.lines() {
                let Some((file, rest)) = line.split_once(":[") else { continue };
                let rest = format!("[{rest}");
                let get = |key: &str| rest.split(['[', ']']).find_map(|t| t.trim().strip_prefix(&format!("{key}=")).map(str::to_string));
                let (Some(color), Some(count)) = (get("color").and_then(|c| parse_color(&c)), get("count").and_then(|c| c.parse::<u32>().ok())) else {
                    out.conv.skipped += 1;
                    continue;
                };
                let spare = get("sourceInv").is_some_and(|s| s.to_lowercase().contains("spare"));
                out.add("", file.trim().trim_end_matches(".dat"), color, count, spare);
            }
        }
        Format::Rebrickable => {
            let mut lines = text.lines().filter(|l| !l.trim().is_empty());
            let header: Vec<String> = csv_cells(lines.next().ok_or_else(|| ImportError::Bad("empty file".into()))?).iter().map(|c| c.trim().to_lowercase()).collect();
            let at = |names: &[&str]| names.iter().find_map(|n| header.iter().position(|h| h == n));
            let (Some(part), Some(color), Some(qty)) = (at(&["part", "part_num"]), at(&["color", "color_id"]), at(&["quantity", "qty"])) else {
                return Err(ImportError::Bad("columns Part, Color and Quantity expected".into()));
            };
            let spare = at(&["is spare", "is_spare"]);
            out.conv.colors_unconverted = !maps.has_colors();
            for line in lines {
                let c = csv_cells(line);
                let get = |i: usize| c.get(i).map_or("", |s| s.trim());
                let (Ok(rb), Ok(q)) = (get(color).parse::<i32>(), get(qty).parse::<u32>()) else {
                    out.conv.skipped += 1;
                    continue;
                };
                out.add("", maps.ldraw_part(get(part)), maps.ldraw_color(rb), q, spare.is_some_and(|i| get(i).eq_ignore_ascii_case("true")));
            }
        }
        Format::PickABrick => {
            if !maps.has_elements() {
                return Err(ImportError::NeedsRebrickable("elements.csv"));
            }
            out.conv.colors_unconverted = !maps.has_colors();
            for line in text.lines().skip(1).filter(|l| !l.trim().is_empty()) {
                let c = csv_cells(line);
                let (Some(id), Some(q)) = (c.first().map(|s| s.trim().to_string()), c.get(1).and_then(|s| s.trim().parse::<u32>().ok())) else {
                    out.conv.skipped += 1;
                    continue;
                };
                match maps.element(&id) {
                    Some((part, rb)) => out.add(&id, maps.ldraw_part(part), maps.ldraw_color(rb), q, false),
                    None => out.conv.skipped += 1,
                }
            }
        }
        Format::BrickStore => {
            // BrickLink colours are numbered in their own way: no guessing without the table
            if !maps.has_colors() || !maps.has_bricklink_colors() {
                return Err(ImportError::NeedsRebrickable("color_mappings.csv"));
            }
            for item in text.split("<Item>").skip(1) {
                let item = item.split("</Item>").next().unwrap_or("");
                if field(item, "ItemTypeID").is_some_and(|t| t != "P") {
                    out.conv.skipped += 1;
                    continue;
                }
                let (Some(id), Some(color), Some(q)) = (field(item, "ItemID"), field(item, "ColorID").and_then(|c| c.parse::<i32>().ok()), field(item, "Qty").and_then(|q| q.parse::<u32>().ok())) else {
                    out.conv.skipped += 1;
                    continue;
                };
                let Some(rb) = maps.color_from_bricklink(color) else {
                    out.conv.skipped += 1;
                    continue;
                };
                let part = maps.ldraw_part(maps.part_from_bricklink(id));
                out.add("", part, maps.ldraw_color(rb), q, field(item, "Status") == Some("E"));
            }
        }
    }
    out.finish()
}


// ------------------------------------------------------------------ writing a list

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// `Part,Color,Quantity,Is Spare` (Rebrickable numbers).
    Rebrickable,
    /// `elementId,quantity` (LEGO's Pick-a-Brick).
    PickABrick,
    /// BrickLink's wanted-list XML.
    BrickLink,
    /// BrickStore's `.bsx`.
    BrickStore,
    /// LDCad's parts bin.
    LdcadBin,
    /// A table to read or print.
    Html,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 6] = [ExportFormat::Rebrickable, ExportFormat::PickABrick, ExportFormat::BrickLink, ExportFormat::BrickStore, ExportFormat::LdcadBin, ExportFormat::Html];

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Rebrickable | ExportFormat::PickABrick => "csv",
            ExportFormat::BrickLink => "xml",
            ExportFormat::BrickStore => "bsx",
            ExportFormat::LdcadBin => "pbg",
            ExportFormat::Html => "html",
        }
    }

    /// The Rebrickable file the format cannot be written without, when there is one.
    pub fn needs(self, maps: &Maps) -> Option<&'static str> {
        match self {
            ExportFormat::PickABrick if !maps.has_elements() => Some("elements.csv"),
            ExportFormat::BrickLink | ExportFormat::BrickStore if !maps.has_bricklink_colors() => Some("color_mappings.csv"),
            _ => None,
        }
    }
}

/// One line of a list to write: a part in a colour, in LDraw numbers, with the words a table shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ListLine {
    /// The library file without its extension (`3001`).
    pub part: String,
    pub color: i32,
    pub quantity: u32,
    pub name: String,
    pub color_name: String,
    pub rgb: u32,
}

#[derive(Debug, Default)]
pub struct Written {
    pub text: String,
    /// Lines the format cannot name (no element for this part in this colour).
    pub skipped: usize,
    /// The numbers were written as LDraw ones (the Rebrickable data is off): a few differ in the other catalogue.
    pub numbers_unconverted: bool,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Writes `lines` in `format`, converting the numbers with `maps`.
pub fn export(format: ExportFormat, title: &str, lines: &[ListLine], maps: &Maps) -> Result<Written, ImportError> {
    if let Some(file) = format.needs(maps) {
        return Err(ImportError::NeedsRebrickable(file));
    }
    let mut w = Written::default();
    let unconverted = !maps.has_colors() && !matches!(format, ExportFormat::LdcadBin | ExportFormat::Html);
    w.numbers_unconverted = unconverted;
    match format {
        ExportFormat::Rebrickable => {
            w.text.push_str("Part,Color,Quantity,Is Spare\n");
            for l in lines {
                w.text.push_str(&format!("{},{},{},False\n", csv_field(maps.rebrickable_part(&l.part)), maps.rebrickable_color(l.color), l.quantity));
            }
        }
        ExportFormat::PickABrick => {
            w.text.push_str("elementId,quantity\n");
            for l in lines {
                match maps.element_of(maps.rebrickable_part(&l.part), maps.rebrickable_color(l.color)) {
                    Some(e) => w.text.push_str(&format!("{e},{}\n", l.quantity)),
                    None => w.skipped += 1,
                }
            }
        }
        ExportFormat::BrickLink | ExportFormat::BrickStore => {
            let (open, close) = if format == ExportFormat::BrickLink { ("<INVENTORY>", "</INVENTORY>") } else { ("<BrickStoreXML><Inventory>", "</Inventory></BrickStoreXML>") };
            w.text.push_str(open);
            for l in lines {
                let Some(color) = maps.bricklink_color(maps.rebrickable_color(l.color)) else {
                    w.skipped += 1;
                    continue;
                };
                let part = maps.bricklink_part(maps.rebrickable_part(&l.part));
                if format == ExportFormat::BrickLink {
                    w.text.push_str(&format!("<ITEM><ITEMTYPE>P</ITEMTYPE><ITEMID>{}</ITEMID><COLOR>{color}</COLOR><MINQTY>{}</MINQTY></ITEM>", escape(part), l.quantity));
                } else {
                    w.text.push_str(&format!("<Item><ItemTypeID>P</ItemTypeID><ItemID>{}</ItemID><ColorID>{color}</ColorID><Qty>{}</Qty></Item>", escape(part), l.quantity));
                }
            }
            w.text.push_str(close);
            w.text.push('\n');
        }
        ExportFormat::LdcadBin => {
            w.text.push_str(&format!("[options]\nkind=basic\ncaption={title}\nsortOn=description\n\n<items>\n"));
            for l in lines {
                w.text.push_str(&format!("{}.dat:[sourceInv=parts] [color={}] [count={}]\n", l.part, l.color, l.quantity));
            }
        }
        ExportFormat::Html => {
            let total: u32 = lines.iter().map(|l| l.quantity).sum();
            w.text.push_str(&format!(
                "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{t}</title><style>body{{font:14px system-ui,sans-serif;margin:2em}}table{{border-collapse:collapse}}td,th{{padding:4px 10px;border-bottom:1px solid #ddd;text-align:left}}.sw{{display:inline-block;width:16px;height:16px;border:1px solid #888;border-radius:3px;vertical-align:middle;margin-right:6px}}td.n{{text-align:right}}</style></head><body>\n<h1>{t}</h1>\n<p>{} / {total}</p>\n<table><tr><th>Part</th><th>Name</th><th>Colour</th><th>Qty</th></tr>\n",
                lines.len(),
                t = escape(title)
            ));
            for l in lines {
                w.text.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td><span class=\"sw\" style=\"background:#{:06X}\"></span>{} ({})</td><td class=\"n\">{}</td></tr>\n",
                    escape(&l.part),
                    escape(&l.name),
                    l.rgb & 0xFFFFFF,
                    escape(&l.color_name),
                    l.color,
                    l.quantity
                ));
            }
            w.text.push_str("</table></body></html>\n");
        }
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maps() -> Maps {
        Maps::from_texts(
            Some("element_id,part_num,color_id,design_id\n4107765,6553,0,\n6000001,58176,182,\n"),
            Some("id,ext_system,ext_id,ext_descr,is_export_id,is_import_id\n0,BL,11,\"[\"\"Black\"\"]\",True,True\n0,LD,256,\"[\"\"Rubber_Black\"\"]\",False,True\n0,LD,0,\"[\"\"Black\"\"]\",True,True\n182,BL,98,x,True,True\n182,LD,57,x,True,True\n"),
            Some("part_num,ext_system,ext_id,is_export_id,is_import_id\n3705,BL,370526,True,True\n"),
        )
    }

    fn rows(c: &Converted) -> Vec<String> {
        c.csv.lines().skip(1).map(str::to_string).collect()
    }

    #[test]
    fn each_format_is_recognised_and_read() {
        assert_eq!(detect("a.pbg", ""), Format::LdcadBin);
        assert_eq!(detect("a.bsx", ""), Format::BrickStore);
        assert_eq!(detect("a.csv", "elementId,quantity\n1,2\n"), Format::PickABrick);
        assert_eq!(detect("a.csv", "Part,Color,Quantity,Is Spare\n"), Format::Rebrickable);
        assert_eq!(detect("a.csv", "ldraw_part,ldraw_color,quantity\n"), Format::Stock);
        let pbg = "[options]\nkind=basic\n\n<items>\n6553.dat:[sourceInv=parts] [color=0] [count=1]\n58176.dat:[sourceInv=spares] [color=57] [count=2]\n";
        assert_eq!(rows(&convert(Format::LdcadBin, pbg, &Maps::default()).unwrap()), [",6553,0,1,false", ",58176,57,2,true"]);
        let rb = "Part,Color,Quantity,Is Spare\n6553,0,1,False\n58176,182,1,True\n";
        assert_eq!(rows(&convert(Format::Rebrickable, rb, &maps()).unwrap()), [",6553,0,1,false", ",58176,57,1,true"], "182 is LDraw 57; the exported Black is 0");
        let unconverted = convert(Format::Rebrickable, rb, &Maps::default()).unwrap();
        assert!(unconverted.colors_unconverted && rows(&unconverted)[1] == ",58176,182,1,true", "without the data the numbers stay");
        let pab = "elementId,quantity\n4107765,1\n999,3\n6000001,2\n";
        let c = convert(Format::PickABrick, pab, &maps()).unwrap();
        assert_eq!((rows(&c), c.skipped), (vec!["4107765,6553,0,1,false".to_string(), "6000001,58176,57,2,false".to_string()], 1));
        assert_eq!(convert(Format::PickABrick, pab, &Maps::default()).unwrap_err(), ImportError::NeedsRebrickable("elements.csv"));
        let bsx = "<BrickStoreXML><Inventory><Item><ItemTypeID>P</ItemTypeID><ItemID>370526</ItemID><ColorID>11</ColorID><Qty>5</Qty></Item><Item><ItemTypeID>M</ItemTypeID><ItemID>x</ItemID><ColorID>0</ColorID><Qty>1</Qty></Item></Inventory></BrickStoreXML>";
        let c = convert(Format::BrickStore, bsx, &maps()).unwrap();
        assert_eq!((rows(&c), c.skipped), (vec![",3705,0,5,false".to_string()], 1), "BrickLink part 370526 is 3705, colour 11 is black");
        assert_eq!(convert(Format::BrickStore, bsx, &Maps::default()).unwrap_err(), ImportError::NeedsRebrickable("color_mappings.csv"));
    }

    #[test]
    fn a_list_is_written_in_each_format_and_read_back() {
        let lines = vec![
            ListLine { part: "6553".into(), color: 0, quantity: 1, name: "Technic Bush".into(), color_name: "Black".into(), rgb: 0x05131D },
            ListLine { part: "58176".into(), color: 57, quantity: 2, name: "Light".into(), color_name: "Trans_Orange".into(), rgb: 0xFF8000 },
        ];
        let m = maps();
        let rb = export(ExportFormat::Rebrickable, "t", &lines, &m).unwrap();
        assert_eq!(rb.text, "Part,Color,Quantity,Is Spare\n6553,0,1,False\n58176,182,2,False\n", "LDraw 57 is Rebrickable 182");
        // what we write, we read
        let back = convert(Format::Rebrickable, &rb.text, &m).unwrap();
        assert_eq!(rows(&back), [",6553,0,1,false", ",58176,57,2,false"]);
        let pbg = export(ExportFormat::LdcadBin, "42088", &lines, &Maps::default()).unwrap();
        assert_eq!(rows(&convert(Format::LdcadBin, &pbg.text, &Maps::default()).unwrap()), [",6553,0,1,false", ",58176,57,2,false"]);
        let pab = export(ExportFormat::PickABrick, "t", &lines, &m).unwrap();
        assert_eq!((pab.text.as_str(), pab.skipped), ("elementId,quantity\n4107765,1\n6000001,2\n", 0));
        let bsx = export(ExportFormat::BrickStore, "t", &lines, &m).unwrap();
        assert_eq!(bsx.skipped, 0);
        assert!(bsx.text.contains("<ItemID>6553</ItemID><ColorID>11</ColorID><Qty>1</Qty>"));
        assert!(bsx.text.contains("<ItemID>58176</ItemID><ColorID>98</ColorID><Qty>2</Qty>"), "Trans-Orange is BrickLink 98");
        // and BrickStore reads what it wrote
        assert_eq!(rows(&convert(Format::BrickStore, &bsx.text, &m).unwrap()), [",6553,0,1,false", ",58176,57,2,false"]);
        assert!(export(ExportFormat::Html, "a<b", &lines, &Maps::default()).unwrap().text.contains("a&lt;b"));
        assert_eq!(export(ExportFormat::PickABrick, "t", &lines, &Maps::default()).unwrap_err(), ImportError::NeedsRebrickable("elements.csv"));
        assert_eq!(export(ExportFormat::BrickLink, "t", &lines, &Maps::default()).unwrap_err(), ImportError::NeedsRebrickable("color_mappings.csv"));
        let raw = export(ExportFormat::Rebrickable, "t", &lines, &Maps::default()).unwrap();
        assert!(raw.numbers_unconverted && raw.text.contains("58176,57,2"), "without the data the numbers stay");
    }

    #[test]
    fn the_name_of_the_list_is_the_set() {
        assert_eq!(list_name("rebrickable_parts_42088-1-cherry-picker(1)"), "42088-1-cherry-picker");
        assert_eq!(list_name("ldcad_parts_bin_42088-1-cherry-picker"), "42088-1-cherry-picker");
        assert_eq!(list_name("my list"), "my list");
    }
}
