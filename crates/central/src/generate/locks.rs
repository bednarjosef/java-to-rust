//! Locks as they are written by hand: `let mut list = list.lock().unwrap();` for what a block does with
//! the list, `list.lock().unwrap().push(x);` for the one thing that is done with it. And no lock is
//! held longer than what it is for: `while let Some(x) = queue.lock().unwrap().pop() { .. }` would hold
//! it for the whole of the body.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_name, names_in, parsed, times_alone};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt, UnOp};

pub const TAKEN: &str = ".lock().unwrap()";
const ROUNDS: usize = 100;

/// The program with its locks taken like that.
pub fn taken(text: &str) -> Option<String> {
    let clean = again_and_again(text, once);
    again_and_again(clean.as_deref().unwrap_or(text), doubled).or(clean)
}

/// The program with each lock that the head of a loop or a branch takes given back before the body.
pub fn released(text: &str) -> Option<String> {
    again_and_again(text, |text| {
        let file = parsed(text)?;
        let mut edits = Edits::new(text);
        let mut heads = Heads { edits: &mut edits, text, done: false };
        all_functions(&file).for_each(|(_, _, _, block)| heads.visit_block(block));
        let done = heads.done;
        done.then(|| edits.rendered(&(0..text.len())))
    })
}

pub fn again_and_again(text: &str, step: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut now: Option<String> = None;
    if text.contains(TAKEN) {
        for _ in 0..ROUNDS {
            let Some(next) = step(now.as_deref().unwrap_or(text)) else { break };
            now = Some(next);
        }
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut look = Look { edits: &mut edits, text, done: false };
    all_functions(&file).for_each(|(_, _, _, block)| look.visit_block(block));
    let done = look.done;
    done.then(|| edits.rendered(&(0..text.len())))
}

/// The program without one statement that takes a lock twice, and would wait for itself: `{ let n =
/// n.lock().unwrap(); *n + *n }` for `*n.lock().unwrap() + *n.lock().unwrap()`.
fn doubled(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut look = Doubled { edits: &mut edits, text, done: false };
    all_functions(&file).for_each(|(_, _, _, block)| look.visit_block(block));
    let done = look.done;
    done.then(|| edits.rendered(&(0..text.len())))
}

struct Doubled<'a, 't> {
    edits: &'a mut Edits<'t>,
    text: &'t str,
    done: bool,
}

impl<'a> Visit<'a> for Doubled<'_, '_> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        if self.done {
            return;
        }
        let mut all = Locks::default();
        all.visit_stmt(s);
        let twice = |i: usize| all.0[i + 1..].iter().find(|b| self.text[at(**b)] == self.text[at(all.0[i])]);
        if let Some(lock) = (0..all.0.len()).find_map(twice) {
            let lock = &self.text[at(*lock)];
            let path = lock.strip_suffix(TAKEN).unwrap_or(lock);
            let name = path.rsplit('.').next().unwrap_or(path);
            if name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                let whole = match s {
                    Stmt::Local(l) => l.init.as_ref().map_or(at(s), |i| at(&i.expr)),
                    Stmt::Expr(
                        Expr::If(syn::ExprIf { cond, .. }) | Expr::While(syn::ExprWhile { cond, .. }),
                        _,
                    ) if !matches!(**cond, Expr::Let(_)) => at(cond),
                    _ => at(s),
                };
                for e in all.0.iter().filter(|e| &self.text[at(**e)] == lock) {
                    self.edits.put(at(*e), name);
                }
                let first = format!("{{\nlet mut {name} = {lock};\n");
                self.edits.put(whole.start..whole.start, first);
                self.edits.put(whole.end..whole.end, "\n}");
                self.done = true;
                return;
            }
        }
        visit::visit_stmt(self, s);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// The locks that a statement takes itself: not those of the statements in it, and of other threads.
#[derive(Default)]
struct Locks<'a>(Vec<&'a Expr>);

