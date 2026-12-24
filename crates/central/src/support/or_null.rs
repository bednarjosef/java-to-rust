/// The value's text, or `null`.
pub fn or_null<T: Display>(value: Option<T>) -> impl Display {
    std::fmt::from_fn(move |f| match &value {
        Some(value) => value.fmt(f),
        None => f.pad("null"),
    })
}
