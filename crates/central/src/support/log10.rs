/// The logarithm to base 10, rounded once from about 100 bits, which is what Java gives.
pub fn log10(x: f64) -> f64 {
    if x == 1.0 || x.is_nan() || x <= 0.0 || x.is_infinite() {
        return x.log10();
    }
    // x = m * 2^e, with m near 1.
    let whole = if x < f64::MIN_POSITIVE { x * (1u64 << 54) as f64 } else { x };
    let mut e = (whole.to_bits() >> 52) as f64 - if x < f64::MIN_POSITIVE { 1077.0 } else { 1023.0 };
    let mut m = f64::from_bits(whole.to_bits() & (1 << 52) - 1 | 1023 << 52);
    if m > std::f64::consts::SQRT_2 {
        m /= 2.0;
        e += 1.0;
    }
    // ln(m) = 2 (s + s^3/3 + s^5/5 + ..) for s = (m - 1) / (m + 1).
    let s = div((m - 1.0, 0.0), sum(2.0, m - 1.0));
    let square = mul(s, s);
    let series = (0..23).rev().fold((0.0, 0.0), |series, k| {
        add(mul(series, square), div((1.0, 0.0), ((2 * k + 1) as f64, 0.0)))
    });
    let ln_m = mul(mul(s, series), (2.0, 0.0));
    let ln_2 = (std::f64::consts::LN_2, 2.319_046_813_846_299_6e-17);
    let per_ln_10 = (std::f64::consts::LOG10_E, 1.098_319_650_216_765e-17);
    let (high, low) = mul(add(mul(ln_2, (e, 0.0)), ln_m), per_ln_10);
    high + low
}

/// A number in two parts: their sum, without rounding.
type Double = (f64, f64);

fn sum(a: f64, b: f64) -> Double {
    let s = a + b;
    let v = s - a;
    (s, (a - (s - v)) + (b - v))
}

fn add(a: Double, b: Double) -> Double {
    let (s, e) = sum(a.0, b.0);
    let (t, f) = sum(a.1, b.1);
    let (s, e) = sum(s, e + t);
    sum(s, e + f)
}

fn mul(a: Double, b: Double) -> Double {
    let p = a.0 * b.0;
    sum(p, a.0.mul_add(b.0, -p) + (a.0 * b.1 + a.1 * b.0))
}

fn div(a: Double, b: Double) -> Double {
    let q = a.0 / b.0;
    let r = add(a, mul(b, (-q, 0.0)));
    let q2 = r.0 / b.0;
    let r = add(r, mul(b, (-q2, 0.0)));
    add(sum(q, q2), (r.0 / b.0, 0.0))
}
