/// The element at `index`, or that there is none.
pub fn at<T>(items: &[T], index: usize) -> Result<&T, String> {
    items.get(index).ok_or_else(|| no_element(index, items.len()))
}
