/// What an index that is out of bounds is told.
fn no_element(kind: crate::ErrorKind, index: usize, length: usize) -> crate::Error {
    crate::Error::new(kind, format!("Index {} out of bounds for length {length}", index as i32))
}
