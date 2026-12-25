//! Leaves out of the support library what a program does without. What its functions, types and
//! constants are named says which of them it reaches. What implementations of traits it needs, only
//! rustc can say: all are taken out, and those that its errors ask for come back.

use crate::generate::mentions;
use std::collections::HashSet;

enum Kind {
    /// It has no name: it stays.
    Bare,
    /// A function, a type, a constant: needed where something names it.
    Item(String),
    /// A function of the type: needed where something calls one of this name.
    Member(String, String),
    /// The start or the end of the block with a type's functions.
    Block(String),
    /// An implementation of a trait for a type.
    Impl(String, String),
}

struct Piece {
    text: String,
    kind: Kind,
}

/// A text of items, and which of them are needed.
pub struct Library {
    pieces: Vec<Piece>,
    /// The implementations that rustc asked for.
    impls: HashSet<usize>,
}

/// What a type of the library is for: where the type is, these are too. That `Drop` is missing no
/// error says.
const GIVEN: [&str; 7] = ["Default", "Drop", "Order", "Index", "IndexMut", "Hasher", "Display"];

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn first_name(text: &str) -> &str {
    let text = text.trim_start_matches(|c| !is_name(c));
    &text[..text.find(|c| !is_name(c)).unwrap_or(text.len())]
}

impl Library {
    pub fn new(text: &str) -> Library {
        let mut pieces = Vec::new();
        for item in items(text) {
            let code = code_of(item);
            let head = &code[..code.find('{').unwrap_or(code.len())];
            let mut put = |text: &str, kind| pieces.push(Piece { text: text.to_string(), kind });
            if let Some(names) = code.strip_prefix("shown!(").and_then(|c| c.trim_end().strip_suffix(");")) {
                for name in names.split(", ") {
                    put(&format!("shown!({name});\n"), Kind::Impl("Show".into(), name.into()));
                }
            } else if let Some(rest) = head.strip_prefix("impl") {
                let rest = after_generics(rest);
                if let Some((of, on)) = rest.split_once(" for ") {
                    let of = of.trim().split('<').next().unwrap_or("");
                    let of = of.rsplit("::").next().unwrap_or("");
                    let on = on.trim().trim_start_matches("&'a ");
                    // `&T`, `[T]` and `(K, V)` have no name: rustc quotes them.
                    let on = if on.starts_with(is_name) {
                        first_name(on.split('<').next().unwrap_or(on).rsplit("::").next().unwrap_or(on))
                            .into()
                    } else {
                        format!("`{}", &on[..1])
                    };
                    put(item, Kind::Impl(of.into(), on));
                    continue;
                }
                let on = first_name(rest).to_string();
                let open = item.len() - code.len() + head.len() + 1;
                let close = item.rfind('}').unwrap_or(item.len());
                put(&format!("{}\n", &item[..open]), Kind::Block(on.clone()));
                for member in items(&item[open..close]) {
                    let name = named(code_of(member)).unwrap_or_default().to_string();
                    put(member, Kind::Member(on.clone(), name));
                }
                put(&item[close..], Kind::Block(on));
            } else if let Some(name) = named(code) {
                put(item, Kind::Item(name.to_string()));
            } else {
                put(item, Kind::Bare);
            }
        }
        Library { pieces, impls: HashSet::new() }
    }

    /// The text of what `main` needs, as far as is known.
    pub fn text(&self, main: &str) -> String {
        let mut kept: HashSet<usize> = HashSet::new();
        let mut live = main.to_string();
        loop {
            let before = kept.len();
            for (i, p) in self.pieces.iter().enumerate() {
                let needed = match &p.kind {
                    Kind::Bare => true,
                    Kind::Item(n) => mentions(&live, n),
                    Kind::Member(on, n) => {
                        mentions(&live, on)
                            && [format!(".{n}("), format!("::{n}")].iter().any(|c| live.contains(c))
                    }
                    Kind::Block(on) => mentions(&live, on),
                    Kind::Impl(of, on) => {
                        self.impls.contains(&i) || GIVEN.contains(&&of[..]) && mentions(&live, on)
                    }
                };
                if needed && kept.insert(i) && !matches!(p.kind, Kind::Bare | Kind::Block(_)) {
                    live.push_str(&p.text);
                }
            }
            if kept.len() == before {
                break;
            }
        }
        let shown = |p: &Piece| matches!(&p.kind, Kind::Impl(..)) && p.text.starts_with("shown!(");
        let mut out = String::new();
        let mut names: Vec<&str> = Vec::new();
        for (i, p) in self.pieces.iter().enumerate().filter(|(i, _)| kept.contains(i)) {
            if shown(p) {
                names.push(p.text[7..].trim_end().trim_end_matches(");"));
                if self.pieces.iter().enumerate().skip(i + 1).any(|(j, p)| kept.contains(&j) && shown(p)) {
                    continue;
                }
                out.push_str(&format!("shown!({});\n\n", names.join(", ")));
            } else {
                out.push_str(&p.text);
            }
        }
        without_empty(out)
    }

