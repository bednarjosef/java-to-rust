/// The greater of the two; the first, if neither is greater.
pub fn greatest<T: PartialOrd>(a: T, b: T) -> T {
    if b > a { b } else { a }
}
