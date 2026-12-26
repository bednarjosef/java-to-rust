/// Where `part` first is in the text from `from` on, or -1.
pub fn index_of_from(text: &str, part: &str, from: i32) -> i32 {
    let start = start_of(text, from.max(0) as usize).min(text.len());
    position(text, text[start..].find(part).map(|at| start + at))
}
