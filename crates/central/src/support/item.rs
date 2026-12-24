/// The element of a list at `index`, or the failure that there is none.
pub fn item<T>(items: &[T], index: usize) -> Result<&T, crate::Error> {
    items.get(index).ok_or_else(|| no_element(crate::ErrorKind::IndexOutOfBounds, index, items.len()))
}
