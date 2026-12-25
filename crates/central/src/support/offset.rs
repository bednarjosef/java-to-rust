/// Where in the text the unit `at` starts; a place beyond the end stays beyond it.
fn offset(text: &str, at: usize) -> usize {
    if text.is_ascii() {
        return at;
    }
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= at {
            return i;
        }
        units += c.len_utf16();
    }
    text.len() + (at - units)
}
