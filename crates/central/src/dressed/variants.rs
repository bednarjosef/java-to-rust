//! A variant with one part does without a name for it, `Num(i32)`, unless the name says what the
//! number is: `Expired { minutes: i32 }`.

use crate::generate::edits::{Edits, at};
use crate::generate::snake;
use crate::generate::syntax::{parsed, type_name};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use quote::ToTokens;
use syn::{Fields, GenericArgument, Item, PathArguments, Type};

/// Names of a value that say no more than that it is one.
const VAGUE: [&str; 34] = [
    "arg",
    "body",
    "char",
    "character",
    "child",
    "children",
    "code",
    "content",
    "data",
    "digit",
    "element",
    "elements",
    "error",
    "expr",
    "id",
    "index",
    "inner",
    "it",
    "item",
    "items",
    "list",
    "message",
    "name",
    "node",
    "num",
    "number",
    "operand",
    "outer",
    "reason",
    "symbol",
    "text",
    "val",
    "value",
    "values",
];

/// The program with such variants, if it has any.
pub fn plain(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut plain: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut edits = Edits::new(text);
    let open = file
        .items
        .iter()
        .any(|i| matches!(i, Item::Use(u) if u.to_token_stream().to_string().contains("* ")));
    if open {
        return None;
    }
    for item in &file.items {
        let Item::Enum(e) = item else { continue };
        let single = e.variants.iter().filter_map(|v| match &v.fields {
            Fields::Named(f) if f.named.len() == 1 => Some((v, &f.named[0], f)),
            _ => None,
        });
        let single: Vec<_> = single.collect();
        let vague = single.iter().filter(|(v, f, _)| {
            f.ident.as_ref().is_some_and(|name| says_nothing(&name.to_string(), &v.ident.to_string(), &f.ty))
        });
        // The variants of an enum look alike.
        let measured = e.variants.iter().any(|v| {
            matches!(&v.fields, Fields::Named(f) if f.named.len() > 1 && f.named.iter().all(|f| is_number(&f.ty)))
        });
        if measured || vague.count() * 2 < single.len() {
            continue;
        }
        for (v, field, all) in single {
            let Some(name) = &field.ident else { continue };
            let ty = edits.text(&at(&field.ty)).to_string();
            let braces = at(&v.ident).end..all.brace_token.span.close().byte_range().end;
            edits.put(braces, format!("({ty})"));
            plain.entry(e.ident.to_string()).or_default().insert(v.ident.to_string(), name.to_string());
        }
    }
    if plain.is_empty() {
        return None;
    }
    let mut used = Used { plain: &plain, edits, lost: false };
    for item in &file.items {
        let own = match item {
            Item::Impl(i) => type_name(&i.self_ty),
            Item::Enum(_) => continue,
            _ => None,
        };
        used.look(item.to_token_stream(), own.as_deref());
    }
    (!used.lost).then(|| used.edits.rendered(&(0..text.len())))
}

/// Whether the name of a part says no more than the variant and its type do.
fn says_nothing(name: &str, variant: &str, ty: &Type) -> bool {
    let variant = snake(variant);
    let known: HashSet<&str> = variant.split('_').collect();
    name.len() < 3 || VAGUE.contains(&name) || name.split('_').any(|w| known.contains(w)) || !is_plain(ty)
}

/// Whether it is a number, such as the width of something.
fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.path.get_ident().is_some_and(|i| {
        let name = i.to_string();
        name.starts_with(['f', 'i', 'u']) && name.ends_with(|c: char| c.is_ascii_digit()) || name == "usize"
    }))
}

/// Whether it is a number, a text and the like, or a list of such: a type that does not say what it is of.
fn is_plain(ty: &Type) -> bool {
    match ty {
        Type::Reference(r) => is_plain(&r.elem),
        Type::Slice(s) => is_plain(&s.elem),
        Type::Array(a) => is_plain(&a.elem),
        Type::Tuple(t) => t.elems.iter().any(is_plain),
        Type::Path(p) => p.path.segments.last().is_some_and(|last| {
            let name = last.ident.to_string();
            name == "String"
                || name.starts_with(|c: char| c.is_ascii_lowercase())
                || matches!(&last.arguments, PathArguments::AngleBracketed(all) if all.args.iter().any(|a| {
                    matches!(a, GenericArgument::Type(t) if is_plain(t))
                }))
        }),
        _ => false,
    }
}

