/// The sum, with what each addition loses kept apart and added at the end.
pub fn sum_exactly(numbers: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut lost) = (0.0_f64, 0.0);
    for x in numbers {
        let more = sum + x;
        lost += if sum.abs() >= x.abs() { (sum - more) + x } else { (x - more) + sum };
        sum = more;
    }
    if lost.is_finite() { sum + lost } else { sum }
}
