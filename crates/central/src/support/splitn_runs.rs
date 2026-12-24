/// At most `n` parts of the text, between runs of characters that separate; the last has the rest.
pub fn splitn_runs(text: &str, n: usize, separates: impl Fn(char) -> bool) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while parts.len() + 1 < n
        && let Some(at) = rest.find(&separates)
    {
        parts.push(&rest[..at]);
        rest = rest[at..].trim_start_matches(&separates);
    }
    parts.push(rest);
    parts
}
