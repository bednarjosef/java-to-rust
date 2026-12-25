/// The text after a run of `least` to `most` characters that pass the test, if it starts with one.
pub fn take_run(text: &str, test: impl Fn(char) -> bool, least: usize, most: usize) -> Option<&str> {
    let mut rest = text;
    let mut count = 0;
    while count < most
        && let Some(after) = rest.strip_prefix(&test)
    {
        rest = after;
        count += 1;
    }
    (count >= least).then_some(rest)
}