impl<'a> Visit<'a> for Locks<'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if is_lock(e) {
            self.0.push(e);
        }
        if !matches!(e, Expr::MethodCall(m) if m.method == "spawn" || m.method == "spawn_scoped" || m.method == "scope")
        {
            visit::visit_expr(self, e);
        }
    }

    fn visit_block(&mut self, _: &'a syn::Block) {}

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// `list.lock().unwrap()`
pub fn is_lock(e: &Expr) -> bool {
    let Expr::MethodCall(unwrap) = e else { return false };
    let Expr::MethodCall(lock) = &*unwrap.receiver else { return false };
    unwrap.method == "unwrap" && lock.method == "lock" && lock.args.is_empty()
}

/// What the lock is of, in `*list.lock().unwrap()`.
fn behind(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Unary(u) if matches!(u.op, UnOp::Deref(_)) && is_lock(&u.expr) => Some(&u.expr),
        _ => None,
    }
}

/// `let list = &mut *list.lock().unwrap();`: the name, the lock, and whether it is to change it.
fn guard(s: &Stmt) -> Option<(&syn::Ident, &Expr, bool)> {
    let Stmt::Local(l) = s else { return None };
    let Pat::Ident(name) = &l.pat else { return None };
    let Expr::Reference(r) = &*l.init.as_ref()?.expr else { return None };
    Some((&name.ident, behind(&r.expr)?, r.mutability.is_some()))
}

/// Whether the statement takes a lock for those after it.
pub fn holds(s: &Stmt) -> bool {
    let Stmt::Local(l) = s else { return false };
    guard(s).is_some() || l.init.as_ref().is_some_and(|i| i.diverge.is_none() && is_lock(&i.expr))
}

struct Look<'a, 't> {
    edits: &'a mut Edits<'t>,
    text: &'t str,
    done: bool,
}

impl<'a> Visit<'a> for Look<'_, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if self.done {
                return;
            }
            let Some((name, lock, changes)) = guard(s) else { continue };
            let rest = &b.stmts[i + 1..];
            let mut uses = Uses { name: name.to_string(), at: Vec::new(), all: true };
            rest.iter().for_each(|s| uses.visit_stmt(s));
            let alone = b.stmts.iter().filter(|s| holds(s)).count() == 1;
            let count: usize = rest.iter().map(|s| times_alone(s.to_token_stream(), name)).sum();
            if !uses.all || count != uses.at.len() {
                continue;
            }
            if let ([(part, Use::Place)], true, Some(next)) = (&uses.at[..], alone, rest.first())
                && at(next).start <= part.start
                && part.end <= at(next).end
                && at_once(next, part)
                && !self.text[at(next).end..at(b).end].contains(TAKEN)
            {
                self.edits.put(part.clone(), &self.text[at(lock)]);
                self.edits.without(at(s));
                self.done = true;
                return;
            }
            let word = if changes { "mut " } else { "" };
            self.edits.put(at(s), format!("let {word}{name} = {};", &self.text[at(lock)]));
            for (part, kind) in uses.at {
                if kind == Use::Given {
                    self.edits.put(part, format!("&{word}{name}"));
                }
            }
            self.done = true;
            return;
        }
        visit::visit_block(self, b);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        let of = match e {
            Expr::MethodCall(m) => Some(&*m.receiver),
            Expr::Field(f) => Some(&*f.base),
            Expr::Index(i) => Some(&*i.expr),
            _ => None,
        };
        if let Some(Expr::Paren(p)) = of
            && let Some(lock) = behind(&p.expr)
            && !self.done
        {
            self.edits.put(at(p), &self.text[at(lock)]);
            self.done = true;
            return;
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// Whether the part of the statement runs once, and nothing in the statement waits for more.
fn at_once(s: &Stmt, part: &At) -> bool {
    struct Within<'a>(&'a At, bool);
    impl<'a> Visit<'a> for Within<'_> {
        fn visit_expr(&mut self, e: &'a Expr) {
            let (mine, part) = (at(e), self.0);
            if mine.start > part.start || mine.end < part.end {
                return;
            }
            match e {
                Expr::While(_) | Expr::Loop(_) | Expr::Closure(_) | Expr::Block(_) => self.1 = false,
                Expr::ForLoop(l) if at(&l.body).start <= part.start => self.1 = false,
                Expr::If(i) if at(&i.then_branch).start <= part.start => self.1 = false,
                Expr::Match(m) if at(&m.expr).end <= part.start => self.1 = false,
                e => visit::visit_expr(self, e),
            }
        }
    }
    let mut within = Within(part, true);
    within.visit_stmt(s);
    within.1
}

