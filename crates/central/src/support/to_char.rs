/// The character with this number.
pub fn to_char(n: i32) -> char {
    char::from_u32(n as u16 as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
}
