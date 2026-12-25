/// The characters from `from` to `to`, as far as there are any.
pub fn letters(text: &str, from: i64, to: i64) -> &str {
    let part = span(from, to, text.chars().count());
    let place = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    &text[place(part.start)..place(part.end)]
}
