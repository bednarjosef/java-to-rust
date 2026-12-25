/// The character with this number. Half of one outside the first 65,536 is no character here.
pub fn to_char(n: i32) -> char {
    char::from_u32(n as u16 as u32).expect("half of a character outside the first 65,536")
}
