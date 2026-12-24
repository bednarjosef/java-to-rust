/// The whole number that the text writes, with any space around it and `_` between digits.
pub fn read_int(text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if !digits.split('_').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(text.replace('_', "").parse().expect("a whole number past 64 bits"))
}
