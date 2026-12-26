//! The parts of a program's text, and what is known of them.

use super::edits::{At, Edits, at};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use syn::punctuated::Punctuated;
use syn::{Expr, Token};

/// How many programs [`parsed`] remembers.
const REMEMBERED: usize = 2;

/// The program as a tree. Many steps look at the same text, one after the other: it is read once.
pub fn parsed(text: &str) -> Option<Rc<syn::File>> {
    thread_local! {
        static LAST: RefCell<VecDeque<(String, Rc<syn::File>)>> = RefCell::default();
    }
    let known = LAST.with_borrow(|last| last.iter().find(|(t, _)| t == text).map(|(_, file)| file.clone()));
    if known.is_some() {
        return known;
    }
    let file = Rc::new(syn::parse_file(text).ok()?);
    LAST.with_borrow_mut(|last| {
        last.truncate(REMEMBERED - 1);
        last.push_front((text.to_string(), file.clone()));
    });
    Some(file)
}

/// The expressions that a macro is given. They stay in memory, as the program does.
pub fn arguments(m: &syn::Macro) -> Option<Vec<&'static Expr>> {
    let keep = |e: Expr| -> &'static Expr { Box::leak(Box::new(e)) };
    if m.path.is_ident("matches") {
        let first = |input: syn::parse::ParseStream| {
            let e: Expr = input.parse()?;
            let _: Token![,] = input.parse()?;
            let rest: TokenStream = input.parse()?;
            Ok((e, rest))
        };
        let (e, rest) = m.parse_body_with(first).ok()?;
        let mut words = HashSet::new();
        names_in(rest, &mut words);
        return (!words.contains("self") && !words.contains("world")).then(|| vec![keep(e)]);
    }
    if let Ok(args) = m.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated) {
        return Some(args.into_iter().map(keep).collect());
    }
    let repeated = |input: syn::parse::ParseStream| {
        let item: Expr = input.parse()?;
        let _: Token![;] = input.parse()?;
        let times: Expr = input.parse()?;
        Ok(vec![item, times])
    };
    Some(m.parse_body_with(repeated).ok()?.into_iter().map(keep).collect())
}

pub fn bare(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(p) => bare(&p.expr),
        _ => e,
    }
}

pub fn is_name(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Path(p) if p.path.is_ident(name))
}

/// Whether the expression is the same whatever else is worked out before it.
pub fn still(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) | Expr::Closure(_) => true,
        Expr::Path(_) => !is_name(e, "world"),
        Expr::Reference(r) => still(&r.expr),
        Expr::Paren(p) => still(&p.expr),
        Expr::Field(f) => still(&f.base),
        Expr::Unary(u) => still(&u.expr),
        Expr::Cast(c) => still(&c.expr),
        Expr::Struct(s) => s.rest.is_none() && s.fields.iter().all(|f| still(&f.expr)),
        _ => false,
    }
}

/// Whether the part of a statement at `part` is the first of it that does something, and is worked
/// out in any case.
pub fn goes_first(s: &syn::Stmt, part: &At) -> bool {
    match s {
        syn::Stmt::Local(l) => l.init.as_ref().is_some_and(|i| first_in(&i.expr, part)),
        syn::Stmt::Expr(e, _) => first_in(e, part),
        syn::Stmt::Macro(m) => match arguments(&m.mac) {
            Some(args) => first_of(&args, part),
            None => false,
        },
        syn::Stmt::Item(_) => false,
    }
}

pub fn first_of(parts: &[&Expr], part: &At) -> bool {
    for p in parts {
        let all = at(*p);
        if all.start <= part.start && part.end <= all.end {
            return first_in(p, part);
        }
        if !still(p) {
            return false;
        }
    }
    false
}

