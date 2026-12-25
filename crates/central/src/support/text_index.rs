/// Fails if a text of this length has no unit at `at`.
pub fn text_index(at: i32, length: usize) -> Result<(), crate::Error> {
    if at < 0 || at as usize >= length {
        return Err(no_element(crate::ErrorKind::StringIndexOutOfBounds, at as usize, length));
    }
    Ok(())
}
