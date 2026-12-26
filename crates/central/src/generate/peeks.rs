//! Iterators that are asked whether there is more, and then for it: `if let Some(first) = it.next()`,
//! `it.next() != Some(x)`, and two that are taken from together, `for (a, b) in left.zip(right)`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, goes_first, is_name, names_in, parsed, still, times};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::{BinOp, Block, Expr, Local, Pat, Stmt};

pub fn peeks(text: &str) -> Option<String> {
    if !text.contains(".peekable()") {
        return None;
    }
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut any = false;
    for (.., block) in all_functions(&file) {
        let mut names = HashSet::new();
        names_in(block.to_token_stream(), &mut names);
        let mut look = Look { edits: &mut edits, names, any: false };
        look.visit_block(block);
        any |= look.any;
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

/// `let mut it = ...peekable();`: the name, the call at its end, and the word `mut`.
fn peekable(s: &Stmt) -> Option<(&syn::Ident, At, Option<At>)> {
    let Stmt::Local(Local { pat: Pat::Ident(p), init: Some(init), .. }) = s else { return None };
    let Expr::MethodCall(m) = &*init.expr else { return None };
    let ends = m.method == "peekable" && p.by_ref.is_none();
    ends.then(|| (&p.ident, at(&*m.receiver).end..at(m).end, p.mutability.as_ref().map(at)))
}

/// The name of what an iterator goes over: `lines` for `self.lines.iter().peekable()`.
fn source(s: &Stmt) -> Option<String> {
    let Stmt::Local(Local { init: Some(init), .. }) = s else { return None };
    let mut e = &*init.expr;
    loop {
        e = match e {
            Expr::MethodCall(m) => &m.receiver,
            Expr::Reference(r) => &r.expr,
            Expr::Index(i) => &i.expr,
            Expr::Field(syn::ExprField { member: syn::Member::Named(n), .. }) => return Some(n.to_string()),
            Expr::Path(p) => return p.path.get_ident().map(|n| n.to_string()),
            _ => return None,
        };
    }
}

/// The call of `method` on the name.
fn asks(e: &Expr, method: &str, name: &str) -> bool {
    matches!(bare(e), Expr::MethodCall(m) if m.method == method && m.args.is_empty() && is_name(&m.receiver, name))
}

/// `it.peek().is_some()`, or `is_none()`.
fn peeked(e: &Expr, there: bool) -> Option<&syn::Ident> {
    if let Expr::Unary(syn::ExprUnary { op: syn::UnOp::Not(_), expr, .. }) = bare(e) {
        return peeked(expr, !there);
    }
    let Expr::MethodCall(m) = bare(e) else { return None };
    let Expr::MethodCall(peek) = &*m.receiver else { return None };
    let Expr::Path(p) = &*peek.receiver else { return None };
    let fits = m.method == if there { "is_some" } else { "is_none" } && peek.method == "peek";
    p.path.get_ident().filter(|_| fits)
}

/// `it.next().unwrap()`.
fn taken(e: &Expr, name: &str) -> bool {
    matches!(bare(e), Expr::MethodCall(m) if m.method == "unwrap" && asks(&m.receiver, "next", name))
}

/// Where the next one is taken from the iterator.
struct Takes<'a>(&'a str, Vec<At>);

impl<'ast> Visit<'ast> for Takes<'_> {
    fn visit_expr(&mut self, e: &'ast Expr) {
        if taken(e, self.0) {
            self.1.push(at(bare(e)));
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Whether nothing is done with the iterator after `part`, which runs once at most.
fn is_last(rest: &[Stmt], name: &str, part: &At) -> bool {
    struct Named<'a> {
        name: &'a str,
        part: &'a At,
        last: bool,
    }
    impl<'ast> Visit<'ast> for Named<'_> {
        fn visit_expr(&mut self, e: &'ast Expr) {
            let whole = at(e);
            let again = matches!(e, Expr::While(_) | Expr::ForLoop(_) | Expr::Loop(_) | Expr::Closure(_))
                && whole.start <= self.part.start
                && self.part.end <= whole.end;
            self.last &= !again && !(is_name(e, self.name) && whole.start > self.part.start);
            visit::visit_expr(self, e);
        }
        fn visit_macro(&mut self, m: &'ast syn::Macro) {
            arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
        }
    }
    let mut named = Named { name, part, last: true };
    rest.iter().for_each(|s| named.visit_stmt(s));
    named.last
}

struct Look<'e, 't> {
    edits: &'e mut Edits<'t>,
    names: HashSet<String>,
    any: bool,
}

/// What an iterator is asked in the statements that follow it.
struct Uses<'e, 'l, 't> {
    of: &'l mut Look<'e, 't>,
    name: &'l str,
    /// What the things that it gives are in.
    over: &'l str,
    /// Where it is asked whether there is more, and which of that is left out.
    asked: Vec<At>,
    done: Vec<At>,
}

