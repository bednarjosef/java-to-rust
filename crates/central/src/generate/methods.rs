//! What works on the objects that a program shares is a method of all that is shared:
//! `world.hit(unit, 3)`, with `self.units[unit]` in it, for `unit.hit(3, world)`.

mod walk;

use super::edits::{At, at};
use super::ids::Pool;
use super::snake;
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{HashMap, HashSet};
use walk::Walk;
pub use walk::{arguments, bare, is_name};

/// Between the name of a method that objects have by their ids, and the type of the ids: it tells
/// which method a call is for until the program is done.
pub const MARK: char = 'ǃ';

/// The text without those marks, and what comes after them.
pub fn unmarked(text: &str) -> String {
    let mut parts = text.split(MARK);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let end = part.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(part.len());
        out.push_str(&part[end..]);
    }
    out
}

/// What a function has the object from that it is a method of.
#[derive(Clone, Copy, PartialEq)]
enum How {
    /// `self` is the object's id.
    Id(usize),
    /// `self` is the object itself, in the list of all of its type.
    Object(usize),
    /// It has no such object.
    Alone,
}

/// A function that is given all that the program shares.
struct Function {
    how: How,
    /// The type whose `impl` it is in, if any.
    of: String,
    name: String,
    /// Whether it changes what is shared.
    changes: bool,
    ident: At,
    params: At,
    body: At,
    /// Its other parameters, with what they are called.
    rest: Vec<(String, At)>,
    /// What it takes instead of the parameter for all that is shared.
    receiver: String,
    /// The type that it gives, and what an object is called whose id that is.
    gives: String,
    made: Option<String>,
    /// The names in it.
    words: HashSet<String>,
    /// What it is called as a method, and what the object and its id are called in it.
    method: String,
    id: String,
    object: String,
}

impl Function {
    fn key(&self) -> String {
        format!("{}::{}", self.of, self.name)
    }

    fn pool(&self) -> Option<usize> {
        match self.how {
            How::Id(i) | How::Object(i) => Some(i),
            How::Alone => None,
        }
    }
}

/// The program with its functions as methods of what is shared, but for `stay`, and the key of the
/// function that each of the methods was.
pub fn of_world(
    text: &str,
    pools: &[Pool],
    stay: &HashSet<String>,
    root: Option<&str>,
) -> Option<(String, HashMap<String, String>)> {
    if !text.contains("struct World {") {
        return None;
    }
    let file = syn::parse_file(text).ok()?;
    let mut stay = stay.clone();
    loop {
        let mut functions = found(&file, pools, &stay);
        if functions.is_empty() {
            return None;
        }
        named(&mut functions, pools, root.map_or_else(HashSet::new, |r| methods_of(&file, r)));
        let mut walk = Walk::new(text, &file, &functions, pools);
        walk.file(&file);
        if walk.lost {
            return None;
        }
        if walk.bad.is_empty() {
            let out = walk.written(&file);
            let keys = functions.iter().map(|f| (f.method.clone(), f.key())).collect();
            return Some((out, keys));
        }
        stay.extend(walk.bad.iter().map(|i| functions[*i].key()));
    }
}

