/// The digits of a number rounded half up at `places` after the first one: `(digits, exponent)`.
/// It rounds the shortest decimal that gives the number back, not the number itself.
fn rounded(size: f64, places: i32) -> (String, i32) {
    let (digits, exponent) = if size == 0.0 { ("0".to_string(), 0) } else { digits(size) };
    let keep = places + 1;
    if keep < 0 {
        return ("0".to_string(), exponent);
    }
    if digits.len() as i32 <= keep {
        return (digits, exponent);
    }
    let up = digits.as_bytes()[keep as usize] >= b'5';
    let mut number: u64 = digits[..keep as usize].parse().unwrap_or(0);
    number += u64::from(up);
    if keep == 0 {
        return (number.to_string(), exponent + i32::from(up));
    }
    let text = number.to_string();
    let longer = text.len() as i32 - keep;
    (text, exponent + longer.max(0))
}

/// Writes the number: `text` with its sign, or what stands for a number without digits.
fn write_number(f: &mut fmt::Formatter, x: f64, text: impl FnOnce(f64) -> String) -> fmt::Result {
    if x.is_finite() {
        return f.pad_integral(x.is_sign_positive(), "", &text(x.abs()));
    }
    let sign = if x < 0.0 { "-" } else if x > 0.0 && f.sign_plus() { "+" } else { "" };
    let name = format!("{sign}{}", if x.is_nan() { "NaN" } else { "Infinity" });
    let width = f.width().unwrap_or(0);
    if f.align() == Some(fmt::Alignment::Left) { write!(f, "{name:<width$}") } else { write!(f, "{name:>width$}") }
}
