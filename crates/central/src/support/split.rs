/// The parts of the text between the separators.
pub fn split<'a>(text: &'a str, separator: &str) -> Vec<&'a str> {
    without_empty_ends(text.split(separator))
}
