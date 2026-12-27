//! A type stands with what is implemented for it, also when other types are in between, and has one
//! `impl` of its own.

use crate::generate::edits::{Edits, at};
use crate::generate::syntax::{names_in, parsed, type_name};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{ImplItem, Item};

/// An item with the comments before it.
struct Part {
    text: String,
    /// The type that it defines.
    defines: Option<String>,
    /// The type that it is implemented for, and whether that is all that it says.
    of: Option<(String, bool)>,
    /// What it speaks of, if it is a type.
    names: HashSet<String>,
    /// Whether it does something: a function or an `impl`.
    does: bool,
}

/// The program with each type next to its `impl`, if there is one elsewhere.
pub fn together(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut start = 0;
    let mut parts: Vec<Part> = Vec::new();
    for item in &file.items {
        let end = at(item).end;
        let text = text[start..end].trim_matches('\n').to_string();
        start = end;
        let (mut names, mut of) = (HashSet::new(), None);
        let defines = match item {
            Item::Struct(s) => Some(s.ident.to_string()),
            Item::Enum(e) => Some(e.ident.to_string()),
            _ => None,
        };
        if defines.is_some() {
            names_in(item.to_token_stream(), &mut names);
        }
        if let Item::Impl(i) = item
            && let Some(name) = type_name(&i.self_ty)
        {
            let own = i.trait_.is_none() && i.attrs.is_empty() && i.generics.params.is_empty();
            of = Some((name.clone(), own && i.self_ty.to_token_stream().to_string() == name));
        }
        let does = matches!(item, Item::Impl(_) | Item::Fn(_));
        parts.push(Part { text, defines, of, names, does });
    }
    let types: Vec<String> = parts.iter().filter_map(|p| p.defines.clone()).collect();
    let mut found = false;
    for name in &types {
        found |= merged(&mut parts, name);
        found |= moved(&mut parts, name);
    }
    if !found {
        return None;
    }
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        let short = |p: &Part| {
            !p.does && p.defines.is_none() && !p.text.contains("\n\n") && !p.text.starts_with("//")
        };
        let short = i > 0 && short(part) && short(&parts[i - 1]);
        // Lines such as `use` and `const` stand together where they did.
        let close = short && text.contains(&format!("{}\n{}", parts[i - 1].text, part.text));
        out.push_str(if i == 0 {
            ""
        } else if close {
            "\n"
        } else {
            "\n\n"
        });
        out.push_str(&part.text);
    }
    out.push_str(&text[start..]);
    Some(out)
}

/// Puts the methods of a type that are in several places in one.
fn merged(parts: &mut Vec<Part>, name: &str) -> bool {
    let own = |p: &Part| p.of.as_ref().is_some_and(|(of, plain)| *plain && of == name);
    let all: Vec<usize> = (0..parts.len()).filter(|i| own(&parts[*i])).collect();
    let [first, rest @ ..] = &all[..] else { return false };
    let mut more = String::new();
    for i in rest.iter().rev() {
        let text = &parts[*i].text;
        let Some(head) = text.strip_prefix(&format!("impl {name} {{\n")) else { continue };
        let Some(body) = head.strip_suffix("\n}") else { continue };
        more = format!("\n\n{body}{more}");
        parts.remove(*i);
    }
    let Some(head) = parts[*first].text.strip_suffix("\n}") else { return false };
    if more.is_empty() {
        return false;
    }
    parts[*first].text = format!("{head}{more}\n}}");
    true
}

/// Puts a type and its `impl`s next to each other, if things that do something are in between.
fn moved(parts: &mut Vec<Part>, name: &str) -> bool {
    let Some(own) = parts.iter().position(|p| p.defines.as_deref() == Some(name)) else { return false };
    let is_of = |p: &Part| p.of.as_ref().is_some_and(|(of, _)| of == name);
    let Some(first) = parts.iter().position(is_of).filter(|first| *first > own) else { return false };
    if !parts[own + 1..first].iter().any(|p| p.does) {
        return gathered(parts, first, &is_of);
    }
    let mut between = parts[own + 1..first].iter().filter_map(|p| p.defines.as_ref());
    if between.any(|t| parts[own].names.contains(t)) {
        // It is made of them, so that it comes after them, with the name of its number.
        let id = |p: &Part| p.text.starts_with(&format!("type {name}Id = "));
        let from = if own > 0 && id(&parts[own - 1]) { own - 1 } else { own };
        let all: Vec<Part> = parts.drain(from..=own).collect();
        let to = first - all.len();
        parts.splice(to..to, all);
    } else {
        let part = parts.remove(first);
        parts.insert(own + 1, part);
        gathered(parts, own + 1, &is_of);
    }
    true
}

