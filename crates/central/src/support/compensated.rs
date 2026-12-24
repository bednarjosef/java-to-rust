/// The sum of the numbers, with what rounding loses added back, and how many there are.
fn compensated(numbers: impl Iterator<Item = f64>) -> (f64, usize) {
    let (mut sum, mut lost, mut simple, mut n) = (0.0f64, 0.0, 0.0f64, 0);
    for x in numbers {
        let y = x - lost;
        let next = sum + y;
        lost = (next - sum) - y;
        sum = next;
        simple += x;
        n += 1;
    }
    let total = sum - lost;
    (if total.is_nan() && simple.is_infinite() { simple } else { total }, n)
}
