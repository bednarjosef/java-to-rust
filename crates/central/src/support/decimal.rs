/// A number as the program's first language writes it: `3.0`, `0.1`, `1.0E10`.
pub fn decimal(x: f64) -> impl fmt::Display {
    fmt::from_fn(move |f| {
        let sign = if x.is_sign_negative() && !x.is_nan() { "-" } else { "" };
        let size = x.abs();
        let text = if size < 1e7 && size.fract() == 0.0 {
            format!("{sign}{}.0", size as u32)
        } else if x.is_nan() {
            "NaN".to_string()
        } else if x.is_infinite() {
            format!("{sign}Infinity")
        } else {
            format!("{sign}{}", layout(digits(size)))
        };
        f.pad(&text)
    })
}
