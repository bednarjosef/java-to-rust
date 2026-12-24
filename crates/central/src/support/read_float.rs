/// The number that the text writes, with any space around it and `_` between digits.
pub fn read_float(text: &str) -> Option<f64> {
    let text = text.trim();
    let bytes = text.as_bytes();
    let digit = |i: Option<usize>| i.and_then(|i| bytes.get(i)).is_some_and(u8::is_ascii_digit);
    let split = |i: usize| digit(i.checked_sub(1)) && digit(Some(i + 1));
    if !text.match_indices('_').all(|(i, _)| split(i)) {
        return None;
    }
    text.replace('_', "").parse().ok()
}
