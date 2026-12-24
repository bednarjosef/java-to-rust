/// The elements in the range, with `empty` ones past the end.
pub fn copy_range<T: Clone>(items: &[T], from: usize, to: usize, empty: T) -> Vec<T> {
    let mut part = items[from..to.min(items.len())].to_vec();
    part.resize(to - from, empty);
    part
}
