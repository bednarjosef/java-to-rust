/// The text from one character to another, or to the end, or the failure that it has no such part.
pub fn part(text: &str, from: i32, to: Option<i32>) -> Result<&str, crate::Error> {
    let length = length(text);
    let to = to.unwrap_or(length as i32);
    text_range(from, to, length)?;
    Ok(substring(text, from as usize, to as usize))
}
