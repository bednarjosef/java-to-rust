/// `a / b` as a number with a fraction. Numbers past 2^53 would be rounded before they are divided.
pub fn quotient(a: i64, b: i64) -> f64 {
    assert!(b != 0, "division by zero");
    assert!(a.unsigned_abs().max(b.unsigned_abs()) <= 1 << 53, "a quotient of numbers past 2^53");
    a as f64 / b as f64
}
