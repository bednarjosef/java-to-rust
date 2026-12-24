/// Runs `f`, and gives a panic of one of these kinds as an error: a list's index that is out of
/// bounds, or a division by zero.
pub fn guard<T>(kinds: &[(&str, crate::ErrorKind)], f: impl FnOnce() -> Result<T, crate::Error>) -> Result<T, crate::Error> {
    GUARDED.set(GUARDED.get() + 1);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    GUARDED.set(GUARDED.get() - 1);
    let payload = match result {
        Ok(result) => return result,
        Err(payload) => payload,
    };
    let text = payload.downcast_ref::<String>().map(String::as_str).or(payload.downcast_ref::<&str>().copied()).unwrap_or("");
    let numbers: Vec<i32> = text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u64>().ok()).map(|n| n as i32).collect();
    for (word, kind) in kinds {
        if text.contains(word) {
            let message = match numbers[..] {
                [length, index] => format!("Index {index} out of bounds for length {length}"),
                _ => "/ by zero".to_string(),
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
