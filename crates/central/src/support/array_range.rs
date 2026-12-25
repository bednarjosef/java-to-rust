/// Fails if an array of this length does not have the places from one to another.
pub fn array_range(from: i32, to: i32, length: usize) -> Result<(), crate::Error> {
    let (kind, message) = if from > to {
        (crate::ErrorKind::IllegalArgument, format!("fromIndex({from}) > toIndex({to})"))
    } else if from < 0 || to as usize > length {
        let wrong = if from < 0 { from } else { to };
        (crate::ErrorKind::ArrayIndexOutOfBounds, format!("Array index out of range: {wrong}"))
    } else {
        return Ok(());
    };
    Err(crate::Error::new(kind, message))
}
