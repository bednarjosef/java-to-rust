/// The shortest decimal digits that give back the positive number, and their exponent. With one
/// digit it takes the closest number of two, and of several as short the closest.
fn digits<T: std::fmt::LowerExp + std::str::FromStr + PartialEq>(x: T) -> (String, i32) {
    let split = |text: String| {
        let (mantissa, exponent) = text.split_once('e').expect("an exponent");
        (mantissa.replace('.', ""), exponent.parse::<i32>().expect("a number"))
    };
    let (shortest, exponent) = split(format!("{x:e}"));
    let places = shortest.len().max(2);
    let closest = format!("{x:.*e}", places - 1);
    if closest.parse::<T>().ok() == Some(x) {
        let (digits, exponent) = split(closest);
        return (digits.trim_end_matches('0').to_string(), exponent);
    }
    (shortest, exponent)
}
