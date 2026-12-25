/// The quotient, rounded down.
pub fn floor_div<T: Copy + Into<i64> + TryFrom<i64>>(a: T, b: T) -> T {
    let (x, y): (i64, i64) = (a.into(), b.into());
    let down = x.wrapping_rem(y) != 0 && (x < 0) != (y < 0);
    // Only the least number divided by -1 is out of range, and wraps around to itself.
    T::try_from(x.wrapping_div(y) - i64::from(down)).unwrap_or(a)
}
