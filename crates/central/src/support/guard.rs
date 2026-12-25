/// Runs `f`, and gives a panic in it as an error: one that carries an error, or one of Rust's own
/// that begins with one of the `starts`, each of which has its error.
pub fn guard<T>(
    starts: &[&str],
    errors: &[fn(String) -> crate::Error],
    f: impl FnOnce() -> Result<T, crate::Error>,
) -> Result<T, crate::Error> {
    let payload = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => return result,
        Err(payload) => payload,
    };
    let payload = match payload.downcast::<crate::Error>() {
        Ok(error) => return Err(*error),
        Err(payload) => payload,
    };
    let text = match payload.downcast_ref::<String>() {
        Some(text) => text.as_str(),
        None => payload.downcast_ref::<&str>().copied().unwrap_or_default(),
    };
    let Some((start, error)) = starts.iter().zip(errors).find(|(start, _)| text.starts_with(**start)) else {
        std::panic::resume_unwind(payload)
    };
    let numbers: Vec<&str> = text.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).collect();
    Err(error(match numbers[..] {
        [length, index] if start.starts_with("index") => {
            let index = index.parse::<u64>().unwrap_or(u64::MAX) as i32;
            format!("Index {index} out of bounds for length {length}")
        }
        _ if start.starts_with("attempt") => "/ by zero".to_string(),
        _ => text.to_string(),
    }))
}
