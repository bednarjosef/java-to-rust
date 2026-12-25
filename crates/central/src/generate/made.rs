//! The constructors of a type whose objects are of several kinds. Those that differ in nothing but
//! the kind are one, which is told the kind: `Piece::new(PieceKind::Rook, color)`.

use super::Written;

/// A function that only names the fields of the object it makes.
struct Maker<'a> {
    /// The text of the function without its marks, as it is in the program.
    text: &'a str,
    name: &'a str,
    params: &'a str,
    /// The kind, and what is in the other fields.
    kind: &'a str,
    fields: &'a str,
}

fn maker<'a>(text: &'a str, of: &str) -> Option<Maker<'a>> {
    let start = text.find("fn ")?;
    let text = &text[start..];
    let end = text.find("\n}\n")? + 3;
    let text = &text[..end];
    let (name, rest) = text.strip_prefix("fn ")?.split_once('(')?;
    let (params, rest) = rest.split_once(&format!(") -> {of} {{\n{of} {{ kind: {of}Kind::"))?;
    let given = rest.strip_suffix(" }\n}\n")?;
    let (kind, fields) = given.split_once(", ").unwrap_or((given, ""));
    let plain = |s: &str| s.chars().all(|c| c.is_alphanumeric() || c == '_');
    let fine = name.starts_with("new_") && plain(name) && plain(kind) && !given.contains(['\n', '/']);
    fine.then_some(Maker { text, name, params, kind, fields })
}

impl Written {
    /// Makes one of the constructors that differ only in the kind, for each of the types.
    pub fn one_for_all_kinds(&mut self, types: &[String]) {
        let written = self;
        for of in types {
            let texts: Vec<String> = written.texts.iter().map(|(_, t)| t.clone()).collect();
            let makers: Vec<Maker> = texts.iter().filter_map(|t| maker(t, of)).collect();
            let Some(first) = makers.first() else { continue };
            let same = makers.iter().all(|m| (m.params, m.fields) == (first.params, first.fields));
            let within = |m: &Maker| format!("{of}::{}", m.name);
            let called = |m: &Maker| {
                let calls = written.main.matches(&format!("{}(", within(m))).count();
                calls == written.main.matches(&within(m)).count()
            };
            let taken = written.main.contains(&format!("{of}::new("));
            if makers.len() < 2
                || !same
                || taken
                || !makers.iter().all(called)
                || first.params.contains("kind")
            {
                continue;
            }
            // Longer names first: one can start with another.
            let mut names: Vec<(String, String)> = Vec::new();
            for m in &makers {
                let kind = format!("{of}Kind::{}", m.kind);
                names.push((format!("{}()", within(m)), format!("{of}::new({kind})")));
                names.push((format!("{}(", within(m)), format!("{of}::new({kind}, ")));
            }
            let one = |params: &str, fields: &str| {
                let list = |first: &str, rest: &str| {
                    if rest.is_empty() { first.to_string() } else { format!("{first}, {rest}") }
                };
                let (params, fields) = (list(&format!("kind: {of}Kind"), params), list("kind", fields));
                format!("fn new({params}) -> {of} {{\n{of} {{ {fields} }}\n}}\n")
            };
            let one = one(first.params, first.fields);
            let change = |text: &str| {
                let mut text = text.to_string();
                for (at, m) in makers.iter().enumerate() {
                    text = text.replace(m.text, if at == 0 { &one } else { "" });
                }
                names.iter().fold(text, |text, (from, to)| text.replace(from, to))
            };
            written.main = change(&written.main);
            for (k, text) in &mut written.texts {
                *text = change(text);
                if let Some(f) = written.functions.get_mut(k)
                    && makers.iter().any(|m| *f == within(m))
                {
                    *f = format!("{of}::new");
                }
            }
        }
    }
}
