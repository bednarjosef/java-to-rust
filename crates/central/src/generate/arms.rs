//! Tests of which kind an object is, and what then reads its fields through functions, as the
//! patterns that say both: `if matches!(n, Node::Neg { .. }) { return -eval(n.inner()); }`, and more
//! like it one after the other, are the arms of one `match n`.

mod plain;
pub mod unpacked;
mod walk;

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, bare, is_name, names_in, parsed, type_name};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::ops::Range;
use syn::{Expr, Pat, Stmt};
use walk::{Parent, Part, tested, walk};

/// The most lines after a chain of tests that go into the last arm of its `match`.
const REST: usize = 14;

struct Variant {
    name: String,
    tuple: bool,
    /// The fields with their types, and whether those are only looked at as copies.
    fields: Vec<(String, String, bool)>,
}

/// A function that gives one field of some of the kinds.
struct Accessor {
    variants: Vec<String>,
    field: String,
    copies: bool,
    /// The method that makes a loan of what is in the field: `as_ref`, or none.
    how: &'static str,
}

pub struct Kinds {
    enums: HashMap<String, Vec<Variant>>,
    copies: HashSet<String>,
    /// The enum that the field `kind` of a struct has.
    kind_of: HashMap<String, String>,
    accessors: HashMap<(String, String), Accessor>,
    /// The methods that only look at their object, and need nothing else for it.
    looks: HashSet<String>,
}

/// What is still done to a function that rustc had something against.
#[derive(Clone, Copy, PartialEq)]
pub enum Less {
    /// Its tests become patterns, and no more than that.
    Arms,
    Nothing,
}

/// The program with patterns for its tests, and the functions that are new, with less for those of
/// `refused`.
pub fn armed(text: &str, refused: &HashMap<String, Less>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let kinds = Kinds::new(text, &file);
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    let mut each = |of: &str, all: At, name: &syn::Ident| {
        let key = format!("{of}::{name}");
        let less = refused.get(&key).copied();
        if less == Some(Less::Nothing) {
            return;
        }
        if let Some(new) = kinds.rewritten(&text[all.clone()], of, less.is_none()) {
            edits.put(all, new);
            changed.insert(key);
        }
    };
    for item in &file.items {
        match item {
            syn::Item::Fn(f) => each("", at(f), &f.sig.ident),
            syn::Item::Impl(i) => {
                let of = type_name(&i.self_ty).unwrap_or_default();
                for f in &i.items {
                    if let syn::ImplItem::Fn(f) = f {
                        each(&of, at(f), &f.sig.ident);
                    }
                }
            }
            _ => {}
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// Where the functions of a program are, as [`armed`] names them.
pub struct Functions(Vec<(Range<usize>, String)>);

impl Functions {
    pub fn of(text: &str) -> Functions {
        let Some(file) = parsed(text) else {
            return Functions(crate::oracle::known_bodies::functions(text));
        };
        let all = all_functions(&file);
        let all =
            all.map(|(of, _, sig, block)| (at(sig).start..at(block).end, format!("{of}::{}", sig.ident)));
        Functions(all.collect())
    }

    /// Those that are not what Rust understands, in a text that was made of `last` and is not either,
    /// and what is wrong.
    pub fn broken(last: &str, text: &str) -> HashMap<String, String> {
        if parsed(text).is_some() {
            return HashMap::new();
        }
        let before = Functions::of(last);
        let before: HashSet<&str> = before.0.iter().map(|(at, _)| &last[at.clone()]).collect();
        let wrong = |(at, name): (Range<usize>, String)| {
            let e = syn::parse_str::<syn::ImplItemFn>(&text[at.clone()]).err()?;
            let line = text[at].lines().nth(e.span().start().line - 1).unwrap_or_default().trim();
            Some((name, format!("{e}: {line}")))
        };
        let new = Functions::of(text).0.into_iter().filter(|(at, _)| !before.contains(&text[at.clone()]));
        new.filter_map(wrong).collect()
    }

    /// The program `new` with the functions of `old` that have the names.
    pub fn kept(old: &str, new: &str, names: &HashSet<String>) -> String {
        if names.is_empty() {
            return new.to_string();
        }
        let from = Functions::of(old);
        let each: Vec<(&String, Vec<&str>)> =
            names.iter().map(|name| (name, from.named(name).map(|at| &old[at]).collect())).collect();
        Functions::with(new, &each.iter().map(|(name, texts)| (name.as_str(), &texts[..])).collect())
    }

    /// The program with other texts for some functions, where there are as many as it has of the name.
    pub fn with(text: &str, others: &HashMap<&str, &[&str]>) -> String {
        let all = Functions::of(text);
        let mut edits = Edits::new(text);
        for (name, others) in others {
            let here: Vec<At> = all.named(name).collect();
            if here.len() == others.len() {
                here.into_iter().zip(*others).for_each(|(at, other)| edits.put(at, *other));
            }
        }
        edits.rendered(&(0..text.len()))
    }

    /// Where the functions with the name are.
    pub fn named(&self, name: &str) -> impl Iterator<Item = At> {
        self.0.iter().filter(move |(_, n)| n == name).map(|(at, _)| at.clone())
    }

    /// The function that has the place in it.
    pub fn at(&self, place: usize) -> Option<String> {
        let found = self.0.iter().find(|(range, _)| range.start <= place && place <= range.end);
        found.map(|(_, name)| name.clone())
    }
}

/// What a pattern calls a field.
#[derive(Clone, PartialEq)]
struct Bind {
    field: String,
    name: String,
    by_ref: bool,
    /// `ref mut`.
    changes: bool,
}

/// One of the kinds in a pattern.
#[derive(Clone, PartialEq)]
struct Alt {
    path: String,
    name: String,
    binds: Vec<Bind>,
}

/// A pattern for kinds of an object.
#[derive(Clone)]
struct Pattern {
    of: String,
    alts: Vec<Alt>,
}

/// The object that is looked at: what it is found by, without borrows, and what its patterns are of.
#[derive(Clone, PartialEq)]
struct Subject {
    base: String,
    by_kind: bool,
}

struct Test<'a> {
    subject: Subject,
    /// The expression that the pattern is held against.
    head: &'a Expr,
    pattern: Pattern,
    /// It is `if let`, and not `matches!`.
    lets: bool,
    negative: bool,
    guard: Vec<&'a Expr>,
}

fn plain(e: &Expr) -> String {
    e.to_token_stream().to_string().split_whitespace().collect()
}

/// The place that an expression looks at, without its borrows.
fn place(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(p) => place(&p.expr),
        Expr::Reference(r) => place(&r.expr),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => place(&u.expr),
        _ => e,
    }
}

/// Whether the expression only names a place, so that it is the same each time.
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p.path.get_ident().is_some(),
        Expr::Field(f) => is_place(&f.base),
        Expr::Index(i) => is_place(&i.expr) && is_place(&i.index),
        Expr::Lit(_) => true,
        Expr::Paren(p) => is_place(&p.expr),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => is_place(&u.expr),
        _ => false,
    }
}

fn conditions<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
            conditions(&b.left, out);
            conditions(&b.right, out);
        }
        _ => out.push(e),
    }
}

/// Whether the block leaves what it is in, in any case.
fn leaves(b: &syn::Block) -> bool {
    match b.stmts.last() {
        Some(Stmt::Expr(e, _)) => leaves_expr(e),
        Some(Stmt::Macro(m)) => fails(&m.mac),
        _ => false,
    }
}

