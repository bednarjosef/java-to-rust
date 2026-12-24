/// The number with `places` digits after the point, and commas between the thousands.
pub fn fixed_with_commas(x: f64, places: usize) -> impl Display {
    std::fmt::from_fn(move |f| {
        let text = format!("{:.places$}", x.abs());
        let (whole, part) = text.split_at(text.find('.').unwrap_or(text.len()));
        f.pad_integral(!x.is_sign_negative(), "", &format!("{}{part}", commas(whole)))
    })
}
