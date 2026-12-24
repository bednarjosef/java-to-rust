/// The same with commas between the thousands.
pub fn fixed_grouped(x: f64, places: usize) -> impl fmt::Display {
    fmt::from_fn(move |f| {
        let text = fixed_text(x, places);
        let (whole, part) = text.split_at(text.find('.').unwrap_or(text.len()));
        f.pad_integral(x.is_sign_positive(), "", &format!("{}{part}", commas(whole)))
    })
}
