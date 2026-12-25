/// The element at `index`, to change it, or that there is none.
pub fn at_mut<T>(items: &mut [T], index: usize) -> Result<&mut T, String> {
    let length = items.len();
    items.get_mut(index).ok_or_else(|| no_element(index, length))
}
