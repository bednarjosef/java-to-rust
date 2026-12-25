/// The quotient, rounded down.
pub fn div_floor_f64(a: f64, b: f64) -> f64 {
    let b = nonzero_f64(b);
    let rest = a % b;
    let whole = (a - rest) / b;
    let whole = if rest != 0.0 && (rest < 0.0) != (b < 0.0) { whole - 1.0 } else { whole };
    if whole == 0.0 {
        return 0.0_f64.copysign(a / b);
    }
    if whole - whole.floor() > 0.5 { whole.floor() + 1.0 } else { whole.floor() }
}
