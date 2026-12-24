/// The items in the order that `compare` gives them; equal ones stay in the order they came in.
pub fn sorted_by<T>(items: impl Iterator<Item = T>, compare: impl FnMut(&T, &T) -> std::cmp::Ordering) -> Vec<T> {
    let mut items: Vec<T> = items.collect();
    items.sort_by(compare);
    items
}
