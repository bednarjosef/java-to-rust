/// The letter's capital, if that is one letter.
#[allow(dead_code)]
pub fn to_upper(c: char) -> char {
    let mut upper = c.to_uppercase();
    if upper.len() == 1 { upper.next().unwrap_or(c) } else { c }
}

#[allow(dead_code)]
pub fn to_lower(c: char) -> char {
    let mut lower = c.to_lowercase();
    if lower.len() == 1 { lower.next().unwrap_or(c) } else { c }
}
