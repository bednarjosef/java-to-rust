/// Fails if `count` elements cannot go from one place of an array to one of another. Each array is
/// given by its length and what it is an array of.
pub fn copy_bounds(
    from: i32,
    to: i32,
    count: i32,
    source: (usize, &str),
    target: (usize, &str),
) -> Result<(), crate::Error> {
    let sides = [("source", from, source), ("destination", to, target)];
    let first = sides.iter().find(|side| side.1 < 0).map(|(name, at, (length, of))| {
        format!("{name} index {at} out of bounds for {of}[{length}]")
    });
    let last = || {
        let end = |at: i32| at as i64 + count as i64;
        sides.iter().find(|side| end(side.1) > side.2.0 as i64).map(|(name, at, (length, of))| {
            format!("last {name} index {} out of bounds for {of}[{length}]", end(*at))
        })
    };
    let size = (count < 0).then(|| format!("length {count} is negative"));
    match first.or(size).or_else(last) {
        Some(what) => {
            let message = format!("arraycopy: {what}");
            Err(crate::Error::new(crate::ErrorKind::ArrayIndexOutOfBounds, message))
        }
        None => Ok(()),
    }
}
