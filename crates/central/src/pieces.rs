//! A large program in many files, for rustc to check: it keeps what it knows of a function only while
//! the function stays on its lines, and in a file of its own a piece does so whatever changes before
//! it. The pieces begin where the text says so, not after so many lines, so that a change moves the
//! ends of no other piece. What rustc reports is about the one text again.

use serde_json::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// How long a text is that is taken apart.
pub const LARGE: usize = 200_000;

/// How long a piece is at least, and how many places after that it goes past before it ends, about.
const LEAST: usize = 3_000;
const PASSED: u64 = 4;

/// A part of the text: where it begins and ends, and the head of the `impl` that it goes on with, if
/// it begins within one.
#[derive(Debug, PartialEq)]
struct Piece {
    start: usize,
    end: usize,
    head: Option<(usize, usize)>,
}

/// Where each file has its text from: how far a place in it is from the same one in the whole text,
/// and how long what was put before it is.
pub struct Laid(HashMap<String, (usize, usize)>);

/// Writes the text into `main.rs` in the directory, and what of it can be in files of their own into
/// those.
pub fn write(directory: &Path, text: &str) -> std::io::Result<Laid> {
    let mut laid = HashMap::new();
    let pieces = if text.len() > LARGE { pieces(text) } else { Vec::new() };
    let Some((first, rest)) = pieces.split_first() else {
        std::fs::write(directory.join("main.rs"), text)?;
        return Ok(Laid(laid));
    };
    // What a program uses, and what it allows, is said in its first file.
    let mut main = closed(text, first, rest.first());
    main.push('\n');
    for (i, piece) in rest.iter().enumerate() {
        let head = piece.head.map_or("", |(start, end)| &text[start..end]);
        let begins = text[piece.start..].trim_start().lines().next();
        let mut name = String::new();
        for again in 0.. {
            let mut h = DefaultHasher::new();
            (head, begins, again).hash(&mut h);
            name = format!("piece-{:016x}.rs", h.finish());
            if !laid.contains_key(&name) {
                break;
            }
        }
        std::fs::write(directory.join(&name), closed(text, piece, rest.get(i + 1)))?;
        main.push_str(&format!("include!(\"{name}\");\n"));
        laid.insert(name, (piece.start, head.len()));
    }
    std::fs::write(directory.join("main.rs"), main)?;
    Ok(Laid(laid))
}

/// The text of a piece, which stands by itself.
fn closed(text: &str, piece: &Piece, next: Option<&Piece>) -> String {
    let head = piece.head.map_or("", |(start, end)| &text[start..end]);
    let end = if next.is_some_and(|n| n.head.is_some()) { "}\n" } else { "" };
    format!("{head}{}{end}", &text[piece.start..piece.end])
}

impl Laid {
    /// The report with the places of the one text, as if that had been all in `main.rs`.
    pub fn back(&self, report: &str) -> String {
        if self.0.is_empty() {
            return report.to_string();
        }
        let mut out = String::new();
        for line in report.lines() {
            match serde_json::from_str::<Value>(line) {
                Ok(mut d) if line.contains("piece-") => {
                    self.placed(&mut d);
                    out.push_str(&d.to_string());
                }
                _ => out.push_str(line),
            }
            out.push('\n');
        }
        out
    }

    fn placed(&self, d: &mut Value) {
        match d {
            Value::Array(all) => all.iter_mut().for_each(|v| self.placed(v)),
            Value::Object(fields) => {
                let file = fields.get("file_name").and_then(|f| f.as_str());
                let from = file.and_then(|f| f.rsplit('/').next()).and_then(|f| self.0.get(f)).copied();
                if let (Some((start, head)), Some(file)) = (from, file) {
                    let directory = file.rfind('/').map_or("", |n| &file[..=n]);
                    let main = format!("{directory}main.rs");
                    fields.insert("file_name".into(), main.into());
                    for k in ["byte_start", "byte_end"] {
                        let at = fields.get(k).and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                        fields.insert(k.into(), (start + at.saturating_sub(head)).into());
                    }
                }
                fields.values_mut().for_each(|v| self.placed(v));
            }
            _ => {}
        }
    }
}

/// The pieces of the text, the first of which has all that comes before the items.
fn pieces(text: &str) -> Vec<Piece> {
    let mut out = vec![Piece { start: 0, end: text.len(), head: None }];
    for (at, head) in ends(text) {
        let last = out.last_mut().unwrap_or_else(|| unreachable!());
        let next = text[at..].trim_start();
        let line = next.lines().next().unwrap_or_default();
        let mut h = DefaultHasher::new();
        line.hash(&mut h);
        // The names from elsewhere come first, and all of them stay there.
        let early = ["use ", "pub use ", "mod ", "pub mod ", "#!["].iter().any(|k| next.starts_with(k));
        if at - last.start < LEAST || !h.finish().is_multiple_of(PASSED) || line.is_empty() || early {
            continue;
        }
        last.end = at;
        out.push(Piece { start: at, end: text.len(), head });
    }
    out
}

