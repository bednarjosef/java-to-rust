//! Functions of one type that do the same, word for word: the program had several ways to make a thing
//! or to ask for it, and what told them apart is gone. One of them does for all.

use super::edits::{At, Edits, at};
use super::syntax::{parsed, type_name};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;

/// How many lines a function's body has at least that says what it does by more than its name.
const LONG: usize = 5;

/// The program without the others.
pub fn merged(text: &str) -> Option<String> {
    let handed = handed_on(text);
    alike(handed.as_deref().unwrap_or(text)).or(handed)
}

/// A function that gives values to the parameters of another one, and then does what that does, calls
/// it: `Self::with_size(DEFAULT_SIZE)`.
fn handed_on(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut any = false;
    for item in &file.items {
        let syn::Item::Impl(i) = item else { continue };
        let functions = i.items.iter().filter_map(|f| match f {
            syn::ImplItem::Fn(f) if f.sig.receiver().is_none() && f.sig.generics.params.is_empty() => Some(f),
            _ => None,
        });
        let functions: Vec<&syn::ImplItemFn> = functions.collect();
        for f in &functions {
            let call = functions.iter().find_map(|g| hands_on(text, f, g));
            if let Some(call) = call {
                edits.instead(at(&f.block), format!("{{\n{call}\n}}"));
                any = true;
            }
        }
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

/// The call of `g` that is all that `f` does.
fn hands_on(text: &str, f: &syn::ImplItemFn, g: &syn::ImplItemFn) -> Option<String> {
    let names = |f: &syn::ImplItemFn| -> Option<Vec<(String, String)>> {
        let mut inputs = f.sig.inputs.iter();
        inputs.try_fold(Vec::new(), |mut all, p| {
            let syn::FnArg::Typed(p) = p else { return None };
            let syn::Pat::Ident(name) = &*p.pat else { return None };
            all.push((name.ident.to_string(), p.ty.to_token_stream().to_string()));
            Some(all)
        })
    };
    let (own, wanted) = (names(f)?, names(g)?);
    let mut given: HashMap<String, &str> = HashMap::new();
    let mut rest = &f.block.stmts[..];
    while let [syn::Stmt::Local(l), more @ ..] = rest
        && let syn::Pat::Ident(name) = &l.pat
        && let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none())
        && wanted.iter().any(|(n, _)| name.ident == n)
    {
        given.insert(name.ident.to_string(), &text[at(&*init.expr)]);
        rest = more;
    }
    let same = |a: &[syn::Stmt], b: &[syn::Stmt]| {
        let code = |s: &[syn::Stmt]| s.iter().map(|s| s.to_token_stream().to_string()).collect::<Vec<_>>();
        code(a) == code(b)
    };
    let out = |f: &syn::ImplItemFn| f.sig.output.to_token_stream().to_string();
    if given.is_empty() || g.block.stmts.len() < 2 || out(f) != out(g) || !same(rest, &g.block.stmts) {
        return None;
    }
    let args = wanted.iter().map(|p| match given.get(&p.0) {
        Some(value) => Some((*value).to_string()),
        None => own.contains(p).then(|| p.0.clone()),
    });
    Some(format!("Self::{}({})", g.sig.ident, args.collect::<Option<Vec<_>>>()?.join(", ")))
}

/// The program with one of the functions that do the same.
fn alike(text: &str) -> Option<String> {
    let file = parsed(text)?;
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
    let mut types: HashSet<String> = HashSet::new();
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
    types.extend(words.filter(|w| w.starts_with(|c: char| c.is_uppercase())).map(str::to_lowercase));
    let mut edits = Edits::new(text);
    let mut names: HashMap<String, String> = HashMap::new();
    let mut gone: Vec<At> = Vec::new();
    for (_, mut functions) in alike.into_iter().filter(|(_, f)| f.len() > 1) {
        functions.sort_by_key(|(name, whole)| (name.len(), whole.start));
        let (kept, _) = functions.remove(0);
        for (name, whole) in functions {
            let long = text[whole.clone()].lines().count() >= LONG + 2;
            let more = name.strip_prefix(kept.as_str()).and_then(|more| more.strip_prefix('_'));
            let longer = more.is_some_and(|more| more.starts_with("with_"));
            // `add_bug`, where `add` was there for objects of several classes that are one type now.
            let of_type =
                more.is_some_and(|more| *more != *"string" && types.contains(&more.replace('_', "")));
            // A short name may be one of the library's, too.
            let own = of_type || (long || longer) && name.matches('_').count() > 1;
            if own && named[&name] == 1 {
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
    fn what_another_one_does_is_left_to_it() {
        let text = "impl Stack {\nfn new() -> Self {\nlet size = SIZE;\nassert!(size > 0);\nSelf { size, all: vec![0; size] }\n}\n
fn with_size(size: usize) -> Self {\nassert!(size > 0);\nSelf { size, all: vec![0; size] }\n}\n}\n";
        let new = "impl Stack {\nfn new() -> Self {\nSelf::with_size(SIZE)\n}\n
fn with_size(size: usize) -> Self {\nassert!(size > 0);\nSelf { size, all: vec![0; size] }\n}\n}\n";
        assert_eq!(merged(text).as_deref(), Some(new));
        assert_eq!(merged(&text.replacen("size > 0", "size > 1", 1)), None);
    }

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
