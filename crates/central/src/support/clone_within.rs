/// Copies `n` elements from one place in the list to another, as if by way of a list between.
pub fn clone_within<T: Clone>(items: &mut [T], from: usize, to: usize, n: usize) {
    let part = items[from..from + n].to_vec();
    items[to..to + n].clone_from_slice(&part);
}
