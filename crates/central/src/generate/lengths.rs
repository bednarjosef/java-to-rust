//! How long the lists of a function are, as far as its text tells: `vec![0; n]` has `n` elements, and
//! `let n = rows.len();` is what `rows` has, as long as nothing puts anything into it or takes
//! something out.

use super::edits::at;
use super::syntax::{all_functions, arguments, bare, is_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt, Type};

/// A number that stays what it is all through the function, and how much is added to it.
#[derive(Clone, PartialEq, Debug)]
pub struct End {
    pub base: String,
    pub more: i64,
}

/// That a list has that many elements, or each of its elements has, in a part of the text.
struct Fact {
    list: String,
    of_rows: bool,
    end: End,
    from: usize,
    to: usize,
    /// Its length was asked for.
    asked: bool,
}

pub struct Lengths<'a> {
    types: &'a Types,
    locals: &'a Locals<'a>,
    names: Names,
    /// The object is only lent to the function.
    lent: bool,
    facts: Vec<Fact>,
    /// The lists that something may make longer or shorter, or whose rows it may exchange.
    moved: HashSet<String>,
    moved_rows: HashSet<String>,
}

/// The parameters of the program's functions, by name.
pub type Params = HashMap<String, Vec<Vec<Type>>>;

pub fn params(file: &syn::File) -> Params {
    let mut out: Params = HashMap::new();
    for (_, _, sig, _) in all_functions(file) {
        let types = sig.inputs.iter().filter_map(|p| match p {
            syn::FnArg::Typed(p) => Some((*p.ty).clone()),
            syn::FnArg::Receiver(_) => None,
        });
        out.entry(sig.ident.to_string()).or_default().push(types.collect());
    }
    out
}

pub fn tokens(e: &impl ToTokens) -> String {
    e.to_token_stream().to_string()
}

/// How often a function gives each name to something, and whether that can change.
#[derive(Default)]
pub struct Names(HashMap<String, (usize, bool)>);

impl Names {
    pub fn of(sig: &syn::Signature, block: &syn::Block) -> Names {
        let mut names = Names::default();
        names.visit_signature(sig);
        names.visit_block(block);
        names
    }

    /// Whether all that has the name stays what it is.
    pub fn stay(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|n| !n.1)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// Whether one thing in the function has the name.
    pub fn once(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|n| n.0 == 1)
    }
}

