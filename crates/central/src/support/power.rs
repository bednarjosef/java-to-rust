pub fn int_power(base: i64, exponent: i64) -> i64 {
    let exponent = u32::try_from(exponent).expect("a whole number to a power below 0 or past 2^32");
    base.checked_pow(exponent).expect("a power past 64 bits")
}
