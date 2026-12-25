//! A text that is built up only to be shown goes to the formatter piece by piece: Java's
//! `toString` has to make a whole text, and `fmt` does not.

use super::bindings::closed;
use super::expr::mentions;

/// The body of a `fmt` without the text that it builds, if it only adds to that and then writes it.
pub fn straight(body: &str) -> Option<String> {
    let start = body.find("let mut ")?;
    // Nothing but marks and the names of other things come before it.
    let (name, rest) = body[start + "let mut ".len()..].split_once([' ', ':'])?;
    let first = rest.find(";\n")?;
    if !rest[..first].ends_with("String::new()") || mentions(&body[..start], name) {
        return None;
    }
    let rest = &rest[first + 2..];
    let mut out = body[..start].to_string();
    let mut at = 0;
    let ends = [format!("f.write_str(&{name})"), format!("write!(f, \"{{{name}}}\")")];
    let mut written = false;
    while let Some(i) = rest[at..].find(name).map(|i| i + at) {
        let letter = |c: char| c.is_alphanumeric() || c == '_';
        if rest[..i].ends_with(letter) || rest[i + name.len()..].starts_with(letter) {
            out.push_str(&rest[at..i + name.len()]);
            at = i + name.len();
            continue;
        }
        let (before, after) = (&rest[at..i], &rest[i + name.len()..]);
        // `text.push(c)` and `text.push_str(s)`
        let method = [(".push_str(", "f.write_str("), (".push(", "f.write_char(")];
        if let Some((from, to)) = method.iter().find(|(from, _)| after.starts_with(from)) {
            let open = i + name.len() + from.len() - 1;
            let end = closed(rest, open);
            let given = rest.get(open + 1..end.checked_sub(1)?)?;
            if mentions(given, name) || given.contains("return ") {
                return None;
            }
            out.push_str(&format!("{before}{to}{given})?"));
            at = end;
            continue;
        }
        // `write!(text, ..).unwrap()`
        if let Some(before) = before.strip_suffix("write!(") {
            let open = i - 1;
            let end = closed(rest, open);
            let given = rest.get(i + name.len()..end.checked_sub(1)?)?;
            let checked = rest[end..].strip_prefix(".unwrap()")?;
            if mentions(given, name) {
                return None;
            }
            out.push_str(&format!("{before}write!(f{given})?"));
            at = rest.len() - checked.len();
            continue;
        }
        let end = ends.iter().find(|e| {
            let from = e.find(name).unwrap_or(0);
            i >= from && rest[i - from..].starts_with(e.as_str())
        })?;
        let from = i - end.find(name)?;
        out.push_str(rest.get(at..from)?);
        out.push_str("Ok(())");
        at = from + end.len();
        written = true;
    }
    out.push_str(&rest[at..]);
    // A function in it cannot hand a failure on.
    let closures = rest.contains(".for_each(") || rest.contains(".map(|") && rest.contains("push");
    (written && !closures).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::straight;

    #[test]
    fn a_text_that_is_only_added_to() {
        let body = "let mut text = String::new();\nfor c in &self.cells {\ntext.push(c.symbol());\n\
                    write!(text, \"{} \", c.size).unwrap();\n}\ntext.push_str(\"end\");\nf.write_str(&text)";
        assert_eq!(
            straight(body).as_deref(),
            Some(
                "for c in &self.cells {\nf.write_char(c.symbol())?;\nwrite!(f, \"{} \", c.size)?;\n}\n\
                 f.write_str(\"end\")?;\nOk(())"
            )
        );
    }

    #[test]
    fn a_text_that_is_looked_at() {
        let body =
            "let mut text = String::new();\nif text.is_empty() {\ntext.push('a');\n}\nf.write_str(&text)";
        assert_eq!(straight(body), None);
    }
}
