/// The parts of the text between the separators, without the spaces around those.
pub fn split_around<'a>(text: &'a str, separator: &str) -> Vec<&'a str> {
    let space = |c: char| matches!(c, ' ' | '\t'..='\r');
    let last = text.matches(separator).count();
    let parts = text.split(separator).enumerate().map(|(i, part)| {
        let part = if i > 0 { part.trim_start_matches(space) } else { part };
        if i < last { part.trim_end_matches(space) } else { part }
    });
    without_empty_ends(parts)
}
