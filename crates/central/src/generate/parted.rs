//! A method of what the program shares that only has to do with one part of it is a method of that
//! part: `self.clock.text()`, for a `text` that reads nothing but `self.clock`.

use super::edits::{At, Edits, at};
use super::syntax::{arguments, is_name, times, type_name};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Expr, ImplItemFn, Item, Member};

const WORLD: &str = "World";

/// What a method does with the object that it is of.
#[derive(Default)]
struct Uses {
    /// The fields that it goes on from, with the places of `self.field`.
    fields: Vec<(String, At)>,
    /// The methods that it calls.
    calls: HashSet<String>,
    /// How often it names the object for one of these.
    known: usize,
}

impl<'a> Visit<'a> for Uses {
    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        // `self.clock.minute`
        if let Expr::Field(part) = &*f.base
            && is_name(&part.base, "self")
            && let Member::Named(name) = &part.member
        {
            self.fields.push((name.to_string(), at(part)));
            self.known += 1;
        }
        visit::visit_expr_field(self, f);
    }

    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        if is_name(&c.receiver, "self") {
            self.calls.insert(c.method.to_string());
            self.known += 1;
        }
        visit::visit_expr_method_call(self, c);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// The calls of the methods `of` in the program, each with the place after what it is called on.
struct Calls<'n> {
    of: &'n HashMap<String, (String, String)>,
    /// The type whose method this is.
    within: String,
    found: Vec<(String, usize)>,
}

impl<'a> Visit<'a> for Calls<'_> {
    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        let name = c.method.to_string();
        let shared = is_name(&c.receiver, "world") || self.within == WORLD && is_name(&c.receiver, "self");
        if shared && self.of.contains_key(&name) {
            self.found.push((name, at(&*c.receiver).end));
        }
        visit::visit_expr_method_call(self, c);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// The program with such methods where they belong, and the functions that are not as they were.
