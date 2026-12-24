/// A divisor, which cannot be 0.
pub fn nonzero(x: f64) -> f64 {
    assert!(x != 0.0, "float division by zero");
    x
}