#[derive(Clone, Copy, PartialEq)]
pub enum Use {
    /// `list.len()`, `list[0]`, `*list`: the guard does as well.
    Place,
    /// `sum(list)`: what is called wants a loan.
    Given,
}

/// How a name is used, and whether that is all known.
pub struct Uses {
    pub name: String,
    pub at: Vec<(At, Use)>,
    pub all: bool,
}

impl<'a> Visit<'a> for Uses {
    fn visit_expr(&mut self, e: &'a Expr) {
        let place = match e {
            Expr::MethodCall(m) => Some(&*m.receiver),
            Expr::Field(f) => Some(&*f.base),
            Expr::Index(i) => Some(&*i.expr),
            Expr::Unary(u) if matches!(u.op, UnOp::Deref(_)) => Some(&*u.expr),
            _ => None,
        };
        if let Some(place) = place.filter(|p| is_name(p, &self.name)) {
            self.at.push((at(place), Use::Place));
            match e {
                Expr::MethodCall(m) => m.args.iter().for_each(|a| self.visit_expr(a)),
                Expr::Index(i) => self.visit_expr(&i.index),
                _ => {}
            }
            return;
        }
        let args = match e {
            Expr::Call(c) => Some(&c.args),
            Expr::MethodCall(c) => Some(&c.args),
            _ => None,
        };
        for a in args.into_iter().flatten().filter(|a| is_name(a, &self.name)) {
            self.at.push((at(a), Use::Given));
        }
        if !is_name(e, &self.name) {
            visit::visit_expr(self, e);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| {
                if is_name(a, &self.name) {
                    self.at.push((at(a), Use::Place));
                } else {
                    self.visit_expr(a);
                }
            }),
            None => self.all = false,
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.all &= p.ident != self.name;
    }
}

struct Heads<'a, 't> {
    edits: &'a mut Edits<'t>,
    text: &'t str,
    done: bool,
}

/// `let P = value`, where the value takes a lock for no longer than it is worked out.
fn asks(cond: &Expr) -> Option<&syn::ExprLet> {
    let Expr::Let(l) = cond else { return None };
    let mut found = Taken(false);
    found.visit_expr(&l.expr);
    found.0.then_some(l)
}

struct Taken(bool);

impl<'a> Visit<'a> for Taken {
    fn visit_expr(&mut self, e: &'a Expr) {
        self.0 |= is_lock(e);
        if !matches!(e, Expr::Closure(_)) {
            visit::visit_expr(self, e);
        }
    }
}

impl<'a> Visit<'a> for Heads<'_, '_> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        if self.done {
            return;
        }
        if let Stmt::Expr(e, _) = s {
            match e {
                Expr::While(w) if let Some(l) = asks(&w.cond) => {
                    let (pat, value) = (&self.text[at(&l.pat)], &self.text[at(&l.expr)]);
                    let start = at(&w.while_token).start..at(&w.body).start + 1;
                    let head = format!("loop {{\nlet {pat} = {value} else {{ break }};");
                    self.edits.put(start, head);
                    self.done = true;
                    return;
                }
                Expr::If(i) if let Some(l) = asks(&i.cond) => {
                    let body = &self.text[at(&i.then_branch).start..at(e).end];
                    let mut names = hashbrown::HashSet::new();
                    names_in(l.pat.to_token_stream(), &mut names);
                    names.retain(|n| n.starts_with(|c: char| c.is_ascii_lowercase()));
                    // What does nothing else can as well hold it.
                    if body.contains('(')
                        && let Some(name) = names.into_iter().next()
                    {
                        let value = &self.text[at(&l.expr)];
                        self.edits.put(at(s).start..at(s).start, format!("let {name} = {value};\n"));
                        self.edits.put(at(&l.expr), name);
                        self.done = true;
                        return;
                    }
                }
                _ => {}
            }
        }
        visit::visit_stmt(self, s);
    }
}
