/// The numbers from `from` to `to`, which is not one of them, `by` at a time.
pub fn stepping(from: i64, to: i64, by: i64) -> impl Iterator<Item = i64> {
    assert!(by != 0, "a range with the step 0");
    let inside = move |i: &i64| if by > 0 { *i < to } else { *i > to };
    std::iter::successors(Some(from).filter(inside), move |i| i.checked_add(by).filter(inside))
}
