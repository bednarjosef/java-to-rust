/// `x` with so many digits that say something, and no zeros at the end: `0.5`, `1e+20`.
pub fn significant(x: f64, digits: usize) -> String {
    let digits = digits.max(1);
    let power = format!("{x:.*e}", digits - 1).split_once('e').and_then(|(_, power)| power.parse::<i32>().ok());
    let Some(power) = power else { return x.to_string() };
    let short = |text: &str| {
        if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text.to_string() }
    };
    if power < -4 || power >= digits as i32 {
        let text = scientific(x, digits - 1);
        let (number, power) = text.split_once('e').unwrap();
        return format!("{}e{power}", short(number));
    }
    short(&format!("{x:.*}", (digits as i32 - 1 - power) as usize))
}
