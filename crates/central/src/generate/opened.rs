//! A value that a block works out, `let x = { let y = ..; y.sort(); y };`, as the statements that it
//! takes: they stand before the one that uses the value, and a local that is only there to become the
//! value has its name from the start.

use super::expr::mentions;
use super::given::{closing, unmarked};
use super::ops::replace_word;
use std::collections::BTreeSet;

/// The statements for `code`, whose value is that of a block, if no name in the block is one that is
/// known `around` it, or what the code `after` it calls.
pub fn opened(code: &str, around: &BTreeSet<String>, after: &str) -> Option<String> {
    let code = code.trim_end();
    let plain = unmarked(code);
    let mark = &code[..code.len() - plain.len()];
    let (head, value) = if plain.starts_with('{') {
        ("", plain)
    } else if let Some(value) = plain.strip_prefix("return ") {
        ("return ", value)
    } else {
        let at = plain.find(" = {")? + 3;
        (&plain[..at], &plain[at..])
    };
    let place = |c: char| c.is_alphanumeric() || "_.:<>&'[], ".contains(c);
    if !value.starts_with('{') || !head.trim_end_matches("= ").chars().all(place) {
        return None;
    }
    let end = closing(value)?;
    let rest = &value[end + 1..];
    if head.is_empty() && rest.trim_matches(';').is_empty() || rest.contains(" else {") {
        return None;
    }
    let (mut lines, mut names, mut inside) = (Vec::new(), Vec::new(), &value[1..end]);
    while !inside.trim().is_empty() {
        inside = inside.trim_start();
        let end = crate::trim::end_of(inside, 0);
        let line = inside[..end].trim_end();
        if let Some(declared) = unmarked(line).strip_prefix("let ") {
            let name = declared.split_once(" = ").map_or(declared, |d| d.0);
            let name = name.trim_start_matches("mut ").split(':').next()?.trim();
            if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return None;
            }
            names.push(name.to_string());
        }
        lines.push(line.to_string());
        inside = &inside[end..];
    }
    let result = lines.pop().filter(|l| !l.ends_with([';', '}']) || l.starts_with(char::is_uppercase))?;
    let own = head.strip_prefix("let ").and_then(|h| h.strip_suffix(" = "));
    let own = own.map(|h| h.strip_prefix("mut ").unwrap_or(h));
    let own = own.map(|h| h.split_once(": ").map_or((h, None), |(n, t)| (n, Some(t))));
    // The local that becomes the value takes its name.
    if let Some((name, kind)) = own
        && rest == ";"
        && names.contains(&result)
        && (*name == result || !names.iter().any(|n| n == name) && !lines.iter().any(|l| mentions(l, name)))
    {
        let same = names.iter().filter(|n| **n == result).count() == 1;
        let others = names.iter().filter(|n| **n != result);
        if !same || others.clone().any(|n| around.contains(n) || called(after, n)) {
            return None;
        }
        // A name in the braces of a text is the word itself.
        if *name != result && lines.iter().any(|l| l.contains(&format!("{{{result}"))) {
            return None;
        }
        let mut out = String::new();
        for line in &lines {
            let line = if *name == result { line.clone() } else { replace_word(line, &result, name) };
            let bare = unmarked(&line);
            let declares = ["let ", "let mut "].iter().find(|l| {
                bare.strip_prefix(**l)
                    .is_some_and(|r| r.starts_with(name) && r[name.len()..].starts_with([':', ' ']))
            });
            match (declares, kind) {
                (Some(word), Some(kind)) if !kind.contains("::") => {
                    let value = bare.split_once(" = ")?.1;
                    out.push_str(&format!("{mark}{word}{name}: {kind} = {value}\n"));
                }
                (Some(_), _) => out.push_str(&format!("{mark}{line}\n")),
                _ => out.push_str(&format!("{line}\n")),
            }
        }
        return Some(out);
    }
    if names.iter().any(|n| around.contains(n) || called(after, n) || own.is_some_and(|o| o.0 == n)) {
        return None;
    }
    lines.push(format!("{mark}{head}{result}{rest}"));
    Some(lines.join("\n") + "\n")
}

fn called(after: &str, name: &str) -> bool {
    after.match_indices(&format!("{name}(")).any(|(i, _)| {
        !after[..i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | ':' | '!'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_name_of_its_own() {
        let code = "let mut sb = { let mut text = title.to_string(); text.push(':'); text };";
        assert_eq!(
            opened(code, &known(&["title"]), "").as_deref(),
            Some("let mut sb = title.to_string();\nsb.push(':');\n")
        );
    }

    #[test]
    fn what_follows_the_block() {
        let code = "let first = { let mut all = v.clone(); all.sort(); all }.into_iter().take(2);";
        assert_eq!(
            opened(code, &known(&["v"]), "").as_deref(),
            Some("let mut all = v.clone();\nall.sort();\nlet first = all.into_iter().take(2);\n")
        );
        assert_eq!(opened(code, &known(&["v", "all"]), ""), None);
    }

    #[test]
    fn an_index() {
        let code = "let a = { world.rows.push(vec![0; 3]);\nRowId(world.rows.len() - 1) };";
        assert_eq!(
            opened(code, &known(&[]), "").as_deref(),
            Some("world.rows.push(vec![0; 3]);\nlet a = RowId(world.rows.len() - 1);\n")
        );
    }
}
