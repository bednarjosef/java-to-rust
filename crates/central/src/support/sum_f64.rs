pub fn sum_f64(numbers: impl Iterator<Item = f64>) -> f64 {
    compensated(numbers).0
}
