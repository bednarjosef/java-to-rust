//! Fields that nothing reads, which the compiler tells: they go, with what the constructors get for
//! them, and with the enum that only they were of.

use super::leftover::quiet;
use crate::generate::edits::{At, Edits, at};
use crate::generate::syntax::{arguments, times_alone, type_name};
use crate::visit::{self, Visit};
use quote::ToTokens;
use serde_json::Value;
use std::collections::BTreeSet;
use syn::{Expr, FnArg, Item, Member, Pat};

/// A struct, and the field of it.
pub type Unread = (String, String);

/// The fields that a warning of the compiler is about.
pub fn told(said: &Value, main: &str) -> Vec<Unread> {
    let read = said["message"].as_str().is_some_and(|m| m.starts_with("field"));
    let spans = said["spans"].as_array().into_iter().flatten().filter(|s| s["is_primary"] == true);
    let spans: Vec<usize> = spans
        .filter(|s| s["file_name"].as_str().is_some_and(|f| f.ends_with("main.rs")))
        .filter_map(|s| s["byte_start"].as_u64().map(|n| n as usize))
        .collect();
    let Some(file) = (read && !spans.is_empty()).then(|| syn::parse_file(main).ok()).flatten() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in &file.items {
        let Item::Struct(s) = item else { continue };
        for name in s.fields.iter().filter_map(|f| f.ident.as_ref()) {
            if spans.contains(&at(name).start) {
                out.push((s.ident.to_string(), name.to_string()));
            }
        }
    }
    out
}

/// The program without the field, if nothing is worked out for it that does more than that.
pub fn without(main: &str, (of, field): &Unread) -> Option<String> {
    let file = syn::parse_file(main).ok()?;
    let mut w = Without {
        of,
        field,
        edits: Edits::new(main),
        inside: None,
        function: None,
        kind: None,
        params: BTreeSet::new(),
        calls: false,
        fails: false,
    };
    w.visit_file(&file);
    w.calls = true;
    // What a constructor gets for the field can be what another one gets for it.
    loop {
        let known = w.params.len();
        let edits = std::mem::replace(&mut w.edits, Edits::new(main));
        w.visit_file(&file);
        let calls = std::mem::replace(&mut w.edits, edits);
        if w.params.len() == known {
            w.edits.append(calls);
            break;
        }
    }
    if w.fails {
        return None;
    }
    let text = w.edits.rendered(&(0..main.len()));
    let Some(kind) = w.kind else { return Some(text) };
    Some(unused(&text, &kind).unwrap_or(text))
}

/// The program without the enum, if only its own functions name it.
fn unused(main: &str, kind: &str) -> Option<String> {
    let file = syn::parse_file(main).ok()?;
    let own = |item: &Item| match item {
        Item::Enum(e) => e.ident == kind,
        Item::Impl(i) => type_name(&i.self_ty).is_some_and(|t| t == kind),
        _ => false,
    };
    let name = syn::Ident::new(kind, proc_macro2::Span::call_site());
    let named = |item: &Item| times_alone(item.to_token_stream(), &name) > 0;
    if file.items.iter().any(|item| !own(item) && named(item)) || !file.items.iter().any(own) {
        return None;
    }
    let mut edits = Edits::new(main);
    file.items.iter().filter(|item| own(item)).for_each(|item| edits.without(at(item)));
    Some(edits.rendered(&(0..main.len())))
}

/// The part of the text that goes with one of the things in a list.
fn out_of(list: &[At], i: usize) -> At {
    match list.get(i + 1) {
        Some(next) => list[i].start..next.start,
        None if i > 0 => list[i - 1].end..list[i].end,
        None => list[i].clone(),
    }
}

struct Without<'a> {
    of: &'a str,
    field: &'a str,
    edits: Edits<'a>,
    /// The type whose `impl` this is.
    inside: Option<String>,
    /// The function, and its parameters, but for the names of those that it does not name just once.
    function: Option<(String, Vec<Option<String>>)>,
    /// The type of the field, if it has just a name.
    kind: Option<String>,
    /// The parameters that are only there for the field, by the functions that have them.
    params: BTreeSet<(String, usize)>,
    /// Whether the parameters are looked at, and not the field.
    calls: bool,
    fails: bool,
}

impl Without<'_> {
    fn is(&self, path: &syn::Path) -> bool {
        path.get_ident()
            .is_some_and(|i| i == self.of || i == "Self" && self.inside.as_deref() == Some(self.of))
    }

    /// The function of the type that a path names.
    fn function_of(&self, e: &Expr) -> Option<String> {
        let Expr::Path(p) = e else { return None };
        let [of, name] = [p.path.segments.first()?, p.path.segments.last()?];
        let own = of.ident == self.of || of.ident == "Self" && self.inside.as_deref() == Some(self.of);
        (p.path.segments.len() == 2 && own).then(|| name.ident.to_string())
    }

    /// Whether what stands there can go, and so can the parameter that it is.
    fn goes(&mut self, e: &Expr) -> bool {
        if let Expr::Path(p) = e
            && let Some(name) = p.path.get_ident()
        {
            let Some((function, params)) = &self.function else { return false };
            let place = params.iter().position(|p| p.as_deref().is_some_and(|p| name == p));
            if let Some(i) = place.filter(|_| self.inside.as_deref() == Some(self.of)) {
                self.params.insert((function.clone(), i));
                return true;
            }
            return false;
        }
        let mut names = Names(false);
        names.visit_expr(e);
        !names.0 && quiet(e)
    }
}

