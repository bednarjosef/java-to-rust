/// The same with commas between the thousands.
pub fn fixed_grouped(x: f64, places: usize) -> impl fmt::Display {
    let grouped = move |size| {
        let text = fixed_text(size, places);
        let (whole, part) = text.split_at(text.find('.').unwrap_or(text.len()));
        format!("{}{part}", commas(whole))
    };
    fmt::from_fn(move |f| write_number(f, x, grouped))
}