pub fn first_in(e: &Expr, part: &At) -> bool {
    if at(e) == *part {
        return true;
    }
    let of = |parts: &[&Expr]| first_of(parts, part);
    match e {
        Expr::Assign(a) => of(&[&a.right]),
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => of(&[&b.left]),
        Expr::Binary(b) => {
            if is_assignment(&b.op) {
                of(&[&b.right, &b.left])
            } else {
                of(&[&b.left, &b.right])
            }
        }
        Expr::Call(c) => of(&std::iter::once(&*c.func).chain(&c.args).collect::<Vec<_>>()),
        Expr::MethodCall(c) => of(&std::iter::once(&*c.receiver).chain(&c.args).collect::<Vec<_>>()),
        Expr::Field(f) => of(&[&f.base]),
        Expr::Index(i) => of(&[&i.expr, &i.index]),
        Expr::Paren(p) => of(&[&p.expr]),
        Expr::Reference(r) => of(&[&r.expr]),
        Expr::Try(t) => of(&[&t.expr]),
        Expr::Unary(u) => of(&[&u.expr]),
        Expr::Cast(c) => of(&[&c.expr]),
        Expr::Return(r) => r.expr.as_ref().is_some_and(|e| of(&[e])),
        Expr::Tuple(t) => of(&t.elems.iter().collect::<Vec<_>>()),
        Expr::Array(a) => of(&a.elems.iter().collect::<Vec<_>>()),
        Expr::Struct(s) => of(&s.fields.iter().map(|f| &f.expr).collect::<Vec<_>>()),
        Expr::If(i) => of(&[&i.cond]),
        Expr::Match(m) => of(&[&m.expr]),
        Expr::ForLoop(l) => of(&[&l.expr]),
        Expr::Let(l) => of(&[&l.expr]),
        Expr::Macro(m) => arguments(&m.mac).is_some_and(|args| of(&args)),
        _ => false,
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

/// Gives a name in the code, and in the texts that are filled in, to `at` as another one.
pub fn renamed(code: TokenStream, from: &str, to: &str, edits: &mut Edits) {
    let mut part = false;
    for t in code {
        let before = part;
        part = false;
        match t {
            TokenTree::Group(g) => renamed(g.stream(), from, to, edits),
            TokenTree::Ident(i) if !before && i == from => edits.instead(at(&i), to),
            TokenTree::Punct(p) => part = p.as_char() == '.' && !before,
            TokenTree::Literal(l) => {
                let text = l.to_string();
                let new = text
                    .replace(&format!("{{{from}}}"), &format!("{{{to}}}"))
                    .replace(&format!("{{{from}:"), &format!("{{{to}:"));
                if new != text {
                    edits.instead(at(&l), new);
                }
            }
            TokenTree::Ident(_) => {}
        }
    }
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
            TokenTree::Punct(p) => part = p.as_char() == '.' && !before,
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

/// Whether the code has the name on its own, and not only in a text that it holds.
pub fn asks(code: &str, name: &str) -> bool {
    let Ok(tokens) = code.parse() else { return true };
    let mut names = HashSet::new();
    names_in(tokens, &mut names);
    names.contains(name)
}

/// How often the code has the name on its own, as [`names_in`] finds it.
pub fn times_alone(code: TokenStream, name: &syn::Ident) -> usize {
    let mut part = false;
    let mut found = 0;
    for t in code {
        let before = part;
        // Not in `0..n`.
        part = !before && matches!(&t, TokenTree::Punct(p) if p.as_char() == '.');
        found += match t {
            TokenTree::Ident(i) => usize::from(!before && i == *name),
            TokenTree::Group(g) => times_alone(g.stream(), name),
            TokenTree::Literal(l) => {
                let text = l.to_string();
                let begun = format!("{{{name}");
                usize::from(
                    text.split(&begun)
                        .skip(1)
                        .any(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')),
                )
            }
            TokenTree::Punct(_) => 0,
        };
    }
    found
}

/// The names that the function gives to its parameters and to what it works out.
pub fn values(sig: &syn::Signature, block: &syn::Block) -> HashSet<String> {
    struct Values(HashSet<String>);
    impl<'a> Visit<'a> for Values {
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            self.0.insert(p.ident.to_string());
            visit::visit_pat_ident(self, p);
        }
    }
    let mut values = Values(HashSet::new());
    values.visit_signature(sig);
    values.visit_block(block);
    values.0
}

/// The structs and variants of the program, with their fields.
pub fn all_fields(file: &syn::File) -> impl Iterator<Item = (String, &syn::Fields)> {
    file.items.iter().flat_map(|item| -> Vec<(String, &syn::Fields)> {
        match item {
            syn::Item::Struct(s) => vec![(s.ident.to_string(), &s.fields)],
            syn::Item::Enum(e) => {
                e.variants.iter().map(|v| (format!("{}::{}", e.ident, v.ident), &v.fields)).collect()
            }
            _ => Vec::new(),
        }
    })
}

/// The functions of the program, with the type whose `impl` they are in, and whether it is one of a
/// trait.
pub fn all_functions(file: &syn::File) -> impl Iterator<Item = (String, bool, &syn::Signature, &syn::Block)> {
    file.items.iter().flat_map(|item| -> Vec<(String, bool, &syn::Signature, &syn::Block)> {
        match item {
            syn::Item::Fn(f) => vec![(String::new(), false, &f.sig, &f.block)],
            syn::Item::Impl(i) => {
                let of = type_name(&i.self_ty).unwrap_or_default();
                let functions = i.items.iter().filter_map(|f| match f {
                    syn::ImplItem::Fn(f) => Some((of.clone(), i.trait_.is_some(), &f.sig, &f.block)),
                    _ => None,
                });
                functions.collect()
            }
            _ => Vec::new(),
        }
    })
}

/// How often a name is in a part of a program.
pub fn times(code: TokenStream, name: &syn::Ident) -> usize {
    code.into_iter()
        .map(|t| match t {
            TokenTree::Ident(i) => usize::from(i == *name),
            TokenTree::Group(g) => times(g.stream(), name),
            // One in a format cannot be replaced.
            TokenTree::Literal(l) => 2 * usize::from(l.to_string().contains(&format!("{{{name}"))),
            TokenTree::Punct(_) => 0,
        })
        .sum()
}

/// How often each name is in a program, as [`times`] says it for one of them.
pub fn all_times(code: TokenStream) -> HashMap<String, usize> {
    fn count(code: TokenStream, out: &mut HashMap<String, usize>) {
        for t in code {
            match t {
                TokenTree::Ident(i) => *out.entry(i.to_string()).or_default() += 1,
                TokenTree::Group(g) => count(g.stream(), out),
                TokenTree::Literal(l) => {
                    for rest in l.to_string().split('{').skip(1) {
                        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
                        *out.entry(rest[..end.unwrap_or(rest.len())].to_string()).or_default() += 2;
                    }
                }
                TokenTree::Punct(_) => {}
            }
        }
    }
    let mut out = HashMap::new();
    count(code, &mut out);
    out
}

/// What is between two brackets.
pub trait Brackets {
    fn inside(&self) -> At;
}

impl Brackets for proc_macro2::extra::DelimSpan {
    fn inside(&self) -> At {
        self.open().byte_range().end..self.close().byte_range().start
    }
}

/// Whether an operator changes what is on its left.
pub fn is_assignment(op: &syn::BinOp) -> bool {
    use syn::BinOp::*;
    matches!(
        op,
        AddAssign(_)
            | SubAssign(_)
            | MulAssign(_)
            | DivAssign(_)
            | RemAssign(_)
            | BitXorAssign(_)
            | BitAndAssign(_)
            | BitOrAssign(_)
            | ShlAssign(_)
            | ShrAssign(_)
    )
}

/// The program with all functions of a type in the first block that has some, and what makes one of its
/// objects first there.
pub fn joined(text: &str) -> Option<String> {
    enum Part<'a> {
        Text(String),
        Block(String, Vec<&'a str>),
    }
    let file = parsed(text)?;
    let mut parts: Vec<Part> = Vec::new();
    let mut from = 0;
    for item in &file.items {
        let all = at(item);
        let between = &text[from..all.start];
        from = all.end;
        let syn::Item::Impl(i) = item else {
            let after = match parts.last() {
                Some(Part::Text(before)) => {
                    let used = before.trim_end().rsplit('\n').next().is_some_and(|l| l.starts_with("use "));
                    if used && !matches!(item, syn::Item::Use(_)) && !between.contains("\n\n") {
                        "\n"
                    } else {
                        ""
                    }
                }
                Some(Part::Block(..)) => "\n\n",
                None => "",
            };
            let between = if after == "\n\n" { between.trim_start_matches('\n') } else { between };
            parts.push(Part::Text(format!("{after}{between}{}", &text[all])));
            continue;
        };
        let inside = i.brace_token.span.inside();
        let head = &text[all.start..inside.start - 1];
        let there = parts.iter().position(|p| matches!(p, Part::Block(h, _) if h == head));
        let n = match there.filter(|_| i.trait_.is_none() && between.trim().is_empty()) {
            Some(n) => n,
            None => {
                parts.push(Part::Text(format!("{between}\n")));
                parts.push(Part::Block(head.to_string(), Vec::new()));
                parts.len() - 1
            }
        };
        let Part::Block(_, items) = &mut parts[n] else { continue };
        for f in &i.items {
            let makes = |f: &syn::ImplItem| matches!(f, syn::ImplItem::Fn(f) if f.sig.ident == "new" && f.sig.receiver().is_none());
            let first = if makes(f) && i.trait_.is_none() {
                items.iter().position(|i| !i.starts_with("const ")).unwrap_or(items.len())
            } else {
                items.len()
            };
            items.insert(first, &text[at(f)]);
        }
    }
    let mut out = String::new();
    for p in parts {
        match p {
            Part::Text(text) => out.push_str(&text),
            Part::Block(head, items) => {
                out.push_str(&format!("{head}{{\n{}\n}}", items.join("\n\n")));
            }
        }
    }
    out.push_str(&text[from..]);
    Some(out)
}
