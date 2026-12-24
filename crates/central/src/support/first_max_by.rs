/// The greatest item; of several, the first.
pub fn first_max_by<T>(items: impl Iterator<Item = T>, mut compare: impl FnMut(&T, &T) -> std::cmp::Ordering) -> Option<T> {
    items.reduce(|a, b| if compare(&b, &a).is_gt() { b } else { a })
}
