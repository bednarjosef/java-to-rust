/// The text with zeros between its sign and the rest, `width` characters in all.
pub fn zero_filled(text: &str, width: i64) -> String {
    let (sign, digits) = if text.starts_with(['+', '-']) { text.split_at(1) } else { ("", text) };
    let zeros = (width - text.chars().count() as i64).max(0) as usize;
    format!("{sign}{}{digits}", "0".repeat(zeros))
}
