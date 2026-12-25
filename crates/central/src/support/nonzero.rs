/// `n`, to divide by, or the failure that it is zero.
pub fn nonzero<T: Default + PartialEq>(n: T) -> Result<T, crate::Error> {
    if n == T::default() { Err(crate::Error::new(crate::ErrorKind::Arithmetic, "/ by zero")) } else { Ok(n) }
}
