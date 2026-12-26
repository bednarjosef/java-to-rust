/// Where in the text the character `at` starts; a place beyond the end stays beyond it.
pub fn start_of(text: &str, at: usize) -> usize {
    text.char_indices().map(|(i, _)| i).chain([text.len()]).nth(at).unwrap_or(text.len() + 1)
}
