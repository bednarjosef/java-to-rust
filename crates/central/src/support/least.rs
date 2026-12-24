/// The lesser of the two; the first, if neither is less.
pub fn least<T: PartialOrd>(a: T, b: T) -> T {
    if b < a { b } else { a }
}
