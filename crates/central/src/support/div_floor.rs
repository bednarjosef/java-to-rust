/// The quotient, rounded down.
pub fn div_floor(a: i64, b: i64) -> i64 {
    if a % b != 0 && (a < 0) != (b < 0) { a / b - 1 } else { a / b }
}
