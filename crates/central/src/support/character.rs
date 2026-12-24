/// The character with the number `code`.
pub fn char_of(code: i64) -> char {
    u32::try_from(code).ok().and_then(char::from_u32).expect("no character has this number")
}
