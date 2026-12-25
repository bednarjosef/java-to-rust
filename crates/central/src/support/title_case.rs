/// The text with a capital at the start of each word, and small letters after it.
pub fn title_case(text: &str) -> String {
    let mut inside = false;
    let mut out = String::new();
    for c in text.chars() {
        if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
        inside = c.is_alphabetic();
    }
    out
}
