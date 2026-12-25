/// The text with zeros between its sign and the rest, `width` characters in all.
pub fn zero_filled(text: &str, width: usize) -> String {
    let digits = text.trim_start_matches(['+', '-']);
    let sign = &text[..text.len() - digits.len()];
    format!("{sign}{digits:0>width$}", width = width.saturating_sub(sign.len()))
}
