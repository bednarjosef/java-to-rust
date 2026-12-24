/// The text in the middle of `width` characters.
pub fn centered(text: &str, width: i64, fill: char) -> String {
    let more = (width - text.chars().count() as i64).max(0);
    let left = more / 2 + (more & width & 1);
    let side = |n: i64| std::iter::repeat_n(fill, n as usize).collect::<String>();
    format!("{}{text}{}", side(left), side(more - left))
}
