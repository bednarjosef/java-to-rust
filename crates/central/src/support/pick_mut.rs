/// The item at `i`, counted from the end if it is below 0, to change it.
pub fn pick_mut<T>(items: &mut [T], i: i64) -> &mut T {
    let i = place(i, items.len());
    &mut items[i]
}