/// Puts all else that is implemented for the type after the first of it.
fn gathered(parts: &mut Vec<Part>, first: usize, is_of: &dyn Fn(&Part) -> bool) -> bool {
    let mut to = first + 1;
    let mut found = false;
    for i in first + 1..parts.len() {
        if is_of(&parts[i]) {
            found |= i > to;
            let part = parts.remove(i);
            parts.insert(to, part);
            to += 1;
        }
    }
    found
}

/// The program with the functions that make a thing of a type before those that are asked of one.
pub fn made_first(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for item in &file.items {
        let Item::Impl(i) = item else { continue };
        let makes = |f: &ImplItem| match f {
            ImplItem::Fn(f) => {
                f.sig.receiver().is_none()
                    && matches!(&f.sig.output, syn::ReturnType::Type(_, t) if makes_self(t))
            }
            ImplItem::Const(_) | ImplItem::Type(_) => true,
            _ => false,
        };
        let is_first: Vec<bool> = i.items.iter().map(makes).collect();
        if i.trait_.is_some() || is_first.is_sorted_by(|a, b| a >= b) {
            continue;
        }
        // Each with the comments before it.
        let mut start = i.brace_token.span.open().byte_range().end;
        let mut parts = Vec::new();
        for f in &i.items {
            let end = at(f).end;
            parts.push(text[start..end].trim_matches('\n'));
            start = end;
        }
        let of = |first: bool| parts.iter().zip(&is_first).filter(move |p| *p.1 == first).map(|p| *p.0);
        let sorted: Vec<&str> = of(true).chain(of(false)).collect();
        let all = i.brace_token.span.open().byte_range().end..start;
        edits.put(all, format!("\n{}", sorted.join("\n\n")));
        found = true;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Whether it is `Self`, also with an error or if there is one.
fn makes_self(t: &syn::Type) -> bool {
    let syn::Type::Path(p) = t else { return false };
    let Some(last) = p.path.segments.last() else { return false };
    let first = match &last.arguments {
        syn::PathArguments::AngleBracketed(all) => all.args.first(),
        _ => None,
    };
    last.ident == "Self"
        || ["Option", "Result"].iter().any(|n| last.ident == n)
            && matches!(first, Some(syn::GenericArgument::Type(t)) if makes_self(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINT: &str = "struct Point {\n    x: i32,\n}";
    const NEW: &str = "impl Point {\n    fn new() -> Self {\n        Self { x: 1 }\n    }\n}";
    const LINE: &str = "struct Line {\n    from: Point,\n}";
    const LENGTH: &str = "impl Line {\n    fn length(&self) -> i32 {\n        self.from.x\n    }\n}";

    #[test]
    fn a_type_stands_with_its_methods() {
        let text =
            format!("use a::B;\nuse c::D;\n\n{LINE}\n\n{POINT}\n\n{NEW}\n\n{LENGTH}\n\nfn main() {{}}\n");
        let new =
            format!("use a::B;\nuse c::D;\n\n{POINT}\n\n{NEW}\n\n{LINE}\n\n{LENGTH}\n\nfn main() {{}}\n");
        assert_eq!(together(&text), Some(new));
        let shown = "impl fmt::Display for Point {}";
        let text = format!("{POINT}\n\n{NEW}\n\n{LINE}\n\n{shown}\n\nfn main() {{}}\n");
        let gathered = format!("{POINT}\n\n{NEW}\n\n{shown}\n\n{LINE}\n\nfn main() {{}}\n");
        assert_eq!(together(&text), Some(gathered));
        let text = format!("{POINT}\n\n{LINE}\n\n{LENGTH}\n\n{NEW}\n\nfn main() {{}}\n");
        let new = format!("{POINT}\n\n{NEW}\n\n{LINE}\n\n{LENGTH}\n\nfn main() {{}}\n");
        assert_eq!(together(&text), Some(new.clone()));
        assert_eq!(together(&new), None);
    }

    #[test]
    fn who_makes_a_thing_comes_first() {
        let get = "    fn get(&self) -> i32 {\n        self.x\n    }";
        let new = "    // One.\n    fn new(x: i32) -> Option<Self> {\n        Some(Self { x })\n    }";
        let text = format!("impl A {{\n    const B: i32 = 1;\n\n{get}\n\n{new}\n}}\n");
        let first = format!("impl A {{\n    const B: i32 = 1;\n\n{new}\n\n{get}\n}}\n");
        assert_eq!(made_first(&text), Some(first.clone()));
        assert_eq!(made_first(&first), None);
    }

    #[test]
    fn a_type_has_one_block_of_methods() {
        let more = "impl Point {\n    fn y(&self) -> i32 {\n        2\n    }\n}";
        let text = format!("{POINT}\n\n{NEW}\n\nfn main() {{}}\n\n{more}\n");
        let all = NEW.strip_suffix("\n}").unwrap();
        let more = more.strip_prefix("impl Point {\n").unwrap();
        assert_eq!(together(&text), Some(format!("{POINT}\n\n{all}\n\n{more}\n\nfn main() {{}}\n")));
    }
}
