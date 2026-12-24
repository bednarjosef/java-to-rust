/// The text with `with` in place of each character that passes the test, or of each run of them.
pub fn replace_runs(text: &str, test: impl Fn(char) -> bool, runs: bool, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for c in text.chars() {
        let found = test(c);
        if !found {
            out.push(c);
        } else if !inside || !runs {
            out.push_str(with);
        }
        inside = found;
    }
    out
}