impl<'a> Visit<'a> for Names {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        let known = self.0.entry(p.ident.to_string()).or_default();
        known.0 += 1;
        known.1 |= p.mutability.is_some();
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

fn whole(e: &Expr) -> Option<i64> {
    match bare(e) {
        Expr::Lit(l) => match &l.lit {
            syn::Lit::Int(n) => n.base10_parse().ok(),
            _ => None,
        },
        _ => None,
    }
}

/// The list in `list.len()`.
fn measured(e: &Expr) -> Option<&Expr> {
    match bare(e) {
        Expr::Cast(c) if tokens(&*c.ty) == "i32" => measured(&c.expr),
        Expr::MethodCall(m) if m.method == "len" && m.args.is_empty() => Some(&m.receiver),
        _ => None,
    }
}

/// `value` and `n` for `vec![value; n]` and `[value; n]`.
pub fn many(e: &Expr) -> Option<(Expr, Expr)> {
    match e {
        Expr::Repeat(r) => Some(((*r.expr).clone(), (*r.len).clone())),
        Expr::Macro(m) if m.mac.path.is_ident("vec") && tokens(&m.mac.tokens).contains(';') => {
            let [value, n] = arguments(&m.mac)?[..] else { return None };
            // `vec![f(a; b)]` is no such thing.
            m.mac
                .parse_body_with(|input: syn::parse::ParseStream| {
                    let _: Expr = input.parse()?;
                    let _: syn::Token![;] = input.parse()?;
                    input.parse::<Expr>()
                })
                .ok()?;
            Some((value.clone(), n.clone()))
        }
        _ => None,
    }
}

/// Whether the statements before it say that what comes after them is not reached.
fn leaves(b: &syn::Block) -> bool {
    match b.stmts.last() {
        Some(Stmt::Expr(e, _)) => {
            matches!(e, Expr::Return(_) | Expr::Continue(_) | Expr::Break(_))
                || matches!(e, Expr::Macro(m) if m.mac.path.is_ident("panic"))
        }
        Some(Stmt::Macro(m)) => m.mac.path.is_ident("panic"),
        _ => false,
    }
}

impl<'a> Lengths<'a> {
    pub fn new(
        types: &'a Types,
        locals: &'a Locals<'a>,
        params: &Params,
        sig: &syn::Signature,
        block: &syn::Block,
    ) -> Lengths<'a> {
        let mut found = Lengths {
            types,
            locals,
            names: Names::of(sig, block),
            lent: sig.receiver().is_some_and(|r| r.mutability.is_none() && r.reference.is_some()),
            facts: Vec::new(),
            moved: HashSet::new(),
            moved_rows: HashSet::new(),
        };
        // What is given as a list that can grow does so where nothing here says it.
        for p in &sig.inputs {
            if let syn::FnArg::Typed(p) = p
                && let Type::Reference(r) = &*p.ty
                && r.mutability.is_some()
                && !matches!(&*r.elem, Type::Slice(_) | Type::Array(_))
                && let Pat::Ident(name) = &*p.pat
            {
                found.moved.insert(name.ident.to_string());
            }
        }
        let mut moves =
            Moves { params, lists: &mut found.moved, rows: &mut found.moved_rows, rounds: Vec::new() };
        moves.visit_block(block);
        for (row, list) in std::mem::take(&mut moves.rounds).into_iter().rev() {
            if moves.lists.contains(&row) {
                moves.rows.insert(list);
            }
        }
        let mut facts = Facts { to: at(block).end, rounds: Vec::new(), found };
        // A name for the rows of a list whose rows are known only later in the text.
        for _ in 0..2 {
            facts.found.facts.clear();
            facts.visit_block(block);
            facts.rows();
        }
        facts.found
    }

    /// The number that the expression always is, if it stays the same all through the function.
    pub fn end(&self, e: &Expr) -> Option<End> {
        if let Some(more) = whole(e) {
            return Some(End { base: String::new(), more });
        }
        if let Expr::Binary(b) = bare(e) {
            let sign = match b.op {
                syn::BinOp::Add(_) => 1,
                syn::BinOp::Sub(_) => -1,
                _ => 0,
            };
            if let (Some(n), true) = (whole(&b.right), sign != 0) {
                let left = self.end(&b.left)?;
                return Some(End { more: left.more + sign * n, ..left });
            }
        }
        match bare(e) {
            // Of a number below 0 there would be no list.
            Expr::Cast(c) if tokens(&*c.ty) == "usize" && matches!(bare(&c.expr), Expr::Path(_)) => {
                self.end(&c.expr)
            }
            e => self.is_one(e, true).then(|| End { base: tokens(e), more: 0 }),
        }
    }

    /// Whether the value stays what it is as long as its names are the same things.
    pub fn stays(&self, e: &Expr) -> bool {
        self.is_one(e, false)
    }

    /// `once`: its names are the same things all through the function.
    fn is_one(&self, e: &Expr, once: bool) -> bool {
        match bare(e) {
            Expr::Lit(_) => true,
            Expr::Path(p) => p.path.get_ident().is_some_and(|n| {
                let n = n.to_string();
                self.names.stay(&n) && (!once || self.names.once(&n)) || !self.names.has(&n) && n.chars().all(|c| !c.is_lowercase())
            }),
            Expr::Field(f) => is_name(&f.base, "self") && self.lent,
            Expr::Cast(c) => self.is_one(&c.expr, once),
            Expr::Binary(b) => {
                let known = self.is_one(&b.left, once) && self.is_one(&b.right, once);
                known && !super::syntax::is_assignment(&b.op)
            }
            e => measured(e).is_some_and(|list| {
                let one = matches!(list, Expr::Path(p) if p.path.get_ident().is_some_and(|n| self.names.once(&n.to_string())));
                self.is_kept(list, false) && (one || !once || matches!(list, Expr::Field(_)))
            }),
        }
    }

