/// The unit at `at`, or that there is none.
pub fn unit(text: &str, at: usize) -> Result<char, String> {
    let found = match text.as_bytes().get(..=at) {
        Some(start) if start.is_ascii() => Some(start[at] as char),
        _ => text.encode_utf16().nth(at).map(|unit| to_char(unit as i32)),
    };
    found.ok_or_else(|| no_element(at, text.encode_utf16().count()))
}
