/// The parts of a text between runs of characters that separate: an empty one first if the text starts
/// with such a run, and none at the end.
pub fn split_runs(text: &str, separates: impl Fn(char) -> bool) -> impl Iterator<Item = &str> {
    let ended = text.trim_end_matches(&separates);
    let mut rest = (text.is_empty() || !ended.is_empty()).then_some(ended);
    std::iter::from_fn(move || {
        let part = rest?;
        let at = part.find(&separates);
        rest = at.map(|at| part[at..].trim_start_matches(&separates));
        Some(at.map_or(part, |at| &part[..at]))
    })
}
