/// The index of what was found in the text, or -1.
pub fn position(text: &str, found: Option<usize>) -> i32 {
    found.map_or(-1, |at| length(&text[..at]) as i32)
}
