/// The unit at `at`, or the failure that there is none.
pub fn unit(text: &str, at: usize) -> Result<char, crate::Error> {
    let found = match text.as_bytes().get(..=at) {
        Some(start) if start.is_ascii() => Some(start[at] as char),
        _ => text.encode_utf16().nth(at).map(|unit| to_char(unit as i32)),
    };
    let length = || text.encode_utf16().count();
    found.ok_or_else(|| no_element(crate::ErrorKind::StringIndexOutOfBounds, at, length()))
}
