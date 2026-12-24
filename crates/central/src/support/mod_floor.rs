/// The rest of a division that is rounded down: it has the sign of `b`.
pub fn mod_floor(a: i64, b: i64) -> i64 {
    let rest = a.wrapping_rem(b);
    if rest != 0 && (rest < 0) != (b < 0) { rest + b } else { rest }
}
