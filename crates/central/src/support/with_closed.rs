/// What came of the use of a resource, once that is closed. The failure of the use comes first,
/// and has the one of the closing in it.
pub fn with_closed<T>(
    outcome: Result<T, crate::Error>,
    closed: Result<(), crate::Error>,
) -> Result<T, crate::Error> {
    match (outcome, closed) {
        (Err(mut error), Err(more)) => {
            error.suppressed_mut().push(more);
            Err(error)
        }
        (Ok(_), Err(error)) => Err(error),
        (outcome, Ok(())) => outcome,
    }
}
