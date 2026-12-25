/// The element at `index`, or the failure that there is none.
pub fn at<T>(items: &[T], index: usize) -> Result<&T, crate::Error> {
    items.get(index).ok_or_else(|| no_element(crate::ErrorKind::ArrayIndexOutOfBounds, index, items.len()))
}
