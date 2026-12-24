/// The closest whole number; of two, the greater.
pub fn round_f32(x: f32) -> i32 {
    let below = x.floor();
    (if x - below >= 0.5 { below + 1.0 } else { below }) as i32
}
