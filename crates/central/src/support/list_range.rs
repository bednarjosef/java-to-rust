/// Fails if a list of this length does not have the places from one to another.
pub fn list_range(from: i32, to: i32, length: usize) -> Result<(), crate::Error> {
    let (kind, message) = if from < 0 {
        (crate::ErrorKind::IndexOutOfBounds, format!("fromIndex = {from}"))
    } else if to > length as i32 {
        (crate::ErrorKind::IndexOutOfBounds, format!("toIndex = {to}"))
    } else if from > to {
        (crate::ErrorKind::IllegalArgument, format!("fromIndex({from}) > toIndex({to})"))
    } else {
        return Ok(());
    };
    Err(crate::Error::new(kind, message))
}
