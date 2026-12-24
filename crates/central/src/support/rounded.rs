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