fn leaves_expr(e: &Expr) -> bool {
    match e {
        Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) => true,
        Expr::Macro(m) => fails(&m.mac),
        Expr::If(i) => leaves(&i.then_branch) && i.else_branch.as_ref().is_some_and(|(_, e)| leaves_expr(e)),
        Expr::Block(b) => leaves(&b.block),
        Expr::Match(m) => m.arms.iter().all(|a| leaves_expr(&a.body)),
        _ => false,
    }
}

fn fails(m: &syn::Macro) -> bool {
    ["panic", "unreachable", "todo"].iter().any(|n| m.path.is_ident(n))
}

fn only_fails(b: &syn::Block) -> bool {
    match &b.stmts[..] {
        [Stmt::Macro(m)] => fails(&m.mac),
        [Stmt::Expr(Expr::Macro(m), _)] => fails(&m.mac),
        _ => false,
    }
}

/// A function's text, and what is known of it.
struct Function<'k> {
    kinds: &'k Kinds,
    text: String,
    of: String,
    /// More than its tests can change.
    more: bool,
}

impl Kinds {
    fn new(text: &str, file: &syn::File) -> Kinds {
        let mut copies: HashSet<String> = HashSet::new();
        for item in &file.items {
            let (attrs, name) = match item {
                syn::Item::Struct(s) => (&s.attrs, &s.ident),
                syn::Item::Enum(e) => (&e.attrs, &e.ident),
                _ => continue,
            };
            let mut words = HashSet::new();
            attrs.iter().for_each(|a| names_in(a.to_token_stream(), &mut words));
            if words.contains("Copy") {
                copies.insert(name.to_string());
            }
        }
        let numbers =
            ["bool", "char", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64"];
        let is_copy = |ty: &str| {
            let ty = ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')).unwrap_or(ty);
            ty.starts_with('&') || numbers.contains(&ty) || copies.contains(ty) || ty.ends_with("Id")
        };
        let mut kinds = Kinds {
            enums: HashMap::new(),
            copies: HashSet::new(),
            kind_of: HashMap::new(),
            accessors: HashMap::new(),
            looks: HashSet::new(),
        };
        let mut acts = HashSet::new();
        for (_, _, sig, block) in all_functions(file) {
            let lent = sig.receiver().is_some_and(|r| r.mutability.is_none() && r.reference.is_some());
            let mut words = HashSet::new();
            names_in(block.to_token_stream(), &mut words);
            let silent = !["print", "println", "eprint", "eprintln"].iter().any(|w| words.contains(*w));
            let to = if lent && silent && sig.inputs.len() == 1 { &mut kinds.looks } else { &mut acts };
            to.insert(sig.ident.to_string());
        }
        kinds.looks.retain(|name| !acts.contains(name));
        for item in &file.items {
            match item {
                syn::Item::Enum(e) => {
                    let variant = |v: &syn::Variant| Variant {
                        name: v.ident.to_string(),
                        tuple: matches!(v.fields, syn::Fields::Unnamed(_)),
                        fields: v
                            .fields
                            .iter()
                            .enumerate()
                            .map(|(i, f)| {
                                let ty = text[at(&f.ty)].to_string();
                                let name = f.ident.as_ref().map_or(i.to_string(), ToString::to_string);
                                let copy = is_copy(&ty);
                                (name, ty, copy)
                            })
                            .collect(),
                    };
                    kinds.enums.insert(e.ident.to_string(), e.variants.iter().map(variant).collect());
                }
                syn::Item::Struct(s) => {
                    for f in &s.fields {
                        if f.ident.as_ref().is_some_and(|i| i == "kind")
                            && let Some(ty) = type_name(&f.ty)
                        {
                            kinds.kind_of.insert(s.ident.to_string(), ty);
                        }
                    }
                }
                _ => {}
            }
        }
        kinds.kind_of.retain(|_, k| kinds.enums.contains_key(k));
        for (of, is_trait, sig, block) in all_functions(file) {
            if !is_trait && let Some((of, accessor)) = kinds.accessor(&of, sig, block) {
                kinds.accessors.insert((of, sig.ident.to_string()), accessor);
            }
        }
        kinds.copies = copies;
        kinds
    }

    /// `fn left(&self) -> &Self { match self { Self::Add { left, .. } => left, _ => unreachable!() } }`
    fn accessor(&self, of: &str, sig: &syn::Signature, block: &syn::Block) -> Option<(String, Accessor)> {
        let by_kind = self.kind_of.get(of);
        let of = by_kind.map_or(of, String::as_str);
        if !self.enums.contains_key(of) || sig.inputs.len() != 1 || sig.receiver().is_none() {
            return None;
        }
        let [Stmt::Expr(Expr::Match(m), None)] = &block.stmts[..] else { return None };
        let subject = plain(place(&m.expr));
        if subject != if by_kind.is_some() { "self.kind" } else { "self" } {
            return None;
        }
        let one = match &m.arms[..] {
            [one, other] if matches!(other.pat, Pat::Wild(_)) && leaves_expr(&other.body) => one,
            // All kinds have it.
            [one] if !matches!(one.pat, Pat::Wild(_)) => one,
            _ => return None,
        };
        if one.guard.is_some() {
            return None;
        }
        let pattern = self.pattern(&one.pat, of)?;
        let [bind] = &pattern.alts.first()?.binds[..] else { return None };
        if !pattern.alts.iter().all(|a| a.binds[..] == [bind.clone()]) {
            return None;
        }
        let given = plain(&one.body);
        let how = ["as_ref", "as_deref"].into_iter().find(|h| given == format!("{}.{h}()", bind.name));
        let given = if how.is_some() { bind.name.clone() } else { given };
        let given = given.trim_start_matches(['&', '*', '(']).trim_end_matches(')');
        if given != bind.name {
            return None;
        }
        let variants: Vec<String> = pattern.alts.iter().map(|a| a.name.clone()).collect();
        let copies = variants.iter().all(|v| self.field(of, v, &bind.field).is_some_and(|f| f.2));
        Some((
            of.to_string(),
            Accessor { variants, field: bind.field.clone(), copies, how: how.unwrap_or("") },
        ))
    }

    fn variant(&self, of: &str, name: &str) -> Option<&Variant> {
        self.enums.get(of)?.iter().find(|v| v.name == name)
    }

    fn field(&self, of: &str, variant: &str, name: &str) -> Option<&(String, String, bool)> {
        self.variant(of, variant)?.fields.iter().find(|f| f.0 == name)
    }

    /// The kinds that a pattern is for, if it does nothing but give some of their fields names.
    fn pattern(&self, p: &Pat, own: &str) -> Option<Pattern> {
        let mut out: Option<Pattern> = None;
        let mut open = vec![p];
        while let Some(p) = open.pop() {
            let (path, binds) = match p {
                Pat::Or(o) => {
                    open.extend(o.cases.iter().rev());
                    continue;
                }
                Pat::Paren(p) => {
                    open.push(&p.pat);
                    continue;
                }
                Pat::Path(p) => (&p.path, Vec::new()),
                Pat::Struct(s) => {
                    let mut binds = Vec::new();
                    for f in &s.fields {
                        let (syn::Member::Named(field), Pat::Ident(i)) = (&f.member, &*f.pat) else {
                            return None;
                        };
                        if i.mutability.is_some() && i.by_ref.is_none() || i.subpat.is_some() {
                            return None;
                        }
                        binds.push(Bind {
                            field: field.to_string(),
                            name: i.ident.to_string(),
                            by_ref: i.by_ref.is_some(),
                            changes: i.mutability.is_some(),
                        });
                    }
                    (&s.path, binds)
                }
                Pat::TupleStruct(t) => {
                    let binds = match t.elems.iter().collect::<Vec<_>>()[..] {
                        [Pat::Rest(_) | Pat::Wild(_)] => Vec::new(),
                        [Pat::Ident(i)]
                            if (i.mutability.is_none() || i.by_ref.is_some()) && i.subpat.is_none() =>
                        {
                            vec![Bind {
                                field: "0".into(),
                                name: i.ident.to_string(),
                                by_ref: i.by_ref.is_some(),
                                changes: i.mutability.is_some(),
                            }]
                        }
                        _ => return None,
                    };
                    (&t.path, binds)
                }
                _ => return None,
            };
            let names: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
            let [of, name] = &names[..] else { return None };
            let whole = if of == "Self" { own } else { of };
            self.variant(whole, name)?;
            let alt = Alt { path: format!("{of}::{name}"), name: name.clone(), binds };
            let pattern = out.get_or_insert_with(|| Pattern { of: whole.to_string(), alts: Vec::new() });
            if pattern.of != whole {
                return None;
            }
            pattern.alts.push(alt);
        }
        out
    }

    fn written(&self, p: &Pattern) -> String {
        let alt = |a: &Alt| {
            let Some(v) = self.variant(&p.of, &a.name) else { return a.path.clone() };
            if v.fields.is_empty() {
                return a.path.clone();
            }
            let mut parts: Vec<String> = Vec::new();
            for b in &a.binds {
                let by = match (b.by_ref, b.changes) {
                    (true, true) => "ref mut ",
                    (true, false) => "ref ",
                    _ => "",
                };
                let whole = v.tuple || b.field == b.name;
                parts.push(if whole {
                    format!("{by}{}", b.name)
                } else {
                    format!("{}: {by}{}", b.field, b.name)
                });
            }
            if parts.len() < v.fields.len() {
                parts.push("..".into());
            }
            let parts = parts.join(", ");
            if v.tuple { format!("{}({parts})", a.path) } else { format!("{} {{ {parts} }}", a.path) }
        };
        p.alts.iter().map(alt).collect::<Vec<_>>().join(" | ")
    }

    /// The function with patterns for its tests, if that changes it.
    fn rewritten(&self, text: &str, of: &str, more: bool) -> Option<String> {
        let mut f = Function { kinds: self, text: text.to_string(), of: of.to_string(), more };
        let mut any = false;
        for _ in 0..60 {
            let item: syn::ImplItemFn = syn::parse_str(&f.text).ok()?;
            let item: &'static syn::ImplItemFn = Box::leak(Box::new(item));
            let Some(new) = f.step(item) else { break };
            if syn::parse_str::<syn::ImplItemFn>(&new).is_err() {
                break;
            }
            f.text = new;
            any = true;
        }
        any.then_some(f.text)
    }
}

/// The blocks of a function, and whether what one gives is what the function gives.
struct Blocks<'a> {
    tails: HashSet<usize>,
    found: Vec<(&'a syn::Block, bool)>,
}

impl<'a> Visit<'a> for Blocks<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.found.push((b, self.tails.contains(&at(b).start)));
        visit::visit_block(self, b);
    }
}

