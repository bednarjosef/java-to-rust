/// What an index that is out of bounds is told.
pub fn no_element(index: usize, length: usize) -> String {
    format!("Index {} out of bounds for length {length}", index as i32)
}
