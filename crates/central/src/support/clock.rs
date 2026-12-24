/// Nanoseconds since some moment before the program first asks.
#[allow(dead_code)]
pub fn nanos() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as i64
}

/// Milliseconds since 1970.
#[allow(dead_code)]
pub fn millis() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as i64)
}
