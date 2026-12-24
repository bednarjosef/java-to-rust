/// A number as `1.234560e+01`.
pub fn exponent(x: f64, places: usize) -> String {
    let text = format!("{x:.places$e}");
    let Some((digits, exponent)) = text.split_once('e') else { return text };
    let (sign, exponent) = exponent.strip_prefix('-').map_or(('+', exponent), |e| ('-', e));
    format!("{digits}e{sign}{exponent:0>2}")
}