impl Uses<'_, '_, '_> {
    /// `if it.peek().is_some() { .. it.next().unwrap() .. }`
    fn there(&mut self, i: &syn::ExprIf) -> bool {
        if peeked(&i.cond, true).is_none_or(|n| n != self.name) {
            return false;
        }
        let Some(first) = i.then_branch.stmts.first() else { return false };
        let mut takes = Takes(self.name, Vec::new());
        takes.visit_stmt(first);
        let Some(next) = takes.1.first().filter(|next| goes_first(first, next)) else { return false };
        let cond = at(&*i.cond);
        if let Stmt::Local(Local { pat: pat @ (Pat::Ident(_) | Pat::Tuple(_)), init: Some(init), .. }) = first
            && at(&*init.expr) == *next
        {
            let pat = self.of.edits.text(&at(pat)).to_string();
            self.of.edits.put(cond, format!("let Some({pat}) = {}.next()", self.name));
            self.of.edits.without(at(first));
            return true;
        }
        let Some(name) = ["first", "next", "item"].into_iter().find(|n| !self.of.names.contains(*n)) else {
            return false;
        };
        self.of.edits.put(cond, format!("let Some({name}) = {}.next()", self.name));
        self.of.edits.put(next.clone(), name);
        true
    }

    /// `while it.peek().is_some() { let x = it.next().unwrap(); .. }`, where the rest can ask for more.
    fn each(&mut self, w: &syn::ExprWhile) -> bool {
        if peeked(&w.cond, true).is_none_or(|n| n != self.name) {
            return false;
        }
        let named = |s: &&Stmt| times(s.to_token_stream(), &syn::Ident::new(self.name, w.span())) > 0;
        let Some(i) = w.body.stmts.iter().position(|s| named(&s)) else { return false };
        let first = &w.body.stmts[i];
        let mut takes = Takes(self.name, Vec::new());
        takes.visit_stmt(first);
        let Some(next) = takes.1.first().filter(|next| goes_first(first, next)) else { return false };
        let mut before = HashSet::new();
        w.body.stmts[..i].iter().for_each(|s| names_in(s.to_token_stream(), &mut before));
        if before.contains("continue") || before.contains("break") {
            return false;
        }
        let cond = at(&*w.cond);
        if let Stmt::Local(Local { pat: pat @ (Pat::Ident(_) | Pat::Tuple(_)), init: Some(init), .. }) = first
            && at(&*init.expr) == *next
        {
            let pat = self.of.edits.text(&at(pat)).to_string();
            self.of.edits.put(cond, format!("let Some({pat}) = {}.next()", self.name));
            self.of.edits.without(at(first));
            return true;
        }
        let one = crate::unions::one_of(self.over);
        let Some(name) =
            one.iter().map(String::as_str).chain(["item", "next"]).find(|n| !self.of.names.contains(*n))
        else {
            return false;
        };
        self.of.edits.put(cond, format!("let Some({name}) = {}.next()", self.name));
        self.of.edits.put(next.clone(), name);
        true
    }

    /// `it.peek().is_none() || it.next().unwrap() != x`
    fn compared(&mut self, b: &syn::ExprBinary) -> bool {
        let there = match b.op {
            BinOp::And(_) => true,
            BinOp::Or(_) => false,
            _ => return false,
        };
        // The last part of the test before it.
        let before = match bare(&b.left) {
            Expr::Binary(l) if std::mem::discriminant(&l.op) == std::mem::discriminant(&b.op) => &l.right,
            _ => &b.left,
        };
        let Expr::Binary(right) = bare(&b.right) else { return false };
        let same = matches!((&right.op, there), (BinOp::Eq(_), true) | (BinOp::Ne(_), false));
        if !same || peeked(before, there).is_none_or(|n| n != self.name) {
            return false;
        }
        let x = match (taken(&right.left, self.name), taken(&right.right, self.name)) {
            (true, false) => &right.right,
            (false, true) => &right.left,
            _ => return false,
        };
        if !still(x) {
            return false;
        }
        let op = if there { "==" } else { "!=" };
        let x = self.of.edits.text(&at(&**x)).to_string();
        self.of
            .edits
            .instead(at(&**before).start..at(&*b.right).end, format!("{}.next() {op} Some({x})", self.name));
        true
    }
}

