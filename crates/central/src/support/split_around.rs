/// The parts of the text between the separators, without the spaces around those.
pub fn split_around<'a>(text: &'a str, separator: &str) -> Vec<&'a str> {
    let last = text.matches(separator).count();
    let parts = text.split(separator).enumerate().map(|(i, part)| {
        let part = if i > 0 { part.trim_start() } else { part };
        if i < last { part.trim_end() } else { part }
    });
    without_empty_ends(parts)
}