fn tails(b: &syn::Block, out: &mut HashSet<usize>) {
    out.insert(at(b).start);
    if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
        tail(e, out);
    }
}

fn tail(e: &Expr, out: &mut HashSet<usize>) {
    match e {
        Expr::If(i) => {
            tails(&i.then_branch, out);
            if let Some((_, e)) = &i.else_branch {
                tail(e, out);
            }
        }
        Expr::Block(b) if b.label.is_none() => tails(&b.block, out),
        Expr::Match(m) => m.arms.iter().for_each(|a| tail(&a.body, out)),
        _ => {}
    }
}

/// Something with a pattern, and the parts of the program where that holds.
struct Site<'a> {
    pattern: Pattern,
    /// Where the pattern is, and what it is held against.
    pat_at: At,
    head: &'a Expr,
    parts: Vec<Part<'a>>,
}

/// Finds the first of the expressions, from the outside in, for which `f` gives something.
struct First<'f, T> {
    f: &'f mut dyn FnMut(&Expr) -> Option<T>,
    found: Option<T>,
}

impl<'a, T> Visit<'a> for First<'_, T> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if self.found.is_none() {
            self.found = (self.f)(e);
        }
        if self.found.is_none() {
            visit::visit_expr(self, e);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let parts = match tested(m) {
            Some((_, _, guard)) => guard.into_iter().collect(),
            None => super::syntax::arguments(m).unwrap_or_default(),
        };
        parts.into_iter().for_each(|e| self.visit_expr(e));
    }
}

type Item = &'static syn::ImplItemFn;

