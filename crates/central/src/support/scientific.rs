/// A number as `1.234560e+01`.
pub fn scientific(x: f64, places: usize) -> impl fmt::Display {
    fmt::from_fn(move |f| {
        let (digits, exponent) = rounded(x.abs(), places as i32);
        let part = format!("{:0<places$}", &digits[1..(places + 1).min(digits.len())]);
        let point = if places > 0 { "." } else { "" };
        let sign = if exponent < 0 { '-' } else { '+' };
        f.pad_integral(x.is_sign_positive(), "", &format!("{}{point}{part}e{sign}{:02}", &digits[..1], exponent.abs()))
    })
}
