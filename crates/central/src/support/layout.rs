/// `12.5`, or `1.25E10` for what is far from 1.
fn layout((digits, exponent): (String, i32)) -> String {
    if !(-3..7).contains(&exponent) {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        return format!("{}.{rest}E{exponent}", &digits[..1]);
    }
    if exponent < 0 {
        return format!("0.{}{digits}", "0".repeat(-exponent as usize - 1));
    }
    let whole = exponent as usize + 1;
    if digits.len() <= whole { format!("{digits:0<whole$}.0") } else { format!("{}.{}", &digits[..whole], &digits[whole..]) }
}
