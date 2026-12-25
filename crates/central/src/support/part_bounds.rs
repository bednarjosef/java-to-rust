/// Fails if no array can be made of the places from one to another, which may be past the end.
pub fn part_bounds(from: i32, to: i32, source: (usize, &str)) -> Result<(), crate::Error> {
    if from > to {
        let message = format!("{from} > {to}");
        return Err(crate::Error::new(crate::ErrorKind::IllegalArgument, message));
    }
    let count = (source.0 as i32).saturating_sub(from).min(to.saturating_sub(from));
    copy_bounds(from, 0, count, source, (usize::MAX >> 1, ""))
}
