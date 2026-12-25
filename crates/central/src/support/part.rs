/// The text from one unit to another, or to the end, or that it has no such part.
pub fn part(text: &str, from: i32, to: Option<i32>) -> Result<&str, String> {
    let length = length(text);
    let to = to.unwrap_or(length as i32);
    if from < 0 || from > to || to as usize > length {
        return Err(format!("Range [{from}, {to}) out of bounds for length {length}"));
    }
    Ok(substring(text, from as usize, to as usize))
}
