//! LDraw colour table (from LDConfig.ldr) and colour-code resolution.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Finish {
    Chrome,
    Pearlescent,
    Rubber,
    MatteMetallic,
    Metal,
    Material,
}

impl Finish {
    fn from_keyword(s: &str) -> Option<Finish> {
        Some(match s {
            "CHROME" => Finish::Chrome,
            "PEARLESCENT" => Finish::Pearlescent,
            "RUBBER" => Finish::Rubber,
            "MATTE_METALLIC" => Finish::MatteMetallic,
            "METAL" => Finish::Metal,
            "MATERIAL" => Finish::Material,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorDef {
    pub code: i32,
    pub name: String,
    /// 0xRRGGBB
    pub value: u32,
    /// 0xRRGGBB, colour used for edge lines.
    pub edge: u32,
    /// 0..1 (1 = opaque).
    pub alpha: f32,
    pub luminance: Option<i32>,
    pub finish: Option<Finish>,
}

pub type ColorTable = HashMap<i32, ColorDef>;

/// The rubber colours (Rubber_Black 256) and the solid colour each one is made of (Black 0): the catalogue of
/// Rebrickable knows only the solid one, a tyre in rubber black is « black » for it. Matched by name.
pub fn rubber_bases(colors: &ColorTable) -> Vec<(i32, i32)> {
    let key = |name: &str| name.to_lowercase().replace("grey", "gray");
    let solid: HashMap<String, i32> = colors.values().filter(|c| c.finish != Some(Finish::Rubber)).map(|c| (key(&c.name), c.code)).collect();
    let mut out: Vec<(i32, i32)> = colors
        .values()
        .filter(|c| c.finish == Some(Finish::Rubber) || c.name.starts_with("Rubber_"))
        .filter_map(|c| solid.get(&key(c.name.trim_start_matches("Rubber_"))).map(|base| (c.code, *base)))
        .collect();
    out.sort_unstable();
    out
}

/// What a face/edge is drawn with once inheritance is resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedColor {
    pub value: u32,
    pub edge: u32,
    pub alpha: f32,
    pub finish: Option<Finish>,
}

pub const INHERIT_COLOR: i32 = 16;
pub const INHERIT_EDGE_COLOR: i32 = 24;
/// Direct colours are `DIRECT_COLOR | 0xRRGGBB`, written `0x2RRGGBB` in files.
pub const DIRECT_COLOR: i32 = 0x200_0000;

pub fn is_direct(code: i32) -> bool {
    (DIRECT_COLOR..DIRECT_COLOR + 0x100_0000).contains(&code)
}

/// A colour code as a file writes it: decimal, or hexadecimal (`0x2RRGGBB`) for a direct colour.
pub fn parse_color(s: &str) -> Option<i32> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => i32::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

/// A colour code written the way [`parse_color`] reads it.
pub fn format_color(code: i32) -> String {
    if is_direct(code) { format!("0x{code:07X}") } else { code.to_string() }
}

const DEFAULT_EDGE: u32 = 0x333333;

/// Fallback used when no parent colour exists (e.g. a part rendered on its own).
pub const DEFAULT_COLOR: ResolvedColor =
    ResolvedColor { value: 0x808080, edge: DEFAULT_EDGE, alpha: 1.0, finish: None };

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0)
}

/// Parses `0 !COLOUR` lines of an LDConfig.ldr text. Other lines are ignored.
pub fn parse_ldconfig(text: &str) -> ColorTable {
    let mut table = ColorTable::new();
    let mut edge_codes: Vec<(i32, i32)> = Vec::new(); // EDGE given as a colour code

    for raw in crate::text::strip_bom(text).lines() {
        let t: Vec<&str> = raw.split_whitespace().collect();
        if t.len() < 3 || t[0] != "0" || t[1] != "!COLOUR" {
            continue;
        }
        let mut def = ColorDef {
            code: -1,
            name: t[2].to_string(),
            value: 0,
            edge: DEFAULT_EDGE,
            alpha: 1.0,
            luminance: None,
            finish: None,
        };
        let mut edge_code = None;
        let mut i = 3;
        while i < t.len() {
            let val = t.get(i + 1).copied().unwrap_or("");
            match t[i] {
                "CODE" => {
                    def.code = val.parse().unwrap_or(-1);
                    i += 1;
                }
                "VALUE" => {
                    def.value = hex(val);
                    i += 1;
                }
                "EDGE" => {
                    if val.starts_with('#') {
                        def.edge = hex(val);
                    } else {
                        edge_code = val.parse().ok();
                    }
                    i += 1;
                }
                "ALPHA" => {
                    def.alpha = val.parse::<f32>().unwrap_or(255.0) / 255.0;
                    i += 1;
                }
                "LUMINANCE" => {
                    def.luminance = val.parse().ok();
                    i += 1;
                }
                other => {
                    if let Some(f) = Finish::from_keyword(other) {
                        def.finish = Some(f);
                    }
                }
            }
            i += 1;
        }
        if def.code < 0 {
            continue;
        }
        if let Some(e) = edge_code {
            edge_codes.push((def.code, e));
        }
        table.insert(def.code, def);
    }

    // Resolve `EDGE <code>` once every colour is known.
    for (code, target) in edge_codes {
        if let Some(v) = table.get(&target).map(|d| d.value) {
            if let Some(d) = table.get_mut(&code) {
                d.edge = v;
            }
        }
    }
    table
}

/// Direct colours 0x2RRGGBB: opaque, edge is a darkened fill (the spec leaves it to the renderer).
fn direct_color(code: i32) -> ResolvedColor {
    let value = (code as u32) & 0xff_ffff;
    let (r, g, b) = ((value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff);
    let edge = ((r >> 1) << 16) | ((g >> 1) << 8) | (b >> 1);
    ResolvedColor { value, edge, alpha: 1.0, finish: None }
}

/// Resolves a colour code in the context of its parent.
/// - 16: the parent's main colour
/// - 24: the parent's edge colour (as fill and edge)
/// - 0x2RRGGBB: direct colour
///
/// Unknown codes fall back to the parent's colour.
pub fn resolve_color(table: &ColorTable, code: i32, parent: ResolvedColor) -> ResolvedColor {
    if code == INHERIT_COLOR {
        return parent;
    }
    if code == INHERIT_EDGE_COLOR {
        return ResolvedColor { value: parent.edge, ..parent };
    }
    if is_direct(code) {
        return direct_color(code);
    }
    match table.get(&code) {
        None => parent,
        Some(d) => ResolvedColor { value: d.value, edge: d.edge, alpha: d.alpha, finish: d.finish },
    }
}
