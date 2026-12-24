/// `base` to the power `exponent`, modulo `n`.
pub fn power_mod(base: i64, exponent: i64, n: i64) -> i64 {
    assert!(exponent >= 0 && n != 0, "a power below 0, or modulo 0");
    let wide = i128::from(n);
    let (mut out, mut base, mut left) = (1 % wide, i128::from(base).rem_euclid(wide.abs()), exponent);
    while left > 0 {
        if left & 1 == 1 {
            out = out * base % wide;
        }
        base = base * base % wide;
        left >>= 1;
    }
    let out = out.rem_euclid(wide.abs());
    (if n < 0 && out != 0 { out + wide } else { out }) as i64
}
