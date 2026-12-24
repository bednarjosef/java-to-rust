/// The closest whole number; of two, the greater.
pub fn round(x: f64) -> i64 {
    let below = x.floor();
    (if x - below >= 0.5 { below + 1.0 } else { below }) as i64
}
