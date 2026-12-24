/// `x` to the power `y`, where that is a number.
pub fn power_f64(x: f64, y: f64) -> f64 {
    // The compiler would put `x * x` in the place of a square, which rounds in another way.
    let power = x.powf(std::hint::black_box(y));
    let known = !x.is_finite() || !y.is_finite() || power.is_finite();
    assert!(known, "a power of a number that is not one, or that is too large");
    power
}
