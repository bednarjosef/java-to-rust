/// The text from one character to another, or to the end, or the failure that it has no such part.
pub fn part(text: &str, from: i32, to: Option<i32>) -> Result<&str, crate::Error> {
    let length = length(text) as i32;
    let to = to.unwrap_or(length);
    if from < 0 || from > to || to > length {
        let message = format!("begin {from}, end {to}, length {length}");
        return Err(crate::Error::new(crate::ErrorKind::StringIndexOutOfBounds, message));
    }
    Ok(substring(text, from as usize, to as usize))
}
