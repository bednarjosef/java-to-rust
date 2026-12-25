/// Fails if a text of this length does not have the units from one to another.
pub fn text_range(from: i32, to: i32, length: usize) -> Result<(), crate::Error> {
    if from < 0 || from > to || to as usize > length {
        let message = format!("Range [{from}, {to}) out of bounds for length {length}");
        return Err(crate::Error::new(crate::ErrorKind::StringIndexOutOfBounds, message));
    }
    Ok(())
}
