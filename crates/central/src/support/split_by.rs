/// The parts of the text between what the pattern matches, without empty ones at the end.
pub fn split_by<'a>(pattern: &regex::Regex, text: &'a str) -> Vec<&'a str> {
    let mut parts: Vec<&str> = pattern.split(text).collect();
    if parts.len() > 1 {
        let full = parts.iter().rposition(|part| !part.is_empty());
        parts.truncate(full.map_or(0, |last| last + 1));
    }
    parts
}
