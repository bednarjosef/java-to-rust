/// The parts of the text between characters that separate, or between runs of them.
pub fn split_runs(text: &str, separates: impl Fn(char) -> bool, runs: bool) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if separates(c) {
            parts.push(&text[start..i]);
            while runs && chars.next_if(|(_, c)| separates(*c)).is_some() {}
            start = chars.peek().map_or(text.len(), |(i, _)| *i);
        }
    }
    parts.push(&text[start..]);
    without_empty_ends(parts.into_iter())
}
