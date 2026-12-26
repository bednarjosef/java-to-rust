/// `x` with one digit before the point and a power of ten of at least two digits: `1.50e+03`.
pub fn scientific(x: f64, places: usize) -> String {
    let text = format!("{x:.places$e}");
    match text.split_once('e') {
        Some((digits, power)) => {
            let sign = if power.starts_with('-') { '-' } else { '+' };
            format!("{digits}e{sign}{:0>2}", power.trim_start_matches('-'))
        }
        None => text,
    }
}