/// Whether an expression names something of its own function, which would be left without a use.
struct Names(bool);

impl<'e> Visit<'e> for Names {
    fn visit_path(&mut self, p: &'e syn::Path) {
        let name = p.get_ident().map(ToString::to_string);
        self.0 |= name.is_some_and(|n| n != "self" && n.starts_with(|c: char| c.is_lowercase() || c == '_'));
        visit::visit_path(self, p);
    }
}

impl<'e> Visit<'e> for Without<'_> {
    fn visit_item_impl(&mut self, i: &'e syn::ItemImpl) {
        self.inside = type_name(&i.self_ty);
        visit::visit_item_impl(self, i);
        self.inside = None;
    }

    fn visit_item_struct(&mut self, s: &'e syn::ItemStruct) {
        if self.calls || s.ident != self.of {
            return;
        }
        let all: Vec<At> = s.fields.iter().map(at).collect();
        let place = s.fields.iter().position(|f| f.ident.as_ref().is_some_and(|i| i == self.field));
        match place.filter(|_| all.len() > 1) {
            Some(i) => {
                self.edits.put(out_of(&all, i), "");
                self.kind = s.fields.iter().nth(i).and_then(|f| type_name(&f.ty));
            }
            None => self.fails = true,
        }
    }

    fn visit_impl_item_fn(&mut self, f: &'e syn::ImplItemFn) {
        let name = f.sig.ident.to_string();
        let body = f.block.to_token_stream();
        let param = |p: &FnArg| match p {
            FnArg::Typed(t) => match &*t.pat {
                Pat::Ident(i) if times_alone(body.clone(), &i.ident) == 1 => Some(i.ident.to_string()),
                _ => None,
            },
            FnArg::Receiver(_) => None,
        };
        let params: Vec<Option<String>> = f.sig.inputs.iter().map(param).collect();
        if self.calls && self.inside.as_deref() == Some(self.of) {
            let all: Vec<At> = f.sig.inputs.iter().map(at).collect();
            let mine: Vec<usize> = self.params.iter().filter(|(k, _)| *k == name).map(|(_, i)| *i).collect();
            self.fails |= mine.len() > 1;
            mine.iter().for_each(|i| self.edits.put(out_of(&all, *i), ""));
        }
        self.function = Some((name, params));
        visit::visit_impl_item_fn(self, f);
        self.function = None;
    }

    fn visit_expr_struct(&mut self, s: &'e syn::ExprStruct) {
        visit::visit_expr_struct(self, s);
        if self.calls || !self.is(&s.path) {
            return;
        }
        let all: Vec<At> = s.fields.iter().map(at).collect();
        let named = |m: &Member| matches!(m, Member::Named(i) if i == self.field);
        if let Some(i) = s.fields.iter().position(|f| named(&f.member)) {
            if self.goes(&s.fields[i].expr) {
                self.edits.put(out_of(&all, i), "");
            } else {
                self.fails = true;
            }
        }
    }

    fn visit_expr_call(&mut self, c: &'e syn::ExprCall) {
        if self.calls
            && let Some(name) = self.function_of(&c.func)
        {
            let all: Vec<At> = c.args.iter().map(at).collect();
            for (_, i) in self.params.clone().iter().filter(|(k, _)| *k == name) {
                match c.args.get(*i) {
                    Some(a) if self.goes(a) => self.edits.put(out_of(&all, *i), ""),
                    _ => self.fails = true,
                }
            }
            c.args.iter().for_each(|a| self.visit_expr(a));
            return;
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_macro(&mut self, m: &'e syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(old: &str, new: Option<&str>) {
        let found = without(old, &("Note".into(), "kind".into()));
        let words = |t: &str| t.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(found.as_deref().map(words), new.map(words));
    }

    const OLD: &str = "\
struct Note {
    kind: NoteKind,
    name: String,
}

enum NoteKind {
    Loud,
    Quiet,
}

impl NoteKind {
    fn is_loud(&self) -> bool {
        matches!(self, Self::Loud)
    }
}

impl Note {
    fn new(kind: NoteKind, name: String) -> Self {
        Self { kind, name }
    }

    fn quiet(name: String) -> Self {
        Self::new(NoteKind::Quiet, name)
    }
}

fn main() {
    println!(\"{}\", Note::new(NoteKind::Loud, \"a\".into()).name);
    println!(\"{}\", Note::quiet(\"b\".into()).name);
}
";

    #[test]
    fn a_kind_that_nobody_asks_for_goes() {
        let new = "\
struct Note {
    name: String,
}

impl Note {
    fn new(name: String) -> Self {
        Self { name }
    }

    fn quiet(name: String) -> Self {
        Self::new(name)
    }
}

fn main() {
    println!(\"{}\", Note::new(\"a\".into()).name);
    println!(\"{}\", Note::quiet(\"b\".into()).name);
}
";
        check(OLD, Some(new));
    }

    #[test]
    fn what_is_done_for_it_stays() {
        check(&OLD.replace("NoteKind::Loud, \"a\"", "next_kind(), \"a\""), None);
    }
}
