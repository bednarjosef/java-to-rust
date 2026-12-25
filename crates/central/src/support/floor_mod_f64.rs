/// What is left of the division rounded down: it has the sign of `b`.
pub fn floor_mod_f64(a: f64, b: f64) -> f64 {
    let rest = a % b;
    if rest != 0.0 && (rest < 0.0) != (b < 0.0) { rest + b } else { rest }
}
