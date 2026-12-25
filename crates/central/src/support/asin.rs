/// The angles whose sine and whose cosine are `x`, to the bit as fdlibm works them out.
///
/// After `e_asin.c` and `e_acos.c`: Copyright (C) 1993 by Sun Microsystems, Inc. All rights
/// reserved. Permission to use, copy, modify, and distribute this software is freely granted,
/// provided that this notice is preserved.
pub fn asin(x: f64) -> f64 {
    let a = x.abs();
    if x.is_nan() || a > 1.0 {
        return f64::NAN;
    }
    if a == 1.0 {
        return x * FRAC_PI_2 + x * REST;
    }
    if a < 0.5 {
        let small = x.to_bits() >> 32 & 0x7fff_ffff < 0x3e40_0000;
        return if small { x } else { x + x * arc(x * x) };
    }
    let t = (1.0 - a) * 0.5;
    let s = t.sqrt();
    let angle = if a.to_bits() >> 32 >= 0x3fef_3333 {
        FRAC_PI_2 - (2.0 * (s + s * arc(t)) - REST)
    } else {
        let w = f64::from_bits(s.to_bits() >> 32 << 32);
        let c = (t - w * w) / (s + w);
        FRAC_PI_4 - (2.0 * s * arc(t) - (REST - 2.0 * c) - (FRAC_PI_4 - 2.0 * w))
    };
    angle.copysign(x)
}

pub fn acos(x: f64) -> f64 {
    if x.is_nan() || x.abs() > 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        0.0
    } else if x == -1.0 {
        PI
    } else if x.abs() < 0.5 {
        let small = x.to_bits() >> 32 & 0x7fff_ffff <= 0x3c60_0000;
        if small { FRAC_PI_2 } else { FRAC_PI_2 - (x - (REST - x * arc(x * x))) }
    } else if x < 0.0 {
        let z = (1.0 + x) * 0.5;
        let s = z.sqrt();
        PI - 2.0 * (s + (arc(z) * s - REST))
    } else {
        let z = (1.0 - x) * 0.5;
        let s = z.sqrt();
        let w = f64::from_bits(s.to_bits() >> 32 << 32);
        2.0 * (w + (arc(z) * s + (z - w * w) / (s + w)))
    }
}

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// What `FRAC_PI_2` leaves out.
const REST: f64 = 6.123_233_995_736_766e-17;

/// `(asin(x) - x) / x` for `z = x * x`.
fn arc(z: f64) -> f64 {
    let p = 7.915_349_942_898_145e-4 + z * 3.479_331_075_960_212e-5;
    let p = 1.666_666_666_666_666_6e-1
        + z * (-3.255_658_186_224_009e-1
            + z * (2.012_125_321_348_629_3e-1 + z * (-4.005_553_450_067_941e-2 + z * p)));
    let q = 2.020_945_760_233_505_7 + z * (-6.882_839_716_054_533e-1 + z * 7.703_815_055_590_194e-2);
    z * p / (1.0 + z * (-2.403_394_911_734_414 + z * q))
}
