/// The text from one character to another, or to its end where `to` is `usize::MAX`.
pub fn substring(text: &str, from: usize, to: usize) -> &str {
    let end = if to == usize::MAX { text.len() } else { offset(text, to) };
    &text[offset(text, from)..end]
}
