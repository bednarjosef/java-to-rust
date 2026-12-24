/// The mean of the numbers, if there are any.
pub fn average_f64(numbers: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = compensated(numbers);
    (n > 0).then(|| sum / n as f64)
}
