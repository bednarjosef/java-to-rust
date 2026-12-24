/// The greater number; what is not a number wins, and 0 is greater than -0.
#[inline]
pub fn fmax<T: Copy + PartialOrd + Into<f64>>(a: T, b: T) -> T {
    let x: f64 = a.into();
    if a > b || x.is_nan() || a == b && x.is_sign_positive() { a } else { b }
}
