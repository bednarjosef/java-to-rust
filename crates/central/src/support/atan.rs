/// The angle whose tangent is `x`, to the bit as fdlibm works it out.
///
/// After `s_atan.c`: Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Permission
/// to use, copy, modify, and distribute this software is freely granted, provided that this notice
/// is preserved.
pub fn atan(x: f64) -> f64 {
    const SERIES: [f64; 11] = [
        3.333_333_333_333_293e-1,
        -1.999_999_999_987_648_3e-1,
        1.428_571_427_250_346_6e-1,
        -1.111_111_040_546_235_6e-1,
        9.090_887_133_436_507e-2,
        -7.691_876_205_044_83e-2,
        6.661_073_137_387_531e-2,
        -5.833_570_133_790_573_5e-2,
        4.976_877_994_615_932_4e-2,
        -3.653_157_274_421_691_6e-2,
        1.628_582_011_536_578_2e-2,
    ];
    let top = (x.to_bits() >> 32) as u32 & 0x7fff_ffff;
    let a = x.abs();
    if x.is_nan() || top < 0x3e20_0000 {
        return x;
    }
    // The angle of a point near `x`, in two parts, and what is left of the way from there.
    let (high, low, x1) = match top {
        0x4410_0000.. => return std::f64::consts::FRAC_PI_2.copysign(x),
        0x4003_8000.. => (std::f64::consts::FRAC_PI_2, 6.123_233_995_736_766e-17, -1.0 / a),
        0x3ff3_0000.. => (9.827_937_232_473_29e-1, 1.390_331_103_123_099_8e-17, (a - 1.5) / (1.0 + 1.5 * a)),
        0x3fe6_0000.. => (std::f64::consts::FRAC_PI_4, 3.061_616_997_868_383e-17, (a - 1.0) / (a + 1.0)),
        0x3fdc_0000.. => (4.636_476_090_008_061e-1, 2.269_877_745_296_168_7e-17, (2.0 * a - 1.0) / (2.0 + a)),
        _ => (0.0, 0.0, x),
    };
    let z = x1 * x1;
    let w = z * z;
    let sum = |from: usize| SERIES[from..].iter().step_by(2).rev().fold(0.0, |sum, c| c + w * sum);
    let rest = x1 * (z * sum(0) + w * sum(1));
    if high == 0.0 { x - rest } else { (high - (rest - low - x1)).copysign(x) }
}
