/// Texts of their own from parts of another.
pub fn strings(parts: Vec<&str>) -> Vec<String> {
    parts.into_iter().map(String::from).collect()
}
