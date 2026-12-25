//! A text that is built up only to be shown goes to the formatter piece by piece: Java's
//! `toString` has to make a whole text, and `fmt` does not.

use super::bindings::closed;
use super::expr::mentions;

/// The body of a `fmt` without the texts that it builds, if it only adds to each and then writes it.
pub fn straight(body: &str) -> Option<String> {
    if let Some(new) = block(body) {
        return Some(new);
    }
    // The same for its arms.
    let mut body = body.to_string();
    let (mut at, mut changed) = (0, false);
    while let Some(i) = body[at..].find("{\n").map(|i| i + at) {
        at = i + 2;
        if !unmarked(&body[at..]).starts_with("let mut ") {
            continue;
        }
        let end = closed(&body, i);
        if let Some(new) = end.checked_sub(1).and_then(|end| block(body.get(at..end)?)) {
            body.replace_range(at..end - 1, &format!("{}\n", new.trim_end()));
            changed = true;
        }
    }
    changed.then_some(body)
}

/// The text without the marks that it begins with.
fn unmarked(mut text: &str) -> &str {
    while let Some((_, rest)) = text.strip_prefix("/*~").and_then(|t| t.split_once("~*/")) {
        text = rest.trim_start();
    }
    text
}

/// The same for the statements of a block.
fn block(body: &str) -> Option<String> {
    let start = body.find("let mut ")?;
    // Nothing but marks and the names of other things come before it.
    let (name, rest) = body[start + "let mut ".len()..].split_once([' ', ':'])?;
    let first = rest.find(";\n")?;
    if mentions(&body[..start], name) {
        return None;
    }
    // What it begins with.
    let first_part = begun(rest[..first].split_once("= ")?.1)?;
    let rest = &rest[first + 2..];
    let mut out = body[..start].to_string() + &first_part;
    let (mut at, mut seen) = (0, 0);
    let ends = [
        format!("f.write_str(&{name})"),
        format!("f.write_str(&mut {name})"),
        format!("write!(f, \"{{{name}}}\")"),
    ];
    let mut written = false;
    while let Some(i) = rest[seen..].find(name).map(|i| i + seen) {
        let letter = |c: char| c.is_alphanumeric() || c == '_';
        if rest[..i].ends_with(letter) || rest[i + name.len()..].starts_with(letter) {
            seen = i + name.len();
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
            seen = at;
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
            seen = at;
            continue;
        }
        let end = ends.iter().find(|e| {
            let start = e.rfind(name).unwrap_or(0);
            i >= start && rest[i - start..].starts_with(e.as_str())
        })?;
        let start = i - end.rfind(name)?;
        out.push_str(rest.get(at..start)?);
        out.push_str("Ok(())");
        at = start + end.len();
        seen = at;
        written = true;
    }
    out.push_str(&rest[at..]);
    // A function in it cannot hand a failure on.
    let closures = rest.contains(".for_each(") || rest.contains(".map(|") && rest.contains("push");
    (written && !closures).then(|| joined(&out))
}

/// What a statement writes: the text of a format, and the values that it names.
fn piece(line: &str) -> Option<(String, &str)> {
    let line = unmarked(line);
    if let Some(given) = line.strip_prefix("write!(f, \"").and_then(|l| l.strip_suffix(")?;")) {
        let mut at = 0;
        while !given[at..].starts_with('"') {
            at += if given[at..].starts_with('\\') { 2 } else { given[at..].chars().next()?.len_utf8() };
        }
        return Some((given[..at].to_string(), given[at + 1..].trim_start_matches(", ")));
    }
    let escaped = |s: &str| s.replace('{', "{{").replace('}', "}}");
    if let Some(c) = line.strip_prefix("f.write_char('").and_then(|l| l.strip_suffix("')?;")) {
        let c = c.replace("\\'", "'").replace('"', "\\\"");
        return Some((escaped(&c), ""));
    }
    let s = line.strip_prefix("f.write_str(\"").and_then(|l| l.strip_suffix("\")?;"))?;
    (!s.contains("\\u{")).then(|| (escaped(s), ""))
}

/// Statements next to each other that write become one, where that is short, and the last one gives
/// the result.
fn joined(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in body.lines() {
        let both = match out.last().and_then(|l| piece(l)).zip(piece(line)) {
            Some(((a, x), (b, y))) => {
                let values: String =
                    [x, y].iter().filter(|v| !v.is_empty()).map(|v| format!(", {v}")).collect();
                Some(format!("write!(f, \"{a}{b}\"{values})?;")).filter(|l| l.len() < 80)
            }
            None => None,
        };
        match both {
            Some(line) => *out.last_mut().expect("a line") = line,
            None if line == "Ok(())" && out.last().is_some_and(|l| piece(l).is_some()) => {
                let last = out.last_mut().expect("a line");
                last.truncate(last.len() - "?;".len());
            }
            None => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

/// The statement that writes what a text begins with.
fn begun(first: &str) -> Option<String> {
    let first = unmarked(first);
    if first == "String::new()" {
        return Some(String::new());
    }
    let whole = |open: usize| closed(first, open) == first.len();
    if let Some(given) = first.strip_prefix("format!(").and_then(|g| g.strip_suffix(')')) {
        return whole("format!".len()).then(|| format!("write!(f, {given})?;\n"));
    }
    let text = first.strip_suffix(".to_string()")?;
    if text.starts_with('"') && text.len() > 1 && text[1..].find('"') == Some(text.len() - 2) {
        return Some(format!("f.write_str({text})?;\n"));
    }
    let name = text.chars().all(|c| c.is_alphanumeric() || c == '_');
    let place = text.chars().all(|c| c.is_alphanumeric() || "_.".contains(c));
    match (name, place) {
        (true, _) => Some(format!("write!(f, \"{{{text}}}\")?;\n")),
        (_, true) => Some(format!("write!(f, \"{{}}\", {text})?;\n")),
        _ => None,
    }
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
                 f.write_str(\"end\")"
            )
        );
    }

    #[test]
    fn a_text_that_begins_with_something() {
        let of =
            |first: &str| straight(&format!("let mut sb = {first};\nsb.push(')');\nf.write_str(&mut sb)"));
        assert_eq!(of("name.to_string()").as_deref(), Some("write!(f, \"{name})\")"));
        assert_eq!(of("\"a{(\".to_string()").as_deref(), Some("write!(f, \"a{{()\")"));
        assert_eq!(of("format!(\"{}(\", self.name)").as_deref(), Some("write!(f, \"{}()\", self.name)"));
        assert_eq!(of("self.head()"), None);
    }

    #[test]
    fn a_text_whose_name_is_in_other_words() {
        let body = "let mut s = String::new();\nfor x in &self.sums {\nwrite!(s, \"{x} \").unwrap();\n}\nf.write_str(&s)";
        assert_eq!(
            straight(body).as_deref(),
            Some("for x in &self.sums {\nwrite!(f, \"{x} \")?;\n}\nOk(())")
        );
    }

    #[test]
    fn a_text_that_is_looked_at() {
        let body =
            "let mut text = String::new();\nif text.is_empty() {\ntext.push('a');\n}\nf.write_str(&text)";
        assert_eq!(straight(body), None);
    }
}
