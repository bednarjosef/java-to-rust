/// A whole number with commas between the thousands.
pub fn grouped(n: i64) -> impl std::fmt::Display {
    std::fmt::from_fn(move |f| f.pad_integral(n >= 0, "", &commas(&n.unsigned_abs().to_string())))
}
