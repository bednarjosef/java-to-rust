/// `n` as the size of an array, or the failure that it is negative.
pub fn size(n: i32) -> Result<usize, crate::Error> {
    usize::try_from(n).map_err(|_| crate::Error::new(crate::ErrorKind::NegativeArraySize, n.to_string()))
}