    /// Whether the list has as many elements all through the function. `rows`: and so has each of them.
    fn is_kept(&self, list: &Expr, rows: bool) -> bool {
        match list {
            Expr::Path(p) => p.path.get_ident().is_some_and(|n| {
                let n = n.to_string();
                !self.moved.contains(&n) && !(rows && self.moved_rows.contains(&n))
            }),
            Expr::Field(f) => is_name(&f.base, "self") && self.lent,
            _ => false,
        }
    }

    /// Whether something before the place has asked the list for its length, so that it is there.
    pub fn asked(&self, list: &Expr, here: usize) -> bool {
        let list = tokens(list);
        self.facts.iter().any(|f| f.asked && f.list == list && f.from <= here && here < f.to)
    }

    /// How many elements the list has at a place in the text.
    pub fn of(&self, list: &Expr, here: usize) -> Vec<End> {
        let mut ends = Vec::new();
        if let Some(Type::Array(a)) = self.types.of(list, self.locals) {
            ends.extend(self.end(&a.len));
        }
        let (name, of_rows) = match list {
            Expr::Index(i) => (&*i.expr, true),
            _ => (list, false),
        };
        if self.is_kept(name, of_rows) {
            let name = tokens(name);
            // Another thing can have the same name.
            let same =
                |f: &&Fact| self.locals.known_from(&name, f.from) == self.locals.known_from(&name, here);
            let known = self.facts.iter().filter(|f| f.of_rows == of_rows && f.list == name).filter(same);
            ends.extend(known.filter(|f| f.from <= here && here < f.to).map(|f| f.end.clone()));
        }
        if self.is_kept(list, false) {
            ends.push(End { base: quote::quote!(#list.len()).to_string(), more: 0 });
        }
        ends
    }
}

/// Finds what is said of the lengths.
struct Facts<'a> {
    found: Lengths<'a>,
    /// Where the block ends that it is in.
    to: usize,
    /// The names for the elements of lists, with where they are known.
    rounds: Vec<(String, String, usize, usize)>,
}

impl Facts<'_> {
    fn add(&mut self, list: String, of_rows: bool, end: Option<End>, from: usize, to: usize) {
        if let Some(end) = end {
            self.found.facts.push(Fact { list, of_rows, end, from, to, asked: false });
        }
    }

    /// What asked the list itself for its length has said it.
    fn asked(&mut self, list: &Expr, end: Option<End>, from: usize) {
        if let Some(end) = end {
            let to = self.to;
            self.found.facts.push(Fact { list: tokens(list), of_rows: false, end, from, to, asked: true });
        }
    }

    /// What is known of the elements of a list is known of the names that they have.
    fn rows(&mut self) {
        for (row, list, from, to) in std::mem::take(&mut self.rounds) {
            let ends = self.found.facts.iter().filter(|f| f.of_rows && f.list == list);
            let ends: Vec<End> =
                ends.filter(|f| f.from <= from && from < f.to).map(|f| f.end.clone()).collect();
            if !self.found.moved_rows.contains(&list) {
                ends.into_iter().for_each(|end| self.add(row.clone(), false, Some(end), from, to));
            }
        }
    }

    fn round(&mut self, pat: &Pat, over: &Expr, from: usize, to: usize) {
        if let Some((row, list)) = round(pat, over) {
            self.rounds.push((row, list, from, to));
        }
    }

    /// `for row in rows { assert!(row.len() == n); }`: from then on each row of the list is known.
    fn each_row(&mut self, l: &syn::ExprForLoop) -> Option<()> {
        let stops = |s: &Stmt, word: &str| {
            let mut words = HashSet::new();
            super::syntax::names_in(s.to_token_stream(), &mut words);
            words.contains(word)
        };
        let at_first = l.body.stmts.iter().take_while(|s| !stops(s, "continue"));
        let (row, end) = at_first.chain(l.body.stmts.first()).find_map(checked)?;
        if l.body.stmts.iter().any(|s| stops(s, "break")) {
            return None;
        }
        let list = match (row, &*l.pat, bare(&l.expr)) {
            (Expr::Index(i), Pat::Ident(at_), Expr::Range(r))
                if is_name(&i.index, &at_.ident.to_string()) =>
            {
                let first =
                    matches!(r.limits, syn::RangeLimits::HalfOpen(_)) && whole(r.start.as_ref()?) == Some(0);
                let to = self.found.end(r.end.as_ref()?)?;
                let all = first && self.found.of(&i.expr, at(l).start).contains(&to);
                all.then(|| tokens(&*i.expr))?
            }
            (row, pat, over) => {
                let some = |word: &str| tokens(over).contains(word);
                let (name, list) = round(pat, over).filter(|_| !some(". skip") && !some(". take"))?;
                is_name(row, &name).then_some(list)?
            }
        };
        let end = self.found.end(end)?;
        self.add(list, true, Some(end), at(l).end, self.to);
        Some(())
    }
}

/// The list and its length, where the statement is `if row.len() != n { return; }` or
/// `assert!(row.len() == n);`.
fn checked(s: &Stmt) -> Option<(&Expr, &Expr)> {
    let test = match s {
        Stmt::Expr(Expr::If(i), _) if i.else_branch.is_none() && leaves(&i.then_branch) => &*i.cond,
        Stmt::Macro(m) if m.mac.path.is_ident("assert") => *arguments(&m.mac)?.first()?,
        _ => return None,
    };
    let Expr::Binary(b) = test else { return None };
    let is = match b.op {
        syn::BinOp::Ne(_) => matches!(s, Stmt::Expr(..)),
        syn::BinOp::Eq(_) => matches!(s, Stmt::Macro(_)),
        _ => false,
    };
    Some((measured(&b.left).filter(|_| is)?, &b.right))
}

/// The name that a loop or a closure gives to the elements of what it goes over, and the list.
fn round(pat: &Pat, over: &Expr) -> Option<(String, String)> {
    let (mut list, mut numbered) = (over, false);
    loop {
        list = match list {
            Expr::Reference(r) => &r.expr,
            Expr::Paren(p) => &p.expr,
            Expr::MethodCall(m) if m.method == "enumerate" => {
                numbered = true;
                &m.receiver
            }
            Expr::MethodCall(m) if ["iter", "iter_mut", "skip", "take"].iter().any(|n| m.method == n) => {
                &m.receiver
            }
            _ => break,
        };
    }
    let pat = match pat {
        Pat::Tuple(t) if numbered && t.elems.len() == 2 => &t.elems[1],
        pat if !numbered => pat,
        _ => return None,
    };
    let Pat::Ident(row) = pat else { return None };
    Some((row.ident.to_string(), tokens(list)))
}

impl<'a> Visit<'a> for Facts<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        let outer = std::mem::replace(&mut self.to, at(b).end);
        visit::visit_block(self, b);
        self.to = outer;
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        visit::visit_local(self, l);
        let pat = if let Pat::Type(t) = &l.pat { &*t.pat } else { &l.pat };
        let (Pat::Ident(name), Some(init)) = (pat, &l.init) else { return };
        let (name, from, to) = (name.ident.to_string(), at(l).end, self.to);
        if let Some(list) = measured(&init.expr) {
            if self.found.names.stay(&name) {
                self.asked(list, Some(End { base: name, more: 0 }), from);
            }
        } else if let Some((value, n)) = many(&init.expr) {
            let end = self.found.end(&n);
            self.add(name.clone(), false, end, from, to);
            if let Some((_, n)) = many(&value) {
                let end = self.found.end(&n);
                self.add(name, true, end, from, to);
            }
        }
    }

    fn visit_stmt(&mut self, s: &'a Stmt) {
        visit::visit_stmt(self, s);
        if let Some((list, end)) = checked(s) {
            let end = self.found.end(end);
            self.asked(list, end, at(s).end);
        }
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.round(&l.pat, &l.expr, at(&l.body).start, at(&l.body).end);
        visit::visit_expr_for_loop(self, l);
        self.each_row(l);
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        if let Some(Expr::Closure(c)) = m.args.first()
            && let Some(pat) = c.inputs.first()
        {
            self.round(pat, &m.receiver, at(c).start, at(c).end);
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Finds the lists that something can make longer or shorter.
struct Moves<'a> {
    params: &'a Params,
    lists: &'a mut HashSet<String>,
    rows: &'a mut HashSet<String>,
    /// The names that loops give to the elements of lists that they change.
    rounds: Vec<(String, String)>,
}

/// Methods after which a list has as many elements as before.
const KEEP: &str = "len is_empty iter iter_mut swap sort sort_by sort_by_key sort_unstable sort_unstable_by \
    sort_unstable_by_key fill copy_from_slice clone_from_slice clone to_vec first last get contains join \
    concat reverse binary_search binary_search_by partition_point windows chunks chunks_exact as_slice \
    rotate_left rotate_right starts_with ends_with split_at copied cloned as_ref max min";

/// Those of them that leave each element where it is, or another in its place that was in the list.
const KEEP_ROWS: &str = "len is_empty iter swap clone to_vec first last get contains reverse windows \
    chunks as_slice rotate_left rotate_right as_ref concat";

fn is_in(all: &str, method: &syn::Ident) -> bool {
    all.split_whitespace().any(|m| method == m)
}

impl Moves<'_> {
    /// The list changes. `rows`: another element takes the place of one of its own.
    fn moved(&mut self, e: &Expr, rows: bool) {
        match e {
            Expr::Index(i) if !rows => self.moved(&i.expr, true),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.moved(&u.expr, rows),
            _ => {
                let to = if rows { &mut *self.rows } else { &mut *self.lists };
                to.insert(tokens(e));
            }
        }
    }

    fn arguments<'a>(&mut self, function: Option<&syn::Ident>, args: impl Iterator<Item = &'a Expr>) {
        for (i, a) in args.enumerate() {
            let Expr::Reference(r) = a else { continue };
            if r.mutability.is_none() {
                continue;
            }
            let is_slice = |ty: &Type| matches!(ty, Type::Reference(r) if matches!(&*r.elem, Type::Slice(_) | Type::Array(_)));
            let known = function.and_then(|f| self.params.get(&f.to_string()));
            let keeps = known.is_some_and(|all| all.iter().all(|p| p.get(i).is_some_and(is_slice)));
            if !keeps {
                self.moved(&r.expr, false);
            }
            // What gets the whole list can put other rows into it.
            self.moved(&r.expr, true);
        }
    }
}