impl Function<'_> {
    fn step(&self, item: Item) -> Option<String> {
        self.copied(item)
            .or_else(|| self.chain(item))
            .or_else(|| self.else_chain(item))
            .or_else(|| self.goes_on(item))
            .or_else(|| self.taken_apart(item))
            .or_else(|| self.tested(item))
            .or_else(|| self.guarded(item))
            .or_else(|| self.let_else(item))
            .or_else(|| self.borrowed(item))
            .or_else(|| self.unnumbered(item))
            .or_else(|| self.plainer(item).filter(|_| self.more))
    }

    fn at<'t>(&'t self, node: &(impl syn::spanned::Spanned + 'static)) -> &'t str {
        &self.text[at(node)]
    }

    /// The text between the braces of a block.
    fn inside(&self, b: &syn::Block) -> &str {
        let all = at(b);
        &self.text[all.start + 1..all.end - 1]
    }

    fn blocks(&self, item: Item) -> Vec<(&'static syn::Block, bool)> {
        let mut blocks = Blocks { tails: HashSet::new(), found: Vec::new() };
        tails(&item.block, &mut blocks.tails);
        blocks.visit_block(&item.block);
        blocks.found
    }

    // ---- what is known of names

    /// Whether the name is one of a borrow; `None` where nothing says so.
    fn is_borrow(&self, item: Item, name: &str) -> Option<bool> {
        if name == "self" {
            let receiver = item.sig.receiver()?;
            return Some(receiver.reference.is_some());
        }
        for p in &item.sig.inputs {
            if let syn::FnArg::Typed(t) = p
                && walk::binds(&t.pat, name)
            {
                return Some(matches!(&*t.ty, syn::Type::Reference(_)));
            }
        }
        struct Lets<'n> {
            name: &'n str,
            found: Option<bool>,
        }
        impl<'a> Visit<'a> for Lets<'_> {
            fn visit_local(&mut self, l: &'a syn::Local) {
                if let (Pat::Ident(i), Some(init)) = (&l.pat, &l.init)
                    && i.ident == self.name
                {
                    self.found = Some(match &*init.expr {
                        Expr::MethodCall(c) => c.method != "clone",
                        e => !matches!(e, Expr::Index(_) | Expr::Field(_) | Expr::Call(_) | Expr::Struct(_)),
                    });
                }
                visit::visit_local(self, l);
            }
            fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
                if let Pat::Reference(r) = &*l.pat
                    && walk::binds(&r.pat, self.name)
                {
                    self.found = Some(false);
                }
                visit::visit_expr_for_loop(self, l);
            }
        }
        let mut lets = Lets { name, found: None };
        lets.visit_block(&item.block);
        if lets.found.is_none() {
            // A name that a `match` of a loan gives.
            lets.found = plain::all(item).into_iter().find_map(|e| {
                let Expr::Match(m) = e else { return None };
                let mut arms = m.arms.iter().filter(|a| walk::binds(&a.pat, name));
                arms.next().map(|_| match &*m.expr {
                    Expr::Reference(_) => true,
                    e => is_name(e, "self") && item.sig.receiver().is_some_and(|r| r.reference.is_some()),
                })
            });
        }
        lets.found
    }

    /// Whether something in the function can give the name another value.
    fn changes(&self, item: Item, name: &str) -> bool {
        struct Mut<'n>(&'n str, bool);
        impl<'a> Visit<'a> for Mut<'_> {
            fn visit_pat_ident(&mut self, i: &'a syn::PatIdent) {
                self.1 |= i.mutability.is_some() && i.ident == self.0;
            }
        }
        let mut m = Mut(name, false);
        m.visit_impl_item_fn(item);
        m.1
    }

    /// All names in the function.
    fn words(&self, item: Item) -> HashSet<String> {
        let mut words = HashSet::new();
        names_in(item.to_token_stream(), &mut words);
        words
    }

    // ---- tests

    fn subject(&self, head: &Expr, of: &str) -> Option<Subject> {
        let e = place(head);
        if !is_place(e) {
            return None;
        }
        if let Expr::Field(f) = e
            && matches!(&f.member, syn::Member::Named(n) if n == "kind")
            && self.kinds.kind_of.values().any(|k| k == of)
        {
            return Some(Subject { base: plain(place(&f.base)), by_kind: true });
        }
        Some(Subject { base: plain(e), by_kind: false })
    }

    fn matches(&self, e: &'static Expr) -> Option<Test<'static>> {
        let Expr::Macro(m) = bare(e) else { return None };
        let (head, pat, guard) = tested(&m.mac)?;
        let pattern = self.kinds.pattern(pat, &self.own())?;
        let subject = self.subject(head, &pattern.of)?;
        Some(Test {
            subject,
            head,
            pattern,
            lets: false,
            negative: false,
            guard: guard.into_iter().collect(),
        })
    }

    /// The enum that `Self` is, or is the kind of.
    fn own(&self) -> String {
        self.of.clone()
    }

    fn one(&self, e: &'static Expr) -> Option<Test<'static>> {
        match bare(e) {
            Expr::Let(l) => {
                let pattern = self.kinds.pattern(&l.pat, &self.own())?;
                let subject = self.subject(&l.expr, &pattern.of)?;
                Some(Test { subject, head: &l.expr, pattern, lets: true, negative: false, guard: Vec::new() })
            }
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => {
                let test = self.matches(&u.expr)?;
                Some(Test { negative: true, ..test })
            }
            Expr::Binary(b) if matches!(b.op, syn::BinOp::Eq(_)) => {
                let Expr::Path(p) = &*b.right else { return None };
                let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
                let [of, name] = &names[..] else { return None };
                let whole = if of == "Self" { self.own() } else { of.clone() };
                if !self.kinds.variant(&whole, name)?.fields.is_empty() {
                    return None;
                }
                let subject = self.subject(&b.left, &whole)?;
                let alt = Alt { path: format!("{of}::{name}"), name: name.clone(), binds: Vec::new() };
                let pattern = Pattern { of: whole, alts: vec![alt] };
                Some(Test {
                    subject,
                    head: &b.left,
                    pattern,
                    lets: false,
                    negative: false,
                    guard: Vec::new(),
                })
            }
            _ => self.matches(e),
        }
    }

    /// The test that a condition starts with, and what it asks besides that.
    fn test(&self, cond: &'static Expr) -> Option<Test<'static>> {
        let mut all = Vec::new();
        conditions(cond, &mut all);
        let mut test = self.one(all[0])?;
        if test.negative && all.len() > 1 || all[1..].iter().any(|e| matches!(bare(e), Expr::Let(_))) {
            return None;
        }
        test.guard.extend(&all[1..]);
        Some(test)
    }

    // ---- chains

    /// `return x;` as the last of what the function does is `x`.
    fn body(&self, b: &syn::Block, tail: bool) -> String {
        self.body_with(b, tail, &Edits::new(&self.text))
    }

    fn body_with(&self, b: &syn::Block, tail: bool, edits: &Edits) -> String {
        let inside = at(b).start + 1..at(b).end - 1;
        let Some(last) = b.stmts.last() else { return String::new() };
        if let (true, Stmt::Expr(Expr::Return(r), _)) = (tail, last) {
            let before = edits.rendered(&(inside.start..at(last).start));
            let value = r.expr.as_ref().map(|e| edits.rendered(&at(&**e))).unwrap_or_default();
            return format!("{before}{value}");
        }
        edits.rendered(&inside)
    }

    /// What is done where a test holds that is an arm of `match head`. A test of a loan of what the
    /// others take over has given names to loans.
    fn body_of(&self, t: &Test, head: &str, b: &'static syn::Block, tail: bool) -> String {
        if !t.lets || self.at(t.head).strip_prefix('&') != Some(head) {
            return self.body(b, tail);
        }
        let mut edits = Edits::new(&self.text);
        let names: Vec<&str> =
            t.pattern.alts.iter().flat_map(|a| &a.binds).filter(|b| !b.by_ref).map(|b| &*b.name).collect();
        for name in &names {
            let mut lend = |e: &Expr, parent: &Parent| {
                if is_name(e, name) {
                    match parent {
                        Parent::Shorthand => edits.put(at(e), format!("{name}: &{name}")),
                        Parent::Other | Parent::Looked => edits.put(at(e), format!("&{name}")),
                        _ => {}
                    }
                }
            };
            walk(&[Part::Stmts(&b.stmts)], name, &mut lend, &mut |_, _| {});
        }
        let body = self.body_with(b, tail, &edits);
        names.iter().fold(body, |body, name| body.replace(&format!("*&{name}"), name))
    }

    fn arm(&self, pattern: &str, guard: &[&Expr], body: &str) -> String {
        let guard = match guard {
            [] => String::new(),
            all => {
                let all: Vec<&str> = all.iter().map(|e| self.at(*e)).collect();
                format!(" if {}", all.join(" && "))
            }
        };
        let body = body.trim();
        let one = syn::parse_str::<Expr>(body).is_ok_and(|e| !matches!(e, Expr::Assign(_) | Expr::Let(_)));
        if body.is_empty() {
            format!("{pattern}{guard} => {{}}\n")
        } else if one {
            format!("{pattern}{guard} => {body},\n")
        } else if let Some(e) = body.strip_suffix(';').filter(|e| {
            syn::parse_str::<Expr>(e)
                .is_ok_and(|e| matches!(e, Expr::Return(_) | Expr::Continue(_) | Expr::Break(_)))
        }) {
            format!("{pattern}{guard} => {e},\n")
        } else {
            format!("{pattern}{guard} => {{\n{body}\n}}\n")
        }
    }

    /// Tests one after the other, each of which leaves where it holds.
    fn chain(&self, item: Item) -> Option<String> {
        for (block, tail) in self.blocks(item) {
            for i in 0..block.stmts.len() {
                if let Some(new) = self.chain_at(block, i, tail) {
                    let end = at(block.stmts.last()?).end;
                    let start = at(&block.stmts[i]).start;
                    return Some(format!("{}{new}{}", &self.text[..start], &self.text[end..]));
                }
            }
        }
        None
    }

    /// The tests of an `if` and of those in its `else`, where each of them leaves if it holds.
    fn leaving(&self, i: &'static syn::ExprIf) -> Option<Vec<(Test<'static>, &'static syn::Block)>> {
        let test = self.test(&i.cond).filter(|_| leaves(&i.then_branch))?;
        let Some((_, other)) = &i.else_branch else { return Some(vec![(test, &i.then_branch)]) };
        let Expr::If(other) = &**other else { return None };
        let mut all = vec![(test, &i.then_branch)];
        all.extend(self.leaving(other)?);
        (!all.iter().any(|(t, _)| t.negative)).then_some(all)
    }

    /// `match kind { A => return 1, _ => {} } 0`: what comes after the match belongs to the one arm
    /// that goes on.
    fn goes_on(&self, item: Item) -> Option<String> {
        for (block, tail) in self.blocks(item) {
            if !tail {
                continue;
            }
            for (i, s) in block.stmts.iter().enumerate() {
                let (Stmt::Expr(Expr::Match(m), _), Some(next)) = (s, block.stmts.get(i + 1)) else {
                    continue;
                };
                let nothing = |e: &Expr| matches!(e, Expr::Block(b) if b.block.stmts.is_empty());
                let (on, left): (Vec<_>, Vec<_>) = m.arms.iter().partition(|a| nothing(&a.body));
                let [on] = &on[..] else { continue };
                let end = at(block.stmts.last()?).end;
                let rest = &self.text[at(next).start..end];
                if left.is_empty()
                    || !left.iter().all(|a| leaves_expr(&a.body))
                    || rest.lines().count() > REST
                {
                    continue;
                }
                let mut edits = Edits::new(&self.text);
                for a in left {
                    if let Expr::Return(r) = &*a.body {
                        let value = r.expr.as_ref().map_or("{}", |e| self.at(&**e));
                        edits.instead(at(&*a.body), value);
                    }
                }
                let returned = match block.stmts.last() {
                    Some(last @ Stmt::Expr(Expr::Return(r), _)) => {
                        let value = r.expr.as_ref().map_or("", |e| self.at(&**e));
                        format!("{}{value}", &self.text[at(next).start..at(last).start])
                    }
                    _ => rest.to_string(),
                };
                edits.instead(at(&*on.body), format!("{{\n{returned}\n}}"));
                edits.instead(at(s).end..end, "");
                return Some(edits.rendered(&(0..self.text.len())));
            }
        }
        None
    }

    fn chain_at(&self, block: &'static syn::Block, from: usize, tail: bool) -> Option<String> {
        let mut tests: Vec<(Test, &'static syn::Block)> = Vec::new();
        let mut rest = from;
        let mut last = None;
        for s in &block.stmts[from..] {
            let Stmt::Expr(Expr::If(i), _) = s else { break };
            let Some(mut found) = self.leaving(i) else { break };
            let first = tests.first().map_or(&found[0].0, |t| &t.0);
            let same = |t: &Test| t.subject == first.subject && t.pattern.of == first.pattern.of;
            if !found.iter().all(|(t, _)| same(t)) {
                break;
            }
            rest += 1;
            if found[0].0.negative {
                last = found.pop();
                break;
            }
            tests.append(&mut found);
        }
        if tests.is_empty() || tests.len() + usize::from(last.is_some()) < 2 {
            return None;
        }
        let after = &block.stmts[rest..];
        let end = at(block.stmts.last()?).end;
        let rest = if after.is_empty() { "" } else { &self.text[at(&after[0]).start..end] };
        let covered = self.covers(tests.iter().map(|t| &t.0));
        if last.is_none() && !covered && rest.lines().count() > REST {
            return None;
        }
        let head = self.head(tests.iter().map(|t| &t.0).chain(last.iter().map(|l| &l.0)))?;
        let mut arms = String::new();
        for (t, b) in &tests {
            let body = self.body_of(t, &head, b, tail);
            arms.push_str(&self.arm(&self.kinds.written(&t.pattern), &t.guard, &body));
        }
        let rest = match after.last() {
            Some(Stmt::Expr(Expr::Return(_), _)) if tail => {
                let whole = at(after.last()?);
                let value =
                    self.text[whole.clone()].trim_end_matches(';').trim_start_matches("return").trim();
                format!("{}{value}", &self.text[at(&after[0]).start..whole.start])
            }
            _ => rest.to_string(),
        };
        if let Some((t, b)) = &last {
            arms.push_str(&self.arm(&self.kinds.written(&t.pattern), &[], &rest));
            if !self.covers(tests.iter().map(|t| &t.0).chain([t])) {
                arms.push_str(&self.arm("_", &[], &self.body(b, tail)));
            }
        } else if !covered {
            arms.push_str(&self.arm("_", &[], &rest));
        }
        Some(format!("match {head} {{\n{arms}}}"))
    }

    /// What all of the tests are held against: what one of them takes over all do.
    fn head<'t>(&self, tests: impl Iterator<Item = &'t Test<'static>>) -> Option<String> {
        let mut found: Option<(bool, String)> = None;
        for t in tests {
            let text = self.at(t.head).to_string();
            match &found {
                Some((true, other)) if t.lets && *other != text => {
                    if text.strip_prefix('&') != Some(other) {
                        if other.strip_prefix('&') != Some(&text) {
                            return None;
                        }
                        found = Some((true, text));
                    }
                }
                Some((lets, _)) if *lets || !t.lets => {}
                _ => found = Some((t.lets, text)),
            }
        }
        found.map(|f| f.1)
    }

    /// Whether the tests leave no kind out.
    fn covers<'t>(&self, tests: impl Iterator<Item = &'t Test<'static>>) -> bool {
        let mut of = "";
        let mut names: HashSet<&str> = HashSet::new();
        for t in tests {
            of = &t.pattern.of;
            if t.guard.is_empty() {
                names.extend(t.pattern.alts.iter().map(|a| a.name.as_str()));
            }
        }
        self.kinds.enums.get(of).is_some_and(|all| all.iter().all(|v| names.contains(v.name.as_str())))
    }

    /// `if`, `else if` and so on, all of one object.
    fn else_chain(&self, item: Item) -> Option<String> {
        let mut tails = HashSet::new();
        self::tails(&item.block, &mut tails);
        let mut f = |e: &Expr| -> Option<(At, String)> {
            // SAFETY: the function stays in memory: it is leaked where it is parsed.
            let e: &'static Expr = unsafe { &*std::ptr::from_ref(e) };
            let mut tests: Vec<(Test, &'static syn::Block)> = Vec::new();
            let mut at_hand = e;
            let last = loop {
                let Expr::If(i) = at_hand else { break Some(at_hand) };
                let Some(test) = self.test(&i.cond).filter(|t| {
                    !t.negative
                        && tests.first().is_none_or(|(f, _): &(Test, _)| {
                            f.subject == t.subject && f.pattern.of == t.pattern.of
                        })
                }) else {
                    break Some(at_hand);
                };
                tests.push((test, &i.then_branch));
                match &i.else_branch {
                    Some((_, e)) => at_hand = e,
                    None => break None,
                }
            };
            if tests.is_empty() {
                return None;
            }
            // The last branch can start with what is left to test.
            let tail = |b: &syn::Block| tails.contains(&at(b).start);
            let more = match last {
                Some(Expr::Block(b)) => match b.block.stmts.first() {
                    Some(Stmt::Expr(Expr::If(i), _)) if i.else_branch.is_none() && leaves(&i.then_branch) => {
                        self.test(&i.cond)
                            .filter(|t| t.negative && t.subject == tests[0].0.subject)
                            .map(|t| (t, &i.then_branch, &b.block))
                    }
                    _ => None,
                },
                _ => None,
            };
            if tests.len() + usize::from(more.is_some()) < 2 {
                return None;
            }
            let head = self.head(tests.iter().map(|t| &t.0).chain(more.iter().map(|m| &m.0)))?;
            let covered = self.covers(tests.iter().map(|t| &t.0));
            let mut arms = String::new();
            for (t, b) in &tests {
                let body = self.body_of(t, &head, b, tail(b));
                arms.push_str(&self.arm(&self.kinds.written(&t.pattern), &t.guard, &body));
            }
            if let Some((t, fails, block)) = &more {
                let rest = &block.stmts[1..];
                let end = at(*block).end - 1;
                let rest = rest.first().map_or("", |s| &self.text[at(s).start..end]);
                arms.push_str(&self.arm(&self.kinds.written(&t.pattern), &[], rest));
                if !self.covers(tests.iter().map(|t| &t.0).chain([t])) {
                    arms.push_str(&self.arm("_", &[], &self.body(fails, tail(block))));
                }
            } else if !covered {
                let body = match last {
                    Some(Expr::Block(b)) => self.body(&b.block, tail(&b.block)),
                    Some(e) => self.at(e).to_string(),
                    None => String::new(),
                };
                arms.push_str(&self.arm("_", &[], &body));
            }
            Some((at(e), format!("match {head} {{\n{arms}}}")))
        };
        let mut first = First { f: &mut f, found: None };
        first.visit_block(&item.block);
        let (part, new) = first.found?;
        Some(format!("{}{new}{}", &self.text[..part.start], &self.text[part.end..]))
    }

    // ---- names for fields

    /// `let b = n;`, where neither changes: `b` is `n`.
    fn copied(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            for (i, s) in block.stmts.iter().enumerate() {
                let Stmt::Local(l) = s else { continue };
                let (Pat::Ident(new), Some(init)) = (&l.pat, &l.init) else { continue };
                let Expr::Path(old) = &*init.expr else { continue };
                let Some(old) = old.path.get_ident().map(ToString::to_string) else { continue };
                let name = new.ident.to_string();
                if new.mutability.is_some()
                    || new.by_ref.is_some()
                    || old.starts_with(char::is_uppercase)
                    || self.changes(item, &old)
                    || self.changes(item, &name)
                {
                    continue;
                }
                let mut edits = Edits::new(&self.text);
                let mut fine = true;
                // What takes the old name for itself in between would take the uses, too.
                let mut inner = HashSet::new();
                block.stmts[i + 1..].iter().for_each(|s| bound_in(s, &mut inner));
                fine &= !inner.contains(&old);
                walk(
                    &[Part::Stmts(&block.stmts[i + 1..])],
                    &name,
                    &mut |e, parent| {
                        if super::syntax::is_name(e, &name) {
                            let short = *parent == Parent::Shorthand;
                            edits.put(at(e), if short { format!("{name}: {old}") } else { old.clone() });
                        }
                    },
                    &mut |shown, _| fine &= shown != name,
                );
                if fine {
                    edits.without(at(s));
                    return Some(edits.rendered(&(0..self.text.len())));
                }
            }
        }
        None
    }

    /// `let item2 = ..;`, where nothing asks for the `item` before it any more, is another `item`.
    fn unnumbered(&self, item: Item) -> Option<String> {
        let words = self.words(item);
        for (block, _) in self.blocks(item) {
            for (i, s) in block.stmts.iter().enumerate() {
                let Stmt::Local(l) = s else { continue };
                let Pat::Ident(new) = &l.pat else { continue };
                let name = new.ident.to_string();
                let base = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
                if base == name || !words.contains(base) || super::named::is_keyword(base) {
                    continue;
                }
                let rest = &block.stmts[i + 1..];
                let mut inner = HashSet::new();
                rest.iter().for_each(|s| bound_in(s, &mut inner));
                let taken = std::cell::Cell::new(inner.contains(base));
                walk(
                    &[Part::Stmts(rest)],
                    base,
                    &mut |e, _| taken.set(taken.get() || super::syntax::is_name(e, base)),
                    &mut |shown, _| taken.set(taken.get() || shown == base),
                );
                if taken.get() {
                    continue;
                }
                let mut edits = Edits::new(&self.text);
                edits.put(at(&new.ident), base);
                let texts = std::cell::RefCell::new(Vec::new());
                walk(
                    &[Part::Stmts(rest)],
                    &name,
                    &mut |e, parent| {
                        if super::syntax::is_name(e, &name) {
                            let short = *parent == Parent::Shorthand;
                            edits
                                .put(at(e), if short { format!("{name}: {base}") } else { base.to_string() });
                        }
                    },
                    &mut |shown, all| {
                        if shown == name {
                            texts.borrow_mut().push(all);
                        }
                    },
                );
                for all in texts.into_inner() {
                    let text = self.text[all.clone()].to_string();
                    let text = text.replace(&format!("{{{name}}}"), &format!("{{{base}}}"));
                    edits.put(all, text.replace(&format!("{{{name}:"), &format!("{{{base}:")));
                }
                return Some(edits.rendered(&(0..self.text.len())));
            }
        }
        None
    }

    fn sites(&self, item: Item) -> Vec<Site<'static>> {
        struct All<'f, 'k> {
            f: &'f Function<'k>,
            out: Vec<Site<'static>>,
        }
        impl Visit<'static> for All<'_, '_> {
            fn visit_block(&mut self, b: &'static syn::Block) {
                for (i, s) in b.stmts.iter().enumerate() {
                    if let Stmt::Local(l) = s
                        && let Some(init) = &l.init
                        && init.diverge.is_some()
                    {
                        self.add(&l.pat, &init.expr, vec![Part::Stmts(&b.stmts[i + 1..])]);
                    }
                }
                visit::visit_block(self, b);
            }
            fn visit_expr_match(&mut self, m: &'static syn::ExprMatch) {
                for a in &m.arms {
                    let guard = a.guard.as_ref().map(|g| Part::Expr(&g.1));
                    self.add(&a.pat, &m.expr, guard.into_iter().chain([Part::Expr(&a.body)]).collect());
                }
                visit::visit_expr_match(self, m);
            }
            fn visit_expr_if(&mut self, i: &'static syn::ExprIf) {
                let mut all = Vec::new();
                conditions(&i.cond, &mut all);
                for (n, e) in all.iter().enumerate() {
                    if let Expr::Let(l) = bare(e) {
                        let mut parts: Vec<Part> = all[n + 1..].iter().map(|e| Part::Expr(e)).collect();
                        parts.push(Part::Stmts(&i.then_branch.stmts));
                        self.add(&l.pat, &l.expr, parts);
                    }
                }
                visit::visit_expr_if(self, i);
            }
            fn visit_macro(&mut self, m: &'static syn::Macro) {
                if let Some((e, p, Some(guard))) = tested(m) {
                    self.add(p, e, vec![Part::Expr(guard)]);
                }
                for e in super::syntax::arguments(m).unwrap_or_default() {
                    self.visit_expr(e);
                }
            }
        }
        impl All<'_, '_> {
            fn add(&mut self, pat: &'static Pat, head: &'static Expr, parts: Vec<Part<'static>>) {
                if let Some(pattern) = self.f.kinds.pattern(pat, &self.f.own()) {
                    self.out.push(Site { pattern, pat_at: at(pat), head, parts });
                }
            }
        }
        let mut all = All { f: self, out: Vec::new() };
        all.visit_block(&item.block);
        all.out
    }

    /// What reads a field of the object of a test, in the parts where it holds: the accessor's name,
    /// the call, and what that is a part of.
    fn reads(
        &self,
        subject: &Subject,
        pattern: &Pattern,
        parts: &[Part<'static>],
    ) -> Vec<(String, At, Parent)> {
        let mut out = Vec::new();
        let start = subject.base.split(['.', '[']).next().unwrap_or_default().to_string();
        walk(
            parts,
            &start,
            &mut |e, parent| {
                let Expr::MethodCall(c) = e else { return };
                let name = c.method.to_string();
                let Some(accessor) = self.kinds.accessors.get(&(pattern.of.clone(), name.clone())) else {
                    return;
                };
                let all = accessor.how.is_empty()
                    && pattern.alts.iter().all(|a| accessor.variants.contains(&a.name));
                if all && c.args.is_empty() && plain(place(&c.receiver)) == subject.base {
                    out.push((name, at(e), parent.clone()));
                }
            },
            &mut |_, _| {},
        );
        out
    }

    /// The name for a field in a pattern: that of the field, if nothing else there has it.
    fn name_for(&self, of: &str, alt: &str, field: &str, words: &HashSet<String>) -> Option<String> {
        let (name, ty, _) = self.kinds.field(of, alt, field)?;
        let base = if name == "0" {
            let plain = ty.starts_with(|c: char| !c.is_uppercase()) || ty.contains('<') || ty == "String";
            let of = if plain { "value" } else { ty.rsplit("::").next()?.trim_end_matches("Id") };
            super::snake(of)
        } else {
            name.clone()
        };
        if !words.contains(&base) {
            return Some(base);
        }
        let short = if base == "value" { "it".to_string() } else { base.chars().next()?.to_string() };
        (!words.contains(&short)).then_some(short)
    }

    /// Whether names in the pattern are of borrows, whatever the pattern says.
    fn lends(&self, item: Item, head: &Expr) -> bool {
        match head {
            Expr::Paren(p) => self.lends(item, &p.expr),
            Expr::Reference(_) => true,
            Expr::Path(p) => {
                let name = p.path.get_ident().map(ToString::to_string).unwrap_or_default();
                self.is_borrow(item, &name).unwrap_or(true)
            }
            _ => false,
        }
    }

    /// Whether the object cannot change while the name is there.
    fn steady(&self, item: Item, head: &Expr) -> bool {
        let e = place(head);
        let Expr::Path(p) = e else { return false };
        let name = p.path.get_ident().map(ToString::to_string).unwrap_or_default();
        if self.changes(item, &name) {
            return false;
        }
        let shared = |r: &syn::Receiver| r.mutability.is_none();
        if name == "self" {
            return item.sig.receiver().is_some_and(shared);
        }
        !item.sig.inputs.iter().any(|p| match p {
            syn::FnArg::Typed(t) => {
                walk::binds(&t.pat, &name)
                    && matches!(&*t.ty, syn::Type::Reference(r) if r.mutability.is_some())
            }
            _ => false,
        })
    }

    /// How a use of a name for a field is written: `value` or `*value`.
    fn used(name: &str, copies: bool, borrowed: bool, boxed: bool, parent: &Parent) -> String {
        match parent {
            Parent::Shorthand if copies && borrowed => format!("{name}: *{name}"),
            Parent::Receiver(method) if boxed && method == "clone" => format!("(**{name})"),
            Parent::Looked if boxed && borrowed => format!("**{name}"),
            // These are there for what lends, too, and want another one of that.
            Parent::Receiver(method)
                if copies && borrowed && matches!(method.as_str(), "max" | "min" | "clamp") =>
            {
                format!("(*{name})")
            }
            Parent::Receiver(_) | Parent::Field | Parent::Shown | Parent::Shorthand => name.to_string(),
            _ if copies && borrowed => format!("*{name}"),
            _ => name.to_string(),
        }
    }

    /// Reads of the fields of an object whose kind a pattern knows: the pattern gives them names.
    fn taken_apart(&self, item: Item) -> Option<String> {
        let words = self.words(item);
        for site in self.sites(item) {
            let Some(subject) = self.subject(site.head, &site.pattern.of) else { continue };
            let reads = self.reads(&subject, &site.pattern, &site.parts);
            let Some((name, ..)) = reads.first() else { continue };
            let accessor = &self.kinds.accessors[&(site.pattern.of.clone(), name.clone())];
            let mine: Vec<&(String, At, Parent)> = reads.iter().filter(|r| r.0 == *name).collect();
            let mut pattern = site.pattern.clone();
            let of = pattern.of.clone();
            let has = |a: &Alt| a.binds.iter().find(|b| b.field == accessor.field).cloned();
            let known = has(&pattern.alts[0]);
            if !pattern.alts.iter().all(|a| has(a) == known) {
                continue;
            }
            let lends = self.lends(item, site.head);
            let bind = match &known {
                Some(b) => b.clone(),
                None => {
                    // Where the names of the whole function leave none, only those that see it count.
                    let mut near = HashSet::new();
                    for part in &site.parts {
                        match part {
                            Part::Stmts(all) => {
                                all.iter().for_each(|s| names_in(s.to_token_stream(), &mut near))
                            }
                            Part::Expr(e) => names_in(e.to_token_stream(), &mut near),
                        }
                    }
                    let own = &pattern.alts[0];
                    near.extend(own.binds.iter().map(|b| b.name.clone()));
                    let named = |words| self.name_for(&of, &own.name, &accessor.field, words);
                    let Some(name) = named(&words).or_else(|| named(&near)) else {
                        continue;
                    };
                    let by_ref = !lends && !(accessor.copies && self.steady(item, site.head));
                    Bind { field: accessor.field.clone(), name, by_ref, changes: false }
                }
            };
            let mut edits = Edits::new(&self.text);
            if known.is_none() {
                for a in &mut pattern.alts {
                    let all = &self.kinds.variant(&of, &a.name)?.fields;
                    let place = |f: &str| all.iter().position(|x| x.0 == f);
                    a.binds.push(bind.clone());
                    a.binds.sort_by_key(|b| place(&b.field));
                }
                edits.put(site.pat_at.clone(), self.kinds.written(&pattern));
            }
            let ty = &self.kinds.field(&of, &pattern.alts[0].name, &accessor.field)?.1;
            let boxed = ty.starts_with("Box<") || ty.starts_with("Rc<");
            for (_, part, parent) in mine {
                let borrowed = lends || bind.by_ref;
                edits.put(part.clone(), Self::used(&bind.name, accessor.copies, borrowed, boxed, parent));
            }
            return Some(edits.rendered(&(0..self.text.len())));
        }
        None
    }

    /// What the pattern of a test is held against, where it was `matches!`.
    fn new_head(&self, item: Item, head: &Expr) -> String {
        let text = self.at(head);
        match head {
            Expr::Reference(_) => text.to_string(),
            Expr::Path(p) => {
                let name = p.path.get_ident().map(ToString::to_string).unwrap_or_default();
                if self.is_borrow(item, &name).unwrap_or(true) {
                    text.to_string()
                } else {
                    format!("&{text}")
                }
            }
            Expr::Unary(u) if matches!(&*u.expr, Expr::Path(_)) => self.at(&*u.expr).to_string(),
            _ => format!("&{text}"),
        }
    }

    /// `if matches!(n, Node::Neg { .. }) && n.inner() ..`: a pattern gives `inner` its name.
    fn tested(&self, item: Item) -> Option<String> {
        struct Ifs(Vec<&'static syn::ExprIf>);
        impl Visit<'static> for Ifs {
            fn visit_expr_if(&mut self, i: &'static syn::ExprIf) {
                self.0.push(i);
                visit::visit_expr_if(self, i);
            }
        }
        let mut ifs = Ifs(Vec::new());
        ifs.visit_block(&item.block);
        for i in ifs.0 {
            let mut all = Vec::new();
            conditions(&i.cond, &mut all);
            for (n, e) in all.iter().enumerate() {
                let Some(t) = self.matches(e).filter(|t| t.guard.is_empty()) else { continue };
                let mut parts: Vec<Part> = all[n + 1..].iter().map(|e| Part::Expr(e)).collect();
                parts.push(Part::Stmts(&i.then_branch.stmts));
                if self.reads(&t.subject, &t.pattern, &parts).is_empty() {
                    continue;
                }
                let new = format!("let {} = {}", self.kinds.written(&t.pattern), self.new_head(item, t.head));
                let mut edits = Edits::new(&self.text);
                edits.put(at(*e), new);
                return Some(edits.rendered(&(0..self.text.len())));
            }
        }
        None
    }

    /// `matches!(n, Node::Num { .. }) && n.value() == 0`: the second part is the pattern's guard.
    fn guarded(&self, item: Item) -> Option<String> {
        let mut f = |e: &Expr| -> Option<String> {
            // SAFETY: the function stays in memory: it is leaked where it is parsed.
            let e: &'static Expr = unsafe { &*std::ptr::from_ref(e) };
            if !matches!(e, Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_))) {
                return None;
            }
            let mut all = Vec::new();
            conditions(e, &mut all);
            for (n, one) in all.iter().enumerate() {
                let Some(t) = self.matches(one).filter(|t| t.guard.is_empty()) else { continue };
                let uses =
                    |e: &&'static Expr| !self.reads(&t.subject, &t.pattern, &[Part::Expr(e)]).is_empty();
                let Some(last) = all[n + 1..].iter().rposition(uses) else { continue };
                let last = n + 1 + last;
                let guard = &self.text[at(all[n + 1]).start..at(all[last]).end];
                let new = format!(
                    "matches!({}, {} if {guard})",
                    self.new_head(item, t.head),
                    self.kinds.written(&t.pattern)
                );
                let mut edits = Edits::new(&self.text);
                edits.put(at(*one).start..at(all[last]).end, new);
                return Some(edits.rendered(&(0..self.text.len())));
            }
            None
        };
        let mut first = First { f: &mut f, found: None };
        first.visit_block(&item.block);
        first.found
    }

    /// `if !matches!(n, Node::Var { .. }) { return; }` before something that reads the name.
    fn let_else(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            for (i, s) in block.stmts.iter().enumerate() {
                let Stmt::Expr(Expr::If(test), _) = s else { continue };
                if test.else_branch.is_some() || !leaves(&test.then_branch) {
                    continue;
                }
                let Some(t) = self.test(&test.cond).filter(|t| t.negative && t.guard.is_empty()) else {
                    continue;
                };
                let parts = [Part::Stmts(&block.stmts[i + 1..])];
                if self.reads(&t.subject, &t.pattern, &parts).is_empty() {
                    continue;
                }
                let pattern = self.kinds.written(&t.pattern);
                let pattern = if t.pattern.alts.len() > 1 { format!("({pattern})") } else { pattern };
                let fails = only_fails(&test.then_branch) || test.then_branch.stmts.len() == 1;
                let other = self.inside(&test.then_branch).trim();
                let other = if fails { format!("{{ {other} }}") } else { format!("{{\n{other}\n}}") };
                let new = format!("let {pattern} = {} else {other};", self.new_head(item, t.head));
                let mut edits = Edits::new(&self.text);
                edits.put(at(s), new);
                return Some(edits.rendered(&(0..self.text.len())));
            }
        }
        None
    }

    /// `match *n { Node::Neg { ref inner } => .. }` is `match n { Node::Neg { inner } => .. }`.
    fn borrowed(&self, item: Item) -> Option<String> {
        let sites = self.sites(item);
        let mut done: HashSet<usize> = HashSet::new();
        for site in &sites {
            let start = at(site.head).start;
            if !done.insert(start) || matches!(site.head, Expr::Reference(_)) {
                continue;
            }
            let all: Vec<&Site> = sites.iter().filter(|s| at(s.head).start == start).collect();
            let binds = || all.iter().flat_map(|s| s.pattern.alts.iter().flat_map(|a| &a.binds));
            if !binds().any(|b| b.by_ref) || !self.knows_all(item, site.head, all.len()) {
                continue;
            }
            let mut edits = Edits::new(&self.text);
            let mut head = self.new_head(item, site.head);
            if let Some(place) = head.strip_prefix('&').filter(|_| binds().any(|b| b.changes)) {
                head = format!("&mut {place}");
            }
            edits.put(at(site.head), head);
            let mut fine = true;
            for s in all {
                let mut pattern = s.pattern.clone();
                for b in pattern.alts[0].binds.iter().filter(|b| !b.by_ref) {
                    walk(
                        &s.parts,
                        &b.name,
                        &mut |e, parent| {
                            if super::syntax::is_name(e, &b.name) {
                                edits.put(at(e), Self::used(&b.name, true, true, false, parent));
                            }
                        },
                        &mut |_, _| {},
                    );
                }
                let binds = pattern.alts.iter_mut().flat_map(|a| &mut a.binds);
                binds.for_each(|b| (b.by_ref, b.changes) = (false, false));
                fine &= !pattern.alts.is_empty();
                edits.put(s.pat_at.clone(), self.kinds.written(&pattern));
            }
            if fine {
                return Some(edits.rendered(&(0..self.text.len())));
            }
        }
        None
    }

    /// Whether all arms of the `match` that looks at `head` are ones that are known, or have no names.
    fn knows_all(&self, item: Item, head: &Expr, known: usize) -> bool {
        struct Arms {
            head: usize,
            count: Option<usize>,
        }
        impl<'a> Visit<'a> for Arms {
            fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
                if at(&*m.expr).start == self.head {
                    let named = m.arms.iter().filter(|a| !matches!(a.pat, Pat::Wild(_)));
                    self.count = Some(named.count());
                }
                visit::visit_expr_match(self, m);
            }
        }
        let mut arms = Arms { head: at(head).start, count: None };
        arms.visit_block(&item.block);
        arms.count.is_none_or(|c| c == known)
    }
}