/// Where an item ends, or a function of an `impl`, whose head is given, too: what comes after it can
/// be in another file.
fn ends(text: &str) -> Vec<(usize, Option<(usize, usize)>)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let (mut depth, mut item, mut head) = (0usize, 0, None);
    let mut at = 0;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                at = text[at..].find('\n').map_or(text.len(), |n| at + n);
                continue;
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                at = text[at + 2..].find("*/").map_or(text.len(), |n| at + 2 + n + 2);
                continue;
            }
            b'"' => {
                at += 1;
                while bytes.get(at).is_some_and(|&c| c != b'"') {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
            }
            b'r' if raw(text, at).is_some() => at = raw(text, at).unwrap_or(at),
            // A character, not a lifetime.
            b'\'' if bytes.get(at + 1) == Some(&b'\\') => {
                at += 3;
                while bytes.get(at).is_some_and(|&c| c != b'\'') {
                    at += 1;
                }
            }
            b'\'' => {
                let one = text[at + 1..].chars().next().map_or(0, char::len_utf8);
                if bytes.get(at + 1 + one) == Some(&b'\'') {
                    at += 1 + one;
                }
            }
            b'{' | b'(' | b'[' => {
                depth += 1;
                if depth == 1 && c == b'{' {
                    let start = item + (text[item..].len() - text[item..].trim_start().len());
                    let said = &text[start..at];
                    // What is said of a trait is said in one place.
                    let alone = said.starts_with("impl") && !said.contains(" for ");
                    head = alone.then_some((start, at + 1));
                }
            }
            b'}' | b')' | b']' => {
                depth = depth.saturating_sub(1);
                if c == b'}' && bytes.get(at + 1) == Some(&b'\n') {
                    if depth == 0 {
                        out.push((at + 2, None));
                        item = at + 2;
                    } else if depth == 1
                        && let Some(head) = head
                        && !text[at + 1..].trim_start().starts_with('}')
                    {
                        out.push((at + 2, Some(head)));
                    }
                }
            }
            b';' if depth == 0 && bytes.get(at + 1) == Some(&b'\n') => {
                out.push((at + 2, None));
                item = at + 2;
            }
            _ => {}
        }
        at += 1;
    }
    // A text that was not understood stays whole.
    if depth == 0 { out } else { Vec::new() }
}

/// The lines of the text, and where each begins.
pub fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        at += line.len();
        (at - line.len(), line.trim_end())
    })
}

/// Where the first text in quotes begins and ends in the code.
pub fn quoted(code: &str) -> Option<(usize, usize)> {
    let bytes = code.as_bytes();
    let mut at = 0;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'"' => {
                let mut end = at + 1;
                while *bytes.get(end)? != b'"' {
                    end += if bytes[end] == b'\\' { 2 } else { 1 };
                }
                return Some((at, end + 1));
            }
            b'r' if raw(code, at).is_some() => return raw(code, at).map(|end| (at, end + 1)),
            b'\'' if bytes.get(at + 1) == Some(&b'\\') => at += 3,
            b'\'' if bytes.get(at + 2) == Some(&b'\'') => at += 2,
            _ => {}
        }
        at += 1;
    }
    None
}

/// Where the text without escapes ends that begins at the place, if one does.
fn raw(text: &str, at: usize) -> Option<usize> {
    let before = text[..at].chars().next_back();
    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let rest = &text[at + 1..];
    let marks = rest.len() - rest.trim_start_matches('#').len();
    let said = rest[marks..].strip_prefix('"')?;
    let end = format!("\"{}", "#".repeat(marks));
    said.find(&end).map(|n| at + 1 + marks + 1 + n + end.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_ends_between_items_and_functions() {
        let text = "use a::B;\nimpl A {\n    fn a() -> char { '}' }\n    fn b() {}\n}\n\
                    impl T for A {/*~1~*//*~2~*/\n    fn c() {}\n    fn d() {}\n}\nconst S: &str = r#\"}\n\"#;\nfn e<'a>() {}\n";
        let said = |(at, head): (usize, Option<(usize, usize)>)| {
            (text[at..].lines().next().unwrap_or_default().trim(), head.map(|(a, b)| &text[a..b]))
        };
        let all: Vec<_> = ends(text).into_iter().map(said).collect();
        assert_eq!(
            all,
            [
                ("impl A {", None),
                ("fn b() {}", Some("impl A {")),
                ("impl T for A {/*~1~*//*~2~*/", None),
                ("const S: &str = r#\"}", None),
                ("fn e<'a>() {}", None),
                ("", None),
            ]
        );
    }

    #[test]
    fn places_are_those_of_the_whole_text() {
        let mut text = String::from("use a::B;\nimpl A {\n");
        for i in 0..4000 {
            text.push_str(&format!("    fn number_{i}(&self) -> usize {{\n        {i} + 100\n    }}\n"));
        }
        text.push_str("}\n");
        let directory = std::env::temp_dir().join(format!("pieces-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let laid = write(&directory, &text).unwrap();
        assert!(laid.0.len() > 10);
        for name in laid.0.keys() {
            let piece = std::fs::read_to_string(directory.join(name)).unwrap();
            assert!(piece.starts_with("impl A {") && piece.ends_with("}\n"));
            let at = piece.find("fn number_").unwrap();
            let said = piece[at..].lines().next().unwrap();
            let span = serde_json::json!({"file_name": format!("x/{name}"), "byte_start": at, "byte_end": at + said.len()});
            let back: Value =
                serde_json::from_str(laid.back(&serde_json::json!({"spans": [span]}).to_string()).trim())
                    .unwrap();
            let place = |k: &str| back["spans"][0][k].as_u64().unwrap() as usize;
            assert_eq!(&text[place("byte_start")..place("byte_end")], said);
            assert_eq!(back["spans"][0]["file_name"], "x/main.rs");
        }
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
