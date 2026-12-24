/// The unit at `at`.
pub fn char_at(text: &str, at: usize) -> char {
    match text.as_bytes().get(..=at) {
        Some(start) if start.is_ascii() => start[at] as char,
        _ => to_char(text.encode_utf16().nth(at).expect("an index into the text") as i32),
    }
}