pub fn type_name(ty: &syn::Type) -> Option<String> {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

/// How a function takes all that is shared: whether it changes it, and the borrow as `self`'s.
pub fn takes_world(input: Option<&syn::FnArg>) -> Option<(bool, String)> {
    let Some(syn::FnArg::Typed(p)) = input else { return None };
    let syn::Pat::Ident(name) = &*p.pat else { return None };
    let syn::Type::Reference(r) = &*p.ty else { return None };
    if name.ident != "world" || type_name(&r.elem)? != "World" {
        return None;
    }
    let lifetime = r.lifetime.as_ref().map(|l| format!("{l} ")).unwrap_or_default();
    let changes = r.mutability.is_some();
    Some((changes, format!("&{lifetime}{}self", if changes { "mut " } else { "" })))
}

fn found(file: &syn::File, pools: &[Pool], stay: &HashSet<String>) -> Vec<Function> {
    let mut out = Vec::new();
    let mut add = |of: &str, sig: &syn::Signature, block: &syn::Block| {
        let Some((changes, receiver)) = takes_world(sig.inputs.last()) else { return };
        let how = match sig.inputs.first() {
            Some(syn::FnArg::Receiver(r)) if r.reference.is_none() => {
                pools.iter().position(|p| p.id == of).map(How::Id)
            }
            Some(syn::FnArg::Receiver(r)) if r.mutability.is_none() => {
                pools.iter().position(|p| p.of == of).map(How::Object)
            }
            Some(syn::FnArg::Receiver(_)) => None,
            _ => Some(How::Alone),
        };
        let Some(how) = how else { return };
        let own = usize::from(how != How::Alone);
        let rest = sig.inputs.iter().skip(own).take(sig.inputs.len() - 1 - own).map(|p| {
            let name = match p {
                syn::FnArg::Typed(t) => match &*t.pat {
                    syn::Pat::Ident(i) => i.ident.to_string(),
                    _ => "given".to_string(),
                },
                syn::FnArg::Receiver(_) => "this".to_string(),
            };
            (name, at(p))
        });
        let mut words = HashSet::new();
        names_in(sig.inputs.to_token_stream(), &mut words);
        names_in(block.to_token_stream(), &mut words);
        let paren = sig.paren_token.span;
        let function = Function {
            how,
            of: of.to_string(),
            name: sig.ident.to_string(),
            changes,
            ident: at(&sig.ident),
            params: paren.open().byte_range().end..paren.close().byte_range().start,
            body: at(block),
            rest: rest.collect(),
            receiver,
            gives: sig.output.to_token_stream().to_string(),
            words,
            made: None,
            method: String::new(),
            id: String::new(),
            object: String::new(),
        };
        if !stay.contains(&function.key()) {
            out.push(function);
        }
    };
    for item in &file.items {
        match item {
            syn::Item::Fn(f) if f.sig.ident != "main" => add("", &f.sig, &f.block),
            syn::Item::Impl(i) if i.trait_.is_none() => {
                let of = type_name(&i.self_ty).unwrap_or_default();
                for f in &i.items {
                    if let syn::ImplItem::Fn(f) = f {
                        add(&of, &f.sig, &f.block);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The names that the code has on their own: those of fields and methods are something else's.
pub fn names_in(code: TokenStream, out: &mut HashSet<String>) {
    let mut part = false;
    for t in code {
        let before = part;
        part = false;
        match t {
            TokenTree::Group(g) => names_in(g.stream(), out),
            TokenTree::Ident(i) if !before => _ = out.insert(i.to_string()),
            TokenTree::Punct(p) => part = p.as_char() == '.',
            TokenTree::Literal(l) => {
                // `{name}` in a text that is filled in.
                for inside in l.to_string().split('{').skip(1) {
                    let end = inside.find(|c: char| !c.is_alphanumeric() && c != '_');
                    out.insert(inside[..end.unwrap_or(inside.len())].to_string());
                }
            }
            TokenTree::Ident(_) => {}
        }
    }
}

/// What an object of each list is called: the last word of its type, if that tells them apart.
fn nouns(pools: &[Pool]) -> Vec<String> {
    let whole: Vec<String> = pools.iter().map(|p| snake(&p.of)).collect();
    let last = |w: &String| w.rsplit('_').next().unwrap_or_default().to_string();
    let one = |w: &String| {
        let short = last(w);
        let clear = short.chars().all(|c| c.is_ascii_lowercase()) && snake(&short) == short;
        let only = whole.iter().filter(|o| last(o) == short).count() == 1;
        if clear && only { short } else { w.clone() }
    };
    whole.iter().map(one).collect()
}

/// What the methods of a type are called.
fn methods_of(file: &syn::File, of: &str) -> HashSet<String> {
    let own = file.items.iter().filter_map(|i| match i {
        syn::Item::Impl(i) if type_name(&i.self_ty).is_some_and(|n| n == of) => Some(&i.items),
        _ => None,
    });
    own.flatten()
        .filter_map(|f| match f {
            syn::ImplItem::Fn(f) => Some(f.sig.ident.to_string()),
            _ => None,
        })
        .collect()
}

/// Names the methods, but not like one that is `taken` already.
fn named(functions: &mut [Function], pools: &[Pool], mut taken: HashSet<String>) {
    let nouns = nouns(pools);
    let own: HashSet<String> = functions
        .iter()
        .filter(|f| f.how != How::Alone)
        .map(|f| f.name.split(MARK).next().unwrap_or_default().to_string())
        .collect();
    let base = |f: &Function| {
        let name = f.name.split(MARK).next().unwrap_or_default();
        let made = pools.iter().position(|p| f.gives.split(' ').any(|w| w == p.id));
        match (name.strip_prefix("new"), f.how) {
            (Some(rest), How::Alone) if !f.of.is_empty() && (rest.is_empty() || rest.starts_with('_')) => {
                let noun = made.map_or_else(|| snake(&f.of), |i| nouns[i].clone());
                let what = if rest.is_empty() || rest.starts_with("_with_") {
                    format!("_{noun}{rest}")
                } else {
                    rest.to_string()
                };
                // What an object does with another one can be called the same.
                let verb = if made.is_some() && !own.contains(&format!("add{what}")) { "add" } else { "new" };
                format!("{verb}{what}")
            }
            _ => name.to_string(),
        }
    };
    let bases: Vec<String> = functions.iter().map(base).collect();
    for (i, f) in functions.iter_mut().enumerate() {
        let noun = f.pool().map_or_else(|| snake(&f.of), |i| nouns[i].clone());
        let several = bases.iter().filter(|b| **b == bases[i]).count() > 1 || taken.contains(&bases[i]);
        let whole = if several && !noun.is_empty() && !bases[i].ends_with(&noun) {
            format!("{}_{noun}", bases[i].trim_end_matches('_'))
        } else {
            bases[i].clone()
        };
        let mut name = whole.clone();
        let mut n = 2;
        while !taken.insert(name.clone()) {
            name = format!("{whole}_{n}");
            n += 1;
        }
        f.method = name;
        f.made = pools.iter().position(|p| f.gives.split(' ').any(|w| w == p.id)).map(|i| nouns[i].clone());
        let free = |names: [String; 4]| {
            names.into_iter().find(|n| !f.words.contains(n)).unwrap_or_else(|| "the_id".to_string())
        };
        let id = free([noun.clone(), "id".into(), format!("{noun}_id"), format!("{noun}_index")]);
        let object = free([noun.clone(), "this".into(), format!("this_{noun}"), format!("{noun}_there")]);
        (f.id, f.object) = match f.how {
            How::Object(_) if object == id => ("id".to_string(), object),
            _ => (id, object),
        };
        if matches!(f.how, How::Object(_)) && f.words.contains("id") {
            f.id = format!("{noun}_id");
        }
    }
}
