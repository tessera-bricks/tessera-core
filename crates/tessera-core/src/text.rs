//! Small text helpers shared by the readers and writers of the crate.

/// The text without the byte-order mark some editors put first.
pub(crate) fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The line ending of the text, from its first line: CRLF (what the LDraw specification asks for)
/// or LF.
pub(crate) fn line_ending(text: &str) -> &'static str {
    if text.split_once('\n').is_some_and(|(first, _)| first.ends_with('\r')) { "\r\n" } else { "\n" }
}

/// A number with at most `decimals` decimals, no trailing zeros and no "-0".
pub(crate) fn fmt_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.into() }
}

/// Whether the line is the meta `0 <word> ...` (`STEP`, `FILE`).
pub(crate) fn is_meta(line: &str, word: &str) -> bool {
    let mut w = line.split_whitespace();
    w.next() == Some("0") && w.next() == Some(word)
}

/// The text after `0 <key>`, when the line is that meta. The key must be a whole word (`Name:` is
/// not `Name:x`).
pub(crate) fn meta<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix('0')?.trim_start().strip_prefix(key)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// The cells of one CSV line (quotes doubled inside quoted fields; no line breaks in a field).
pub(crate) fn csv_cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let last = out.len() - 1;
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                out[last].push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(String::new()),
            _ => out[last].push(c),
        }
    }
    out
}

/// A value as a CSV field, quoted when it needs to be.
pub(crate) fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_short() {
        assert_eq!([20.0, -0.00001, 1.5, 100.0].map(|v| fmt_num(v, 4)), ["20", "0", "1.5", "100"]);
        assert_eq!(fmt_num(100.0, 0), "100");
    }

    #[test]
    fn csv_fields_come_back_as_they_went() {
        let fields = ["a", "b, c", "d \"e\""];
        let line = fields.map(csv_field).join(",");
        assert_eq!(csv_cells(&line), fields);
    }
}
