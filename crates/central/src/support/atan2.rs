/// The angle of the point (x, y), to the bit as fdlibm works it out.
///
/// After `e_atan2.c`: Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Permission
/// to use, copy, modify, and distribute this software is freely granted, provided that this notice
/// is preserved.
pub fn atan2(y: f64, x: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    const PI_REST: f64 = 1.224_646_799_147_353_2e-16;
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let exponent = |x: f64| ((x.to_bits() >> 32) as i32 & 0x7fff_ffff) as i64;
    let far = (exponent(y) - exponent(x)) >> 20;
    let left = x.is_sign_negative();
    let angle = if y == 0.0 {
        return if left { PI.copysign(y) } else { y };
    } else if x.is_infinite() && y.is_infinite() {
        return if left { 3.0 * FRAC_PI_4 } else { FRAC_PI_4 }.copysign(y);
    } else if x.is_infinite() {
        return if left { PI } else { 0.0 }.copysign(y);
    } else if x == 0.0 || y.is_infinite() {
        return FRAC_PI_2.copysign(y);
    } else if x == 1.0 {
        return atan(y);
    } else if far > 60 {
        FRAC_PI_2 + 0.5 * PI_REST
    } else if left && far < -60 {
        0.0
    } else {
        atan((y / x).abs())
    };
    if left { PI - (angle - PI_REST) } else { angle }.copysign(y)
}
