use crate::colors::{format_color, parse_color};
use crate::math::{from_file_order, to_file_order, Mat};
use crate::text::{fmt_num, strip_bom};
use crate::types::{BfcMeta, Command, LDrawFile, Texmap, Winding};

/// Canonical key for file lookup: lower-case, forward slashes, single spaces (a reference line
/// does not keep how many there were).
pub fn normalize_file_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().replace('\\', "/")
}

fn parse_bfc(words: &[&str]) -> Option<BfcMeta> {
    let mut m = BfcMeta::default();
    for w in words {
        match *w {
            "CERTIFY" => m.certified = Some(true),
            "NOCERTIFY" => m.certified = Some(false),
            "CCW" => m.winding = Some(Winding::Ccw),
            "CW" => m.winding = Some(Winding::Cw),
            "CLIP" => m.clip = Some(true),
            "NOCLIP" => m.clip = Some(false),
            "INVERTNEXT" => m.invert_next = true,
            _ => {}
        }
    }
    (!m.is_empty()).then_some(m)
}

fn color(s: &str) -> i32 {
    parse_color(s).unwrap_or(-1)
}

/// A type-1 line as an editor reads it: all in `f64`, and `None` when anything is not a number.
pub(crate) fn parse_placement(line: &str) -> Option<(i32, Mat, String)> {
    let t: Vec<&str> = line.split_whitespace().collect();
    if t.len() < 15 || t[0] != "1" {
        return None;
    }
    let color = parse_color(t[1])?;
    let mut v = [0f64; 12];
    for (o, s) in v.iter_mut().zip(&t[2..14]) {
        *o = s.parse().ok().filter(|n: &f64| n.is_finite())?;
    }
    Some((color, from_file_order(v), t[14..].join(" ")))
}

/// The type-1 line placing `file` with `matrix`.
pub(crate) fn placement_line(color: i32, matrix: &Mat, file: &str) -> String {
    // the axes need more digits than the position: rounded to four they are no longer square
    let numbers: Vec<String> = to_file_order(matrix).iter().enumerate().map(|(i, &x)| fmt_num(x, if i < 3 { 4 } else { 6 })).collect();
    let numbers = numbers.join(" ");
    format!("1 {} {numbers} {file}", format_color(color))
}

/// The first `N` words as finite numbers; `None` when one is not, and the line is then left out
/// (a NaN would spread to the boxes, the normals and the exports).
fn nums<const N: usize>(t: &[&str]) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    for (o, s) in out.iter_mut().zip(t) {
        *o = s.parse().ok().filter(|n: &f32| n.is_finite())?;
    }
    Some(out)
}

/// The words after `0 !TEXMAP`. Cylindrical and spherical mappings are not supported: they give no
/// command, so their `0 !:` lines stay ignored and their fallback geometry is drawn.
fn parse_texmap(words: &[&str]) -> Option<Command> {
    let next = match *words.first()? {
        "START" => false,
        "NEXT" => true,
        "FALLBACK" => return Some(Command::TexmapFallback),
        "END" => return Some(Command::TexmapEnd),
        _ => return None,
    };
    if words.get(1) != Some(&"PLANAR") || words.len() < 12 {
        return None;
    }
    let image: Vec<&str> = words[11..].iter().take_while(|w| **w != "GLOSSMAP").copied().collect();
    let image = normalize_file_name(image.join(" ").trim_matches('"'));
    Some(Command::Texmap { next, map: Texmap { points: nums(&words[2..11])?, image } })
}

/// A geometry line (types 1 to 5), already split into words.
fn parse_geometry(t: &[&str]) -> Option<Command> {
    Some(match *t.first()? {
        "1" if t.len() >= 15 => Command::SubFile { color: color(t[1]), matrix: nums(&t[2..14])?, file: t[14..].join(" ") },
        "2" if t.len() >= 8 => Command::Line { color: color(t[1]), points: nums(&t[2..8])? },
        "3" if t.len() >= 11 => Command::Triangle { color: color(t[1]), points: nums(&t[2..11])? },
        "4" if t.len() >= 14 => Command::Quad { color: color(t[1]), points: nums(&t[2..14])? },
        "5" if t.len() >= 14 => Command::Conditional { color: color(t[1]), points: nums(&t[2..14])? },
        _ => return None,
    })
}

/// The files embedded with `0 !DATA name` followed by `0 !: <base64>` lines (texture images),
/// by normalised name. A block that is not valid base64 is left out.
pub fn parse_data(text: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut open: Option<(String, String)> = None;
    let mut close = |open: &mut Option<(String, String)>| {
        if let Some((name, b64)) = open.take() {
            if let Some(bytes) = decode_base64(&b64) {
                out.push((name, bytes));
            }
        }
    };
    for line in strip_bom(text).lines() {
        let line = line.trim();
        let mut t = line.split_whitespace();
        let (zero, meta) = (t.next(), t.next());
        match (zero, meta) {
            (Some("0"), Some("!DATA")) => {
                close(&mut open);
                let name = t.collect::<Vec<_>>().join(" ");
                open = Some((normalize_file_name(&name), String::new()));
            }
            (Some("0"), Some("!:")) => {
                if let Some((_, b64)) = &mut open {
                    b64.extend(t);
                }
            }
            (None, _) => {}
            _ => close(&mut open),
        }
    }
    close(&mut open);
    out
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().take_while(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Parses the text of a single LDraw file into commands.
/// Use [`parse_mpd`] for text that may contain several `0 FILE` sections.
pub fn parse_ldraw(text: &str) -> Vec<Command> {
    let mut out = Vec::new();
    for raw in strip_bom(text).lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        match t[0] {
            "0" => match t.get(1) {
                Some(&"STEP") => out.push(Command::Step),
                Some(&"BFC") => {
                    if let Some(b) = parse_bfc(&t[2..]) {
                        out.push(Command::Bfc(b));
                    }
                }
                Some(&"!TEXMAP") => out.extend(parse_texmap(&t[2..])),
                Some(&"!:") => out.extend(parse_geometry(&t[2..]).map(|c| Command::Textured(Box::new(c)))),
                _ => {}
            },
            _ => out.extend(parse_geometry(&t)),
        }
    }
    out
}

fn is_nofile(line: &str) -> bool {
    let mut it = line.split_whitespace();
    it.next() == Some("0") && it.next() == Some("NOFILE")
}

/// Splits LDraw text on `0 FILE name` / `0 NOFILE` and parses each section.
/// Text without any `0 FILE` line yields one file named "main".
pub fn parse_mpd(text: &str) -> Vec<LDrawFile> {
    let text = strip_bom(text);
    let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if let Some(name) = header_name(line) {
            sections.push((name.to_string(), Vec::new()));
            open = true;
        } else if is_nofile(line) {
            open = false;
        } else if open {
            if let Some(s) = sections.last_mut() {
                s.1.push(line);
            }
        }
    }
    if sections.is_empty() {
        return vec![LDrawFile { name: "main".into(), commands: parse_ldraw(text) }];
    }
    sections
        .into_iter()
        .map(|(name, lines)| LDrawFile { name, commands: parse_ldraw(&lines.join("\n")) })
        .collect()
}

/// Name after `0 FILE`, trimmed. The line is `0 FILE name`, spaces around ignored.
fn header_name(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('0')?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start().strip_prefix("FILE")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let name = rest.trim();
    (!name.is_empty()).then_some(name)
}