impl<'ast> Visit<'ast> for Uses<'_, '_, '_> {
    fn visit_expr(&mut self, e: &'ast Expr) {
        match e {
            Expr::MethodCall(m) if asks(e, "peek", self.name) => self.asked.push(at(&m.method)),
            Expr::If(i) if self.there(i) => self.done.push(at(&*i.cond)),
            Expr::While(w) if self.each(w) => self.done.push(at(&*w.cond)),
            Expr::Binary(b) if self.compared(b) => self.done.push(at(b)),
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// `while a.peek().is_some() && b.peek().is_some() { let x = a.next().unwrap(); let y = b.next().unwrap(); .. }`:
/// the two iterators, the two names, and where the loop's head ends and what follows the names begins.
fn both<'s>(s: &'s Stmt) -> Option<[(&'s syn::Ident, &'s Pat); 2]> {
    let Stmt::Expr(Expr::While(w), _) = s else { return None };
    let Expr::Binary(syn::ExprBinary { left, op: BinOp::And(_), right, .. }) = &*w.cond else { return None };
    let (a, b) = (peeked(left, true)?, peeked(right, true)?);
    let [first, second, rest @ ..] = &w.body.stmts[..] else { return None };
    let next = |s: &'s Stmt| match s {
        Stmt::Local(Local { pat: pat @ (Pat::Ident(_) | Pat::Tuple(_)), init: Some(init), .. }) => {
            Some((pat, &*init.expr))
        }
        _ => None,
    };
    let ((x, from), (y, of)) = (next(first)?, next(second)?);
    let named = |n: &syn::Ident| rest.iter().any(|s| times(s.to_token_stream(), n) > 0);
    if a == b || named(a) || named(b) {
        return None;
    }
    let is = |e, of: &syn::Ident| taken(e, &of.to_string());
    if is(from, a) && is(of, b) {
        Some([(a, x), (b, y)])
    } else if is(from, b) && is(of, a) {
        Some([(a, y), (b, x)])
    } else {
        None
    }
}

impl Look<'_, '_> {
    /// Two iterators of the block that only one loop takes from.
    fn together(&mut self, stmts: &[Stmt], done: &mut HashSet<String>) {
        for (i, s) in stmts.iter().enumerate() {
            let Some([(a, x), (b, y)]) = both(s) else { continue };
            let made = |n: &syn::Ident| {
                stmts[..i].iter().position(|s| peekable(s).is_some_and(|p| p.0 == n)).filter(|from| {
                    let others = stmts[from + 1..].iter().enumerate().filter(|(at, _)| from + 1 + at != i);
                    others.map(|(_, s)| times(s.to_token_stream(), n)).sum::<usize>() == 0
                })
            };
            let (Some(first), Some(second)) = (made(a), made(b)) else { continue };
            let Stmt::Expr(Expr::While(w), _) = s else { continue };
            let text = |p: &Pat| self.edits.text(&at(p)).to_string();
            let head = format!("for ({}, {}) in {a}.zip({b})", text(x), text(y));
            self.edits.put(at(&w.while_token).start..at(&*w.cond).end, head);
            w.body.stmts[..2].iter().for_each(|s| self.edits.without(at(s)));
            for made in [first, second] {
                let (name, call, word) = peekable(&stmts[made]).expect("just looked at");
                self.edits.put(call, "");
                if let Some(word) = word {
                    self.edits.put(word.start..word.end + 1, "");
                }
                done.insert(name.to_string());
            }
            self.any = true;
        }
    }
}