struct Used<'p, 't> {
    /// The enums, with those of their variants, and what their parts were called.
    plain: &'p HashMap<String, HashMap<String, String>>,
    edits: Edits<'t>,
    /// Whether one of them is used in a way that is not known.
    lost: bool,
}

impl Used<'_, '_> {
    /// Changes what the code, which may be of the type `own`, does with such variants.
    fn look(&mut self, code: TokenStream, own: Option<&str>) {
        let all: Vec<TokenTree> = code.into_iter().collect();
        for (i, t) in all.iter().enumerate() {
            if let TokenTree::Group(g) = t {
                self.look(g.stream(), own);
            }
            let TokenTree::Ident(of) = t else { continue };
            let of = if of == "Self" { own.unwrap_or_default().to_string() } else { of.to_string() };
            let Some(variants) = self.plain.get(&of) else { continue };
            let [TokenTree::Punct(a), TokenTree::Punct(b), TokenTree::Ident(v), rest @ ..] = &all[i + 1..]
            else {
                continue;
            };
            if a.as_char() != ':' || b.as_char() != ':' {
                continue;
            }
            let Some(name) = variants.get(&v.to_string()) else { continue };
            match rest.first() {
                Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => self.part(v, g, name),
                _ => self.lost = true,
            }
        }
    }

    fn part(&mut self, variant: &proc_macro2::Ident, g: &Group, name: &str) {
        let inside: Vec<TokenTree> = g.stream().into_iter().collect();
        let (from, to) = (at(variant).end, g.span_close().byte_range());
        let is_comma = |t: &TokenTree| matches!(t, TokenTree::Punct(p) if p.as_char() == ',');
        let inside =
            if inside.last().is_some_and(is_comma) { &inside[..inside.len() - 1] } else { &inside[..] };
        let place = |t: &TokenTree| t.span().byte_range();
        match inside {
            [TokenTree::Punct(a), TokenTree::Punct(b)] if a.as_char() == '.' && b.as_char() == '.' => {
                self.edits.put(from..to.end, "(_)");
            }
            [TokenTree::Ident(n), TokenTree::Punct(p), first, ..] if n == name && p.as_char() == ':' => {
                let last = inside.last().unwrap_or(first);
                self.edits.put(from..place(first).start, "(");
                self.edits.put(place(last).end..to.end, ")");
            }
            [first @ .., TokenTree::Ident(n)] if n == name && first.iter().all(is_word) => {
                let start = first.first().map_or(at(n).start, |t| place(t).start);
                self.edits.put(from..start, "(");
                self.edits.put(at(n).end..to.end, ")");
            }
            _ => self.lost = true,
        }
    }
}

/// Whether it is `ref` or `mut`.
fn is_word(t: &TokenTree) -> bool {
    matches!(t, TokenTree::Ident(i) if i == "ref" || i == "mut")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_with_one_part_has_no_name_for_it() {
        let text = "enum Node {\n    Num { value: i32 },\n    Neg { inner: Box<Node> },\n    Let { name: String, body: Box<Node> },\n}\n\n\
                    impl Node {\n    fn zero() -> Self {\n        Self::Num { value: 0 }\n    }\n}\n\n\
                    fn eval(n: &Node) -> i32 {\n    match n {\n        Node::Num { value } if *value > 0 => *value,\n        Node::Num { .. } => 0,\n        \
                    Node::Neg { inner: it } => -eval(it),\n        _ => i32::from(matches!(n, Node::Num { value: it } if *it == 1)),\n    }\n}\n";
        let new = "enum Node {\n    Num(i32),\n    Neg(Box<Node>),\n    Let { name: String, body: Box<Node> },\n}\n\n\
                   impl Node {\n    fn zero() -> Self {\n        Self::Num(0)\n    }\n}\n\n\
                   fn eval(n: &Node) -> i32 {\n    match n {\n        Node::Num(value) if *value > 0 => *value,\n        Node::Num(_) => 0,\n        \
                   Node::Neg(it) => -eval(it),\n        _ => i32::from(matches!(n, Node::Num(it) if *it == 1)),\n    }\n}\n";
        assert_eq!(plain(text).as_deref(), Some(new));
    }

    #[test]
    fn a_name_that_says_what_a_number_is_stays() {
        assert_eq!(plain("enum State {\n    Expired { minutes: i32 },\n}\n"), None);
        assert_eq!(plain("enum Shape {\n    Circle { r: f64 },\n    Rect { w: f64, h: f64 },\n}\n"), None);
    }
}
