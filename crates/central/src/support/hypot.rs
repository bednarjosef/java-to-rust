/// The length of the longest side of a right triangle, to the bit as fdlibm works it out.
///
/// After `e_hypot.c`: Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Permission
/// to use, copy, modify, and distribute this software is freely granted, provided that this notice
/// is preserved.
pub fn hypot(x: f64, y: f64) -> f64 {
    let top = |x: f64| x.to_bits() >> 32;
    let cut = |top: u64| f64::from_bits(top << 32);
    let exponent = |x: f64| (x.to_bits() >> 52) as i32 - 1023;
    let (x, y) = (x.abs(), y.abs());
    if x.is_infinite() || y.is_infinite() {
        return f64::INFINITY;
    }
    let (mut a, mut b) = if top(y) > top(x) { (y, x) } else { (x, y) };
    let (mut high, mut low) = (top(a), top(b));
    if high - low > 0x3c00000 || b == 0.0 || a.is_nan() || b.is_nan() {
        return a + b;
    }
    // Where the squares would leave the range, a power of two brings them back.
    let scale = match (exponent(a), exponent(b)) {
        (500.., _) => -600,
        (_, -1023) => 1022,
        (_, ..-500) => 600,
        _ => 0,
    };
    let power = |n: i32| f64::from_bits(((n + 1023) as u64) << 52);
    a *= power(scale);
    b *= power(scale);
    if scale != 1022 {
        (high, low) = (top(a), top(b));
    }
    let w = a - b;
    let w = if w > b {
        let t = cut(high);
        (t * t - (b * -b - (a - t) * (a + t))).sqrt()
    } else {
        let (t, y) = (cut(high + (1 << 20)), cut(low));
        (t * y - (w * -w - (t * (b - y) + (a + a - t) * b))).sqrt()
    };
    w * power(-scale)
}
