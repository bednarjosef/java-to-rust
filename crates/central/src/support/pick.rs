/// The item at `i`, counted from the end if it is below 0.
pub fn pick<T>(items: &[T], i: i64) -> &T {
    &items[place(i, items.len())]
}
