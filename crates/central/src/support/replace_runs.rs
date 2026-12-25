/// The text with `with` in place of each run of characters that pass the test.
pub fn replace_runs(text: &str, test: impl Fn(char) -> bool, with: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        let found = test(c);
        if !found {
            out.push(c);
        } else if !inside {
            out.push_str(with);
        }
        inside = found;
    }
    out
}