impl<'a> Visit<'a> for Moves<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Assign(a) => {
                self.moved(&a.left, false);
                self.moved(&a.left, true);
                if let Expr::Index(i) = &*a.left {
                    self.moved(&i.expr, true);
                }
            }
            Expr::MethodCall(m) => {
                if !is_in(KEEP, &m.method) {
                    self.moved(&m.receiver, false);
                }
                if !is_in(KEEP_ROWS, &m.method) {
                    self.moved(&m.receiver, true);
                }
                self.arguments(Some(&m.method), m.args.iter());
            }
            Expr::Call(c) => {
                let function = match &*c.func {
                    Expr::Path(p) => p.path.segments.last().map(|s| &s.ident),
                    _ => None,
                };
                self.arguments(function, c.args.iter());
            }
            // Where a loan of it goes else is not known.
            Expr::Let(_) | Expr::Struct(_) | Expr::Return(_) | Expr::Tuple(_) => {
                let mut lent = Lent(Vec::new());
                visit::visit_expr(&mut lent, e);
                lent.0.into_iter().for_each(|e| {
                    self.moved(e, false);
                    self.moved(e, true);
                });
            }
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        match round(&l.pat, &l.expr) {
            Some(round) => self.rounds.push(round),
            None => self.visit_expr(&l.expr),
        }
        self.visit_block(&l.body);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(init) = &l.init
            && let Expr::Reference(r) = &*init.expr
            && r.mutability.is_some()
        {
            self.moved(&r.expr, false);
            self.moved(&r.expr, true);
        }
        visit::visit_local(self, l);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// The places that are lent to be changed.
struct Lent<'a>(Vec<&'a Expr>);

impl<'a> Visit<'a> for Lent<'a> {
    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        if r.mutability.is_some() {
            self.0.push(&r.expr);
        }
        visit::visit_expr_reference(self, r);
    }
}
