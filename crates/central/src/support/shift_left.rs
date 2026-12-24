/// `a << by`, which has to fit.
pub fn shift_left(a: i64, by: i64) -> i64 {
    let shifted = if (0..64).contains(&by) { a << by } else { 0 };
    assert!(by >= 0 && (a == 0 || by < 64 && shifted >> by == a), "a shift past 64 bits");
    shifted
}
