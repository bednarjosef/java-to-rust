/// The parts of the text between what the pattern matches, without empty ones at the end, and without
/// one before a match of nothing at the start.
pub fn split_by<'a>(pattern: &fancy_regex::Regex, text: &'a str) -> Vec<&'a str> {
    let mut parts: Vec<&str> = pattern.split(text).flatten().collect();
    if parts.len() > 1 {
        let full = parts.iter().rposition(|part| !part.is_empty());
        parts.truncate(full.map_or(0, |last| last + 1));
        if pattern.find(text).is_ok_and(|first| first.is_some_and(|m| m.end() == 0)) {
            parts.remove(0);
        }
    }
    parts
}