    /// Puts back the implementations that errors of rustc ask for; false where all are back already.
    pub fn restore<'a>(&mut self, errors: impl Iterator<Item = &'a str>) -> bool {
        let errors: Vec<&str> = errors.collect();
        let missing = |error: &str, of: &str| match of {
            "IntoIterator" => error.contains("is not an iterator"),
            "Index" => error.contains("cannot index into"),
            "PartialEq" => error.contains("operation `==`") || error.contains("operation `!=`"),
            "Copy" | "Clone" => error.contains("move"),
            "Default" => error.contains("named `default`"),
            _ => false,
        };
        type Test<'t> = &'t dyn Fn(&str, &str, &str) -> bool;
        // The nearest that some error names; what it does not say comes back whole.
        let tests: [Test; 4] = [
            &|error, of, on| {
                error.lines().any(|l| mentions(l, of) && l.contains(on))
                    || missing(error, of) && error.contains(on)
                    || mentions(error, of) && receiver(error).is_some_and(|r| is_for(on, r))
            },
            &|error, of, _| mentions(error, of) || missing(error, of),
            &|_, of, _| of == "Clone" || of == "Copy",
            &|_, _, _| true,
        ];
        for test in tests {
            let mut back = Vec::new();
            for (i, p) in self.pieces.iter().enumerate() {
                if let Kind::Impl(of, on) = &p.kind
                    && !self.impls.contains(&i)
                    && errors.iter().any(|e| test(e, of, on))
                {
                    back.push(i);
                }
            }
            if !back.is_empty() {
                self.impls.extend(back);
                return true;
            }
        }
        false
    }
}

/// The type that an error says has no such method: `no method named `f` found for reference `&str``.
fn receiver(error: &str) -> Option<&str> {
    let first = error.lines().next()?.strip_prefix("no method named ")?;
    let of = first.split(" found for ").nth(1)?.split('`').nth(1)?;
    Some(of.trim_start_matches('&').trim_start_matches("mut "))
}

/// Whether an implementation for `on`, as `Library` writes it, is one for the type.
fn is_for(on: &str, ty: &str) -> bool {
    on.strip_prefix('`')
        .map_or_else(|| first_name(ty) == on && ty.starts_with(is_name), |c| ty.starts_with(c))
}

/// The items of a text or of a block, each with its comments and the empty line after it.
fn items(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        at += text[at..].len() - text[at..].trim_start_matches('\n').len();
        if text[at..].trim().is_empty() {
            return out;
        }
        let start = at;
        // Past the comments and attributes before it.
        while text[at..].trim_start().starts_with("//") || text[at..].trim_start().starts_with("#[") {
            at += text[at..].find('\n').map_or(text.len() - at, |i| i + 1);
        }
        at = if at < text.len() { end_of(text, at) } else { at };
        out.push(&text[start..at]);
    }
}

/// An item without the comments and attributes before it.
fn code_of(item: &str) -> &str {
    let mut rest = item.trim_start();
    while rest.starts_with("//") || rest.starts_with("#[") {
        rest = rest.find('\n').map_or("", |i| &rest[i + 1..]).trim_start();
    }
    rest
}

/// The name that an item gives something.
fn named(code: &str) -> Option<&str> {
    let code = code.trim_start_matches("pub(crate) ").trim_start_matches("pub ");
    if let Some(inside) = code.strip_prefix("thread_local!") {
        return inside.split_once("static ").map(|x| first_name(x.1));
    }
    if let Some(name) = code.strip_prefix("use ").and_then(|c| c.trim_end().strip_suffix(';')) {
        return (!name.contains("::")).then_some(name);
    }
    ["fn ", "const ", "struct ", "enum ", "type ", "trait ", "static ", "macro_rules! "]
        .iter()
        .find_map(|word| code.strip_prefix(word))
        .map(first_name)
}

fn after_generics(text: &str) -> &str {
    if !text.starts_with('<') {
        return text;
    }
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if !text[..i].ends_with(['-', '=']) => {
                depth -= 1;
                if depth == 0 {
                    return &text[i + 1..];
                }
            }
            _ => {}
        }
    }
    text
}

