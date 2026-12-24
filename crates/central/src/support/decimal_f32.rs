/// The same for a number of 32 bits, which needs fewer digits.
pub fn decimal_f32(x: f32) -> impl fmt::Display {
    fmt::from_fn(move |f| {
        if x == 0.0 || !x.is_finite() {
            return fmt::Display::fmt(&decimal(x as f64), f);
        }
        let sign = if x < 0.0 { "-" } else { "" };
        f.pad(&format!("{sign}{}", layout(digits(x.abs()))))
    })
}
