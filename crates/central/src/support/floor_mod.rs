/// What is left of the division rounded down: it has the sign of `b`.
pub fn floor_mod<T: Copy + Into<i64> + TryFrom<i64>>(a: T, b: T) -> T {
    let (a, b): (i64, i64) = (a.into(), b.into());
    let r = a.wrapping_rem(b);
    T::try_from(if r != 0 && (r < 0) != (b < 0) { r + b } else { r }).unwrap_or_else(|_| panic!("a remainder out of range"))
}
