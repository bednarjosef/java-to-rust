/// The letter's capital, if that is one letter.
#[allow(dead_code)]
pub fn to_upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    match c {
        // Greek letters with an iota below: the capital has it beside.
        '\u{1f80}'..='\u{1faf}' => char::from_u32(c as u32 | 8).unwrap_or(c),
        'ᾳ' | 'ῃ' | 'ῳ' => char::from_u32(c as u32 + 9).unwrap_or(c),
        _ if upper.len() == 1 => upper.next().unwrap_or(c),
        _ => c,
    }
}

#[allow(dead_code)]
pub fn to_lower(c: char) -> char {
    // Only `İ` has more than one: an `i`, and a dot on it.
    c.to_lowercase().next().unwrap_or(c)
}
