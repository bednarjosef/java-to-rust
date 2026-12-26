//! Functions of one type that do the same, word for word: the program had several ways to make a thing
//! or to ask for it, and what told them apart is gone. One of them does for all.

use super::edits::{At, Edits, at};
use super::syntax::type_name;
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;

/// How many lines a function's body has at least that says what it does by more than its name.
const LONG: usize = 5;

/// The program without the others.
pub fn merged(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    // The functions by the type they are of, and by all that they are but for their names.
    let mut alike: HashMap<(String, String), Vec<(String, At)>> = HashMap::new();
    let mut named: HashMap<String, usize> = HashMap::new();
    let mut add = |of: &str, sig: &syn::Signature, whole: At, code: &dyn ToTokens, of_trait: bool| {
        *named.entry(sig.ident.to_string()).or_default() += 1;
        if !of_trait {
            let mut sig = sig.clone();
            let same = syn::Ident::new("same", sig.ident.span());
            let name = std::mem::replace(&mut sig.ident, same);
            let all = format!("{} {}", sig.to_token_stream(), code.to_token_stream());
            alike.entry((of.to_string(), all)).or_default().push((name.to_string(), whole));
        }
    };
    for item in &file.items {
        match item {
            syn::Item::Fn(f) => add("", &f.sig, at(f), &f.block, false),
            syn::Item::Impl(i) => {
                let of = type_name(&i.self_ty).unwrap_or_default();
                for f in &i.items {
                    if let syn::ImplItem::Fn(f) = f {
                        add(&of, &f.sig, at(f), &f.block, i.trait_.is_some());
                    }
                }
            }
            _ => {}
        }
    }
    let mut edits = Edits::new(text);
    let mut names: HashMap<String, String> = HashMap::new();
    let mut gone: Vec<At> = Vec::new();
    for (_, mut functions) in alike.into_iter().filter(|(_, f)| f.len() > 1) {
        functions.sort_by_key(|(name, whole)| (name.len(), whole.start));
        let (kept, _) = functions.remove(0);
        for (name, whole) in functions {
            let long = text[whole.clone()].lines().count() >= LONG + 2;
            let longer = name.strip_prefix(kept.as_str()).is_some_and(|more| more.starts_with("_with_"));
            // A short name may be one of the library's, too.
            if (long || longer) && named[&name] == 1 && name.matches('_').count() > 1 {
                edits.without(whole.clone());
                gone.push(whole);
                names.insert(name, kept.clone());
            }
        }
    }
    let mut others = HashSet::new();
    let mut found = Vec::new();
    calls(file.to_token_stream(), &names, &mut found, &mut others);
    if names.is_empty() || names.keys().any(|n| others.contains(n)) {
        return None;
    }
    for (part, name) in found {
        if gone.iter().any(|g| g.contains(&part.start)) {
            continue;
        }
        edits.instead(part, names[&name].clone());
    }
    Some(edits.rendered(&(0..text.len())))
}

/// Where the functions are called or named, and which of the names stand for something else, too.
fn calls(
    code: TokenStream,
    names: &HashMap<String, String>,
    found: &mut Vec<(At, String)>,
    others: &mut HashSet<String>,
) {
    let mut before = String::new();
    let mut code = code.into_iter().peekable();
    while let Some(t) = code.next() {
        let now = t.to_string();
        match &t {
            TokenTree::Group(g) => calls(g.stream(), names, found, others),
            TokenTree::Ident(_) if names.contains_key(&now) && before != "fn" => {
                let given = matches!(code.peek(), Some(TokenTree::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Parenthesis);
                if given || before == ":" {
                    found.push((at(&t), now.clone()));
                } else {
                    others.insert(now.clone());
                }
            }
            _ => {}
        }
        before = if matches!(t, TokenTree::Group(_)) { String::new() } else { now };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_function_does_for_those_that_do_the_same() {
        let text = "struct World {\nvalues: Vec<i32>,\n}\n
impl World {
fn add(&mut self, value: i32) {
self.values.push(value);
}\n
fn add_with_value_only(&mut self, value: i32) {
self.values.push(value);
}\n
fn none_of_these(&self) -> bool {
false
}\n
fn nothing_like_that(&self) -> bool {
false
}
}\n
fn main() {
let mut world = World { values: Vec::new() };
world.add(1);
world.add_with_value_only(2);
println!(\"{}\", world.none_of_these() || world.nothing_like_that());
}\n";
        let new = merged(text).unwrap();
        assert_eq!(new.matches("fn add").count(), 1);
        assert!(new.contains("world.add(1);\nworld.add(2);"));
        assert!(new.contains("fn none_of_these") && new.contains("fn nothing_like_that"));
    }
}
