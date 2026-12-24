/// A text that can be missing, as the program shows it.
pub fn or_none<T: Display>(value: Option<T>) -> String {
    value.map_or_else(|| "None".to_string(), |it| it.to_string())
}
