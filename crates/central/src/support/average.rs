/// The mean of the numbers, if there are any.
pub fn average(numbers: impl Iterator<Item = i64>) -> Option<f64> {
    let (sum, n) = numbers.fold((0i64, 0), |(sum, n), x| (sum.wrapping_add(x), n + 1));
    (n > 0).then(|| sum as f64 / n as f64)
}
