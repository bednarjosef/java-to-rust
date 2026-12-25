/// The character at `at`, or the failure that there is none.
pub fn unit(text: &str, at: usize) -> Result<char, crate::Error> {
    let length = || text.chars().count();
    text.chars().nth(at).ok_or_else(|| no_element(crate::ErrorKind::StringIndexOutOfBounds, at, length()))
}
