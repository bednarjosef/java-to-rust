/// The digits of a number in a base of up to 36.
pub fn to_radix(n: i64, radix: u32) -> String {
    let mut digits = Vec::new();
    let mut rest = n.unsigned_abs();
    while rest > 0 || digits.is_empty() {
        digits.extend(char::from_digit((rest % radix as u64) as u32, radix));
        rest /= radix as u64;
    }
    if n < 0 {
        digits.push('-');
    }
    digits.iter().rev().collect()
}