/// The names that something in a statement is given.
fn bound_in(s: &Stmt, out: &mut HashSet<String>) {
    struct Names<'o>(&'o mut HashSet<String>);
    impl<'a> Visit<'a> for Names<'_> {
        fn visit_pat(&mut self, p: &'a Pat) {
            walk::names_of(p, self.0);
        }
    }
    Names(out).visit_stmt(s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_that_is_not_rust_stays_as_it_was() {
        let old = "fn one(x: i32) -> bool {\n    x as usize > 1\n}\n\nimpl Ship {\n    const fn two() -> i32 {\n        2\n    }\n}\n";
        let new = old.replace("x as usize > 1", "x as usize < x.len()").replace("        2", "        3");
        let broken = Functions::broken(old, &new);
        assert_eq!(broken.keys().collect::<Vec<_>>(), ["::one"]);
        let text = Functions::kept(old, &new, &broken.into_keys().collect());
        assert_eq!(text, old.replace("        2", "        3"));
        assert!(Functions::broken(old, &text).is_empty());
    }

    #[test]
    fn tests_of_a_value_and_of_a_loan_of_it_are_one_match() {
        let text = "enum Job {\nFee { of: usize },\nLetter(String),\n}\nstruct Bank {\njobs: Vec<Job>,\n}\nimpl Bank {\nfn work(&mut self, i: usize) {\nlet job = self.jobs[i].clone();\nif let Job::Fee { of } = job {\nself.pay(of);\n} else if let Job::Letter(letter) = &job {\nself.send(letter, letter.len());\n}\n}\n}\n";
        let (new, _) = armed(text, &HashMap::new()).unwrap();
        let new = new.split_once(".clone();\n").unwrap().1;
        assert_eq!(
            new,
            "match job {\nJob::Fee { of } => {\nself.pay(of);\n}\nJob::Letter(letter) => {\nself.send(&letter, letter.len());\n}\n}\n}\n}\n"
        );
    }
}
