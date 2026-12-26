/// Where `part` last is in the text at `from` or before it, or -1.
pub fn last_index_of_from(text: &str, part: &str, from: i32) -> i32 {
    if from < 0 {
        return -1;
    }
    let mut end = (start_of(text, from as usize) + part.len()).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    position(text, text[..end].rfind(part))
}