/// `refused` are those of them that rustc has something against.
pub fn parted(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = syn::parse_file(text).ok()?;
    let structs: HashMap<String, &syn::ItemStruct> = file
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Struct(s) if s.generics.params.is_empty() => Some((s.ident.to_string(), s)),
            _ => None,
        })
        .collect();
    // The parts, by the fields that they are in, and the types.
    let parts: HashMap<String, String> = structs
        .get(WORLD)?
        .fields
        .iter()
        .filter_map(|f| Some((f.ident.as_ref()?.to_string(), text[at(&f.ty)].to_string())))
        .filter(|(_, ty)| {
            ty != WORLD && structs.get(ty).is_some_and(|s| matches!(s.fields, syn::Fields::Named(_)))
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    let impls: Vec<(&syn::ItemImpl, String)> = file
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Impl(i) => Some((i, type_name(&i.self_ty)?)),
            _ => None,
        })
        .collect();
    let word = |name: &str| syn::Ident::new(name, proc_macro2::Span::call_site());
    // What has a name with a type already.
    let mut taken: HashSet<(String, String)> = HashSet::new();
    let mut methods: Vec<&ImplItemFn> = Vec::new();
    for (i, of) in &impls {
        for f in &i.items {
            let syn::ImplItem::Fn(f) = f else { continue };
            taken.insert((of.clone(), f.sig.ident.to_string()));
            if of == WORLD && i.trait_.is_none() {
                methods.push(f);
            }
        }
    }
    let mut used: HashMap<String, Uses> = HashMap::new();
    let mut to: HashMap<String, (String, String)> = HashMap::new();
    for f in &methods {
        let name = f.sig.ident.to_string();
        let mut uses = Uses::default();
        uses.visit_block(&f.block);
        let first = uses.fields.first().map(|(field, _)| field.clone());
        let one = uses.fields.iter().all(|(field, _)| Some(field) == first.as_ref());
        let body = f.block.to_token_stream();
        let own = times(body, &word("self")) == uses.known;
        let speaks = times(f.to_token_stream(), &word("Self")) > 0;
        let lent = f.sig.receiver().is_some_and(|r| r.reference.is_some() && r.colon_token.is_none());
        // One that only hands on to others says nothing of where it belongs.
        if let Some(field) = first.filter(|_| one && own && lent && !speaks)
            && let Some(ty) = parts.get(&field)
            && !taken.contains(&(ty.clone(), name.clone()))
            && !refused.contains(&format!("{ty}::{name}"))
        {
            to.insert(name.clone(), (field, ty.clone()));
            used.insert(name, uses);
        }
    }
    // Those that call others need these in the same part.
    loop {
        let stays = |name: &String| {
            let part = &to[name];
            used[name].calls.iter().any(|c| to.get(c) != Some(part))
        };
        let staying: Vec<String> = to.keys().filter(|n| stays(n)).cloned().collect();
        if staying.is_empty() {
            break;
        }
        staying.iter().for_each(|n| _ = to.remove(n));
    }
    // The calls of all functions, and which functions have them.
    let mut calls: Vec<(String, Vec<(String, usize)>)> = Vec::new();
    let mut look = |of: &str, sig: &syn::Signature, block: &syn::Block| {
        let mut found = Calls { of: &to, within: of.to_string(), found: Vec::new() };
        found.visit_block(block);
        calls.push((format!("{of}::{}", sig.ident), found.found));
    };
    for i in &file.items {
        if let Item::Fn(f) = i {
            look("", &f.sig, &f.block);
        }
    }
    for (i, of) in &impls {
        for f in &i.items {
            if let syn::ImplItem::Fn(f) = f {
                look(of, &f.sig, &f.block);
            }
        }
    }
    let kept: HashSet<String> = calls
        .iter()
        .filter(|(f, _)| refused.contains(f))
        .flat_map(|(_, found)| found.iter().map(|(name, _)| name.clone()))
        .collect();
    let mut left: Vec<String> = kept.into_iter().collect();
    while let Some(name) = left.pop() {
        if to.remove(&name).is_some() {
            left.extend(to.keys().filter(|n| used[*n].calls.contains(&name)).cloned());
        }
    }
    if to.is_empty() {
        return None;
    }
    let mut edits = Edits::new(text);
    let mut changed: HashSet<String> = HashSet::new();
    for (f, found) in &calls {
        let own = f.strip_prefix("World::").and_then(|name| to.get(name));
        for (name, end) in found {
            let Some((field, _)) = to.get(name) else { continue };
            if own.is_none() {
                edits.put(*end..*end, format!(".{field}"));
                changed.insert(f.clone());
            }
        }
    }
    let mut moved: HashMap<&str, String> = HashMap::new();
    for f in methods {
        let name = f.sig.ident.to_string();
        let Some((_, ty)) = to.get(&name) else { continue };
        for (_, place) in &used[&name].fields {
            edits.put(place.clone(), "self");
        }
        let all = at(f);
        moved.entry(ty).or_default().push_str(&format!("{}\n\n", edits.rendered(&all)));
        edits.without(all);
        changed.insert(format!("{ty}::{name}"));
    }
    for (ty, methods) in moved {
        let own = impls.iter().find(|(i, of)| of == ty && i.trait_.is_none());
        if let Some((i, _)) = own {
            let end = at(*i).end - 1;
            edits.put(end..end, format!("\n{methods}"));
        } else {
            let end = at(structs[ty]).end;
            edits.put(end..end, format!("\n\nimpl {ty} {{\n{methods}}}"));
        }
    }
    Some((edits.rendered(&(0..text.len())), changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_method_goes_to_the_part_that_it_is_about() {
        let text = "struct World { clock: Clock, ships: Vec<i32> }\n\
            struct Clock { minute: i32, night: bool }\n\
            impl World {\n\
            fn advance(&mut self, by: i32) { self.clock.minute += by; self.settle(); }\n\
            fn settle(&mut self) { self.clock.night = self.clock.minute > 60; }\n\
            fn tick(&mut self) { self.advance(5); self.ships.push(self.clock.minute); }\n\
            fn whole(&self) -> usize { self.ships.len() }\n\
            }\n\
            fn main() { let mut world = World::new(); world.advance(3); world.tick(); }\n";
        let (new, changed) = parted(text, &HashSet::new()).expect("two methods are about the clock");
        assert!(
            new.contains(
                "impl Clock {\nfn advance(&mut self, by: i32) { self.minute += by; self.settle(); }"
            )
        );
        assert!(new.contains("fn settle(&mut self) { self.night = self.minute > 60; }"));
        assert!(
            new.contains("fn tick(&mut self) { self.clock.advance(5); self.ships.push(self.clock.minute); }")
        );
        assert!(new.contains("world.clock.advance(3); world.tick();"));
        assert!(changed.contains("Clock::advance") && changed.contains("World::tick"));
        let refused = HashSet::from(["Clock::settle".to_string()]);
        assert!(parted(text, &refused).is_none());
    }
}
