/// The rest of a division that is rounded down: it has the sign of `b`.
pub fn mod_floor_f64(a: f64, b: f64) -> f64 {
    let rest = a % nonzero_f64(b);
    if rest == 0.0 {
        0.0_f64.copysign(b)
    } else if (rest < 0.0) != (b < 0.0) {
        rest + b
    } else {
        rest
    }
}
