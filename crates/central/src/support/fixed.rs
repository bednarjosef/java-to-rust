/// A number with `places` digits after its point, rounded half up.
pub fn fixed(x: f64, places: usize) -> impl fmt::Display {
    fmt::from_fn(move |f| f.pad_integral(x.is_sign_positive() || x.is_nan(), "", &fixed_text(x, places)))
}

fn fixed_text(x: f64, places: usize) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return "Infinity".to_string();
    }
    let size = x.abs();
    let exponent = if size == 0.0 { 0 } else { digits(size).1 };
    let (digits, exponent) = rounded(size, exponent + places as i32);
    let mut whole = String::new();
    let mut part = String::new();
    for place in (-(places as i32)..=exponent.max(0)).rev() {
        let at = exponent - place;
        let digit = if at >= 0 { digits.as_bytes().get(at as usize).map_or('0', |d| *d as char) } else { '0' };
        if place >= 0 { whole.push(digit) } else { part.push(digit) }
    }
    if places == 0 { whole } else { format!("{whole}.{part}") }
}
