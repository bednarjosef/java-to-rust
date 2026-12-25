/// Runs `f`, and gives a panic in it as an error: one that carries an error, or one of Rust's own
/// that begins with one of these texts.
pub fn guard<T>(
    kinds: &[(&str, crate::ErrorKind)],
    f: impl FnOnce() -> Result<T, crate::Error>,
) -> Result<T, crate::Error> {
    GUARDED.set(GUARDED.get() + 1);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    GUARDED.set(GUARDED.get() - 1);
    let payload = match result {
        Ok(result) => return result,
        Err(payload) => payload,
    };
    let payload = match payload.downcast::<crate::Error>() {
        Ok(error) => return Err(*error),
        Err(payload) => payload,
    };
    let text = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or(payload.downcast_ref::<&str>().copied())
        .unwrap_or("");
    let numbers: Vec<i32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse::<u64>().ok())
        .map(|n| n as i32)
        .collect();
    for (start, kind) in kinds {
        if text.starts_with(start) {
            let message = match numbers[..] {
                [length, index] if start.starts_with("index") => {
                    format!("Index {index} out of bounds for length {length}")
                }
                _ if start.starts_with("attempt") => "/ by zero".to_string(),
                _ => text.to_string(),
            };
            return Err(crate::Error::new(kind.clone(), message));
        }
    }
    if GUARDED.get() == 0 {
        flush(); // buffered
        eprintln!("{text}");
        std::process::exit(1);
    }
    std::panic::resume_unwind(payload)
}