/// Where the item starts and ends whose name is at `place`.
pub fn item(text: &str, place: usize) -> (usize, usize) {
    let mut start = text[..place].rfind('\n').map_or(0, |i| i + 1);
    let end = end_of(text, start);
    while start > 0 {
        let above = text[..start - 1].rfind('\n').map_or(0, |i| i + 1);
        let line = text[above..start].trim_start();
        if !line.starts_with("///") && !line.starts_with("#[") {
            break;
        }
        start = above;
    }
    (start, end)
}

/// The blocks with the functions of the type whose name is at `place`, and its implementations of
/// traits. There are none where the name is not that of a type.
pub fn blocks_of(text: &str, place: usize) -> Vec<(usize, usize)> {
    let line = text[..place].rfind('\n').map_or(0, |i| i + 1);
    if text[line..place].starts_with(' ')
        || !text[line..place].ends_with("struct ") && !text[line..place].ends_with("enum ")
    {
        return Vec::new();
    }
    let name = first_name(&text[place..]);
    let mut out = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let Some(rest) = line.strip_prefix("impl") else { continue };
        let head = after_generics(rest);
        let on = head.split_once(" for ").map_or(head, |x| x.1).trim_start();
        if on.starts_with(is_name) && first_name(on) == name {
            out.push(item(text, start));
        }
    }
    out
}

/// What to take out for a name that is imported and not used: the whole line, or the name in a list.
pub fn import(text: &str, start: usize, end: usize) -> (usize, usize) {
    let line = text[..start].rfind('\n').map_or(0, |i| i + 1);
    if !text[line..start].contains('{') {
        return (line, text[end..].find('\n').map_or(text.len(), |i| end + i + 1));
    }
    if text[end..].starts_with(", ") {
        (start, end + 2)
    } else {
        (start - text[..start].ends_with(", ") as usize * 2, end)
    }
}

/// The text without the blocks for a type's functions that have none.
pub fn without_empty(mut text: String) -> String {
    let mut at = 0;
    while let Some(i) = text[at..].find("impl") {
        let start = at + i;
        at = start + 4;
        if start > 0 && !text[..start].ends_with('\n') {
            continue;
        }
        let Some(open) = text[start..].find('{').map(|i| start + i) else { break };
        let end = end_of(&text, start);
        if !text[start..open].contains(" for ") && text[open + 1..end].trim() == "}" {
            text.replace_range(start..end, "");
            at = start;
        }
    }
    text
}

/// The end of the item that starts at `start`, with the empty line after it.
fn end_of(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => {
                depth -= 1;
                if depth == 0 && bytes[i] == b'}' {
                    break;
                }
            }
            b';' if depth == 0 => break,
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            // A character, not a lifetime.
            b'\'' => {
                if bytes.get(i + 1) == Some(&b'\\') {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'\'' {
                        i += 1;
                    }
                } else if let Some(c) = text[i + 1..].chars().next()
                    && bytes.get(i + 1 + c.len_utf8()) == Some(&b'\'')
                {
                    i += 1 + c.len_utf8();
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let mut end = (i + 1).min(text.len());
    while end < text.len() && bytes[end] == b'\n' && end < i + 3 {
        end += 1;
    }
    end
}

/// Puts what is used of one module into one line: `use std::hash::{Hash, Hasher};`.
pub fn merged(text: &str) -> String {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut rest = String::new();
    for line in text.split_inclusive('\n') {
        let path = line.strip_prefix("use ").and_then(|l| l.trim_end().strip_suffix(';'));
        match path.and_then(|p| p.rsplit_once("::")) {
            Some((module, name)) if !name.contains(['{', '}', '*']) && !module.contains('{') => {
                // `std::fmt` and `std::fmt::Display` are `std::fmt::{self, Display}`.
                let whole = format!("{module}::{name}");
                if let Some(g) = groups.iter_mut().find(|g| g.0 == whole) {
                    g.1.insert(0, "self".into());
                } else if let Some(g) = groups.iter_mut().find(|g| g.0 == module) {
                    g.1.push(name.into());
                } else if text.contains(&format!("use {whole}::")) {
                    groups.push((whole, vec!["self".into()]));
                } else {
                    groups.push((module.into(), vec![name.into()]));
                }
            }
            _ => rest.push_str(line),
        }
    }
    let mut uses = String::new();
    for (module, mut names) in groups {
        names.sort_by_key(|n| (n != "self", n.clone()));
        uses.push_str(&match &names[..] {
            [one] => format!("use {module}::{one};\n"),
            _ => format!("use {module}::{{{}}};\n", names.join(", ")),
        });
    }
    // After the comment that the text starts with.
    let at = rest.find("\n\n").map_or(0, |i| i + 2);
    let (head, body) = rest.split_at(at);
    if uses.is_empty() { rest } else { format!("{head}{uses}\n{}", body.trim_start_matches('\n')) }
}