impl<'ast> Visit<'ast> for Look<'_, '_> {
    fn visit_block(&mut self, b: &'ast Block) {
        let mut done = HashSet::new();
        self.together(&b.stmts, &mut done);
        for (i, s) in b.stmts.iter().enumerate() {
            let Some((name, call, _)) = peekable(s) else { continue };
            let name = name.to_string();
            if done.contains(&name) {
                continue;
            }
            let rest = &b.stmts[i + 1..];
            let over = source(s).unwrap_or_default();
            let mut uses = Uses { of: self, name: &name, over: &over, asked: Vec::new(), done: Vec::new() };
            rest.iter().for_each(|s| uses.visit_stmt(s));
            let (mut asked, done) = (uses.asked, uses.done);
            self.any |= !done.is_empty();
            asked.retain(|a| !done.iter().any(|d| d.start <= a.start && a.end <= d.end));
            // The last that is done with it can take what comes next as well.
            if let [last] = &asked[..]
                && is_last(rest, &name, last)
            {
                self.edits.put(last.clone(), "next");
                asked.clear();
            }
            if asked.is_empty() {
                self.any = true;
                self.edits.put(call, "");
            }
        }
        visit::visit_block(self, b);
    }
}

#[cfg(test)]
mod tests {
    use super::peeks;

    fn check(before: &str, after: &str) {
        let show = |text: &str| crate::oracle::format(&format!("fn f() {{\n{text}\n}}\n"));
        assert_eq!(crate::oracle::format(&peeks(&show(before)).unwrap_or_else(|| show(before))), show(after));
    }

    #[test]
    fn what_there_is_gets_a_name() {
        check(
            "let mut it = all.iter().peekable();
             if it.peek().is_some() { write!(out, \"at {}\", it.next().unwrap()).unwrap(); }
             for x in it { more(x); }",
            "let mut it = all.iter();
             if let Some(first) = it.next() { write!(out, \"at {}\", first).unwrap(); }
             for x in it { more(x); }",
        );
        // Not in any case.
        let same = "let mut it = all.iter().peekable();
             if it.peek().is_some() { if odd { more(it.next().unwrap()); } }
             more(it.count());";
        check(same, same);
    }

    #[test]
    fn the_next_is_compared_with_what_there_may_be() {
        check(
            "let mut it = all.iter().peekable();
             for s in more { if s.odd() || it.peek().is_none() || it.next().unwrap() != s { return false; } }
             it.peek().is_none()",
            "let mut it = all.iter();
             for s in more { if s.odd() || it.next() != Some(s) { return false; } }
             it.next().is_none()",
        );
    }

    #[test]
    fn what_a_loop_takes_first_is_what_it_is_for() {
        check(
            "let mut it = self.lines.iter().peekable();
             while it.peek().is_some() {
                 out.push('-');
                 out.push_str(it.next().unwrap());
                 if it.peek().is_some() { out.push(','); }
             }",
            "let mut it = self.lines.iter().peekable();
             while let Some(line) = it.next() {
                 out.push('-');
                 out.push_str(line);
                 if it.peek().is_some() { out.push(','); }
             }",
        );
        check(
            "let mut it = all.iter().peekable();
             while it.peek().is_some() { let key = it.next().unwrap(); more(key, it.next().unwrap()); }",
            "let mut it = all.iter();
             while let Some(key) = it.next() { more(key, it.next().unwrap()); }",
        );
    }

    #[test]
    fn two_are_taken_from_together() {
        check(
            "let mut a = left.iter().peekable();
             let mut b = right.iter().peekable();
             while a.peek().is_some() && b.peek().is_some() {
                 let y = b.next().unwrap();
                 let x = a.next().unwrap();
                 more(x, y);
             }",
            "let a = left.iter();
             let b = right.iter();
             for (x, y) in a.zip(b) { more(x, y); }",
        );
    }
}
