/// The quotient, rounded down.
pub fn floor_div<T: Copy + Into<i64> + TryFrom<i64>>(a: T, b: T) -> T {
    let (a, b): (i64, i64) = (a.into(), b.into());
    let q = a.wrapping_div(b);
    let q = if a.wrapping_rem(b) != 0 && (a < 0) != (b < 0) { q - 1 } else { q };
    T::try_from(q).unwrap_or_else(|_| panic!("a quotient out of range"))
}
