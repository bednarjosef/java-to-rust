/// The element at `index`, to change it, or the failure that there is none.
pub fn at_mut<T>(items: &mut [T], index: usize) -> Result<&mut T, crate::Error> {
    let length = items.len();
    items.get_mut(index).ok_or_else(|| no_element(crate::ErrorKind::ArrayIndexOutOfBounds, index, length))
}
