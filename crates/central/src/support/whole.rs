/// The number without its fraction.
pub fn to_whole(x: f64) -> i64 {
    assert!((-9.3e18..9.3e18).contains(&x) && x.trunc() as i64 as f64 == x.trunc(), "a number past 64 bits");
    x as i64
}
