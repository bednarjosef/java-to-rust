impl Random {
    /// From the normal distribution around 0: they are made in pairs, by the polar method.
    pub fn gaussian(&mut self) -> f64 {
        if let Some(value) = self.gaussian.take() {
            return value;
        }
        loop {
            let (a, b) = (2.0 * self.next_f64() - 1.0, 2.0 * self.next_f64() - 1.0);
            let s = a * a + b * b;
            if s < 1.0 && s != 0.0 {
                let scale = (-2.0 * log(s) / s).sqrt();
                self.gaussian = Some(b * scale);
                return a * scale;
            }
        }
    }
}

/// The natural logarithm of a positive number, to the last bit as fdlibm 5.3 computes it, by which
/// the generator is defined.
///
/// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Developed at SunSoft, a Sun
/// Microsystems, Inc. business. Permission to use, copy, modify, and distribute this software is
/// freely granted, provided that this notice is preserved.
#[allow(clippy::excessive_precision)]
fn log(x: f64) -> f64 {
    // x = 2^k * (1 + f)
    let high = (x.to_bits() >> 32) as i32;
    let part = high & 0xf_ffff;
    let carry = (part + 0x9_5f64) & 0x10_0000;
    let k = ((high >> 20) - 1023 + (carry >> 20)) as f64;
    let one = ((part | carry ^ 0x3ff0_0000) as u64) << 32 | x.to_bits() & 0xffff_ffff;
    let f = f64::from_bits(one) - 1.0;
    let (whole, rest) = (k * 6.93147180369123816490e-01, k * 1.90821492927058770002e-10);
    if (part + 2) & 0xf_ffff < 3 {
        let r = f * f * (0.5 - 0.33333333333333333 * f);
        return whole - ((r - rest) - f);
    }
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let even = w * (3.999999999940941908e-01 + w * (2.222219843214978396e-01 + w * 1.531383769920937332e-01));
    let odd = w * (2.857142874366239149e-01 + w * (1.818357216161805012e-01 + w * 1.479819860511658591e-01));
    let r = z * (6.666666666666735130e-01 + odd) + even;
    if (part - 0x6_147a) | (0x6_b851 - part) > 0 {
        let half = 0.5 * f * f;
        whole - ((half - (s * (half + r) + rest)) - f)
    } else {
        whole - ((s * (f - r) - rest) - f)
    }
}
