/// The cube root, to the bit as fdlibm works it out.
///
/// After `s_cbrt.c`: Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Permission
/// to use, copy, modify, and distribute this software is freely granted, provided that this notice
/// is preserved.
pub fn cbrt(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let a = x.abs();
    // The exponent divided by three is right to 5 bits.
    let mut t = if a < f64::MIN_POSITIVE {
        let t = f64::from_bits(0x4350_0000 << 32) * a;
        f64::from_bits(((t.to_bits() >> 32) / 3 + 696_219_795) << 32 | t.to_bits() & 0xffff_ffff)
    } else {
        f64::from_bits(((a.to_bits() >> 32) / 3 + 715_094_163) << 32)
    };
    // To 23 bits, by a quotient of polynomials.
    let s = 5.428_571_428_571_428e-1 + t * t / a * t;
    t *= 3.571_428_571_428_571_5e-1
        + 1.607_142_857_142_857_2 / (s + 1.414_285_714_285_714_4 + -7.053_061_224_489_796e-1 / s);
    // Cut to 20 bits and rounded up, one step of Newton's method gives the rest.
    t = f64::from_bits(((t.to_bits() >> 32) + 1) << 32);
    let r = a / (t * t);
    t += t * ((r - t) / (t + t + r));
    t.copysign(x)
}
