/// The number nearest to `x` that has `places` digits after the point.
pub fn rounded_to(x: f64, places: i64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let places = usize::try_from(places).expect("places before the point");
    format!("{x:.places$}").parse().unwrap_or(x)
}
