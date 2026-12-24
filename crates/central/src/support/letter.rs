/// The character at `i`, counted from the end if it is below 0.
pub fn letter(text: &str, i: i64) -> Option<char> {
    if i < 0 { text.chars().nth_back((-1 - i) as usize) } else { text.chars().nth(i as usize) }
}
