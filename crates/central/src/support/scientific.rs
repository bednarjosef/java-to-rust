/// A number as `1.234560e+01`.
pub fn scientific(x: f64, places: usize) -> impl fmt::Display {
    let text = move |size| {
        let (digits, exponent) = rounded(size, places as i32);
        let part = format!("{:0<places$}", &digits[1..(places + 1).min(digits.len())]);
        let point = if places > 0 { "." } else { "" };
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}{point}{part}e{sign}{:02}", &digits[..1], exponent.abs())
    };
    fmt::from_fn(move |f| write_number(f, x, text))
}
