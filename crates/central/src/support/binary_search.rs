/// Where the element is, or `-1 - i` if it is absent and belongs at `i`.
pub fn binary_search<T>(list: &[T], order: impl Fn(&T) -> Ordering) -> i32 {
    let (mut low, mut high) = (0, list.len());
    while low < high {
        let middle = (low + high - 1) / 2;
        match order(&list[middle]) {
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
            Ordering::Equal => return middle as i32,
        }
    }
    -1 - low as i32
}
