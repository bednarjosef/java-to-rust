/// The text from one unit to another.
pub fn substring(text: &str, from: usize, to: usize) -> &str {
    &text[offset(text, from)..offset(text, to)]
}
