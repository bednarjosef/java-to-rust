//! What has a name already gets no second one, as in `let tower = target;` or `let limit = MOST;`,
//! and what both ways of a choice begin with comes before it.

use super::edits::{At, Edits, at};
use super::lengths::Names;
use super::one_name::Uses;
use super::plainly::is_quiet;
use super::syntax::{all_functions, arguments, is_name, parsed, renamed, times_alone};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Block, Expr, Pat, Stmt};

/// The program without the second names.
pub fn repeated(text: &str) -> Option<String> {
    let mut now: Option<String> = None;
    for step in [first_names, once] {
        // What goes before one choice can be what the one around begins with.
        for _ in 0..12 {
            let Some(new) = step(now.as_deref().unwrap_or(text)) else { break };
            now = Some(new);
        }
    }
    now
}

/// The program with the first name of a value where another one stands for it.
fn first_names(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        let names = Names::of(sig, block);
        let mut seconds = Seconds { names, edits: &mut edits, touched: HashSet::new() };
        seconds.visit_block(block);
        found |= !seconds.touched.is_empty();
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Whether the name is one of a constant, and not of a type or function.
fn is_constant(name: &str) -> bool {
    name.len() > 1 && !name.contains(char::is_lowercase)
}

struct Seconds<'e, 't> {
    /// The names that the function gives.
    names: Names,
    edits: &'e mut Edits<'t>,
    /// The names that something has been done to; what else there is to do to them comes later.
    touched: HashSet<String>,
}

impl Seconds<'_, '_> {
    fn second(&mut self, l: &syn::Local, then: &[Stmt]) {
        let (Pat::Ident(second), Some(init)) = (&l.pat, &l.init) else { return };
        let (Expr::Path(first), None) = (&*init.expr, &init.diverge) else { return };
        let Some(first) = first.path.get_ident() else { return };
        let (of, name) = (second.ident.to_string(), first.to_string());
        if second.mutability.is_some()
            || second.by_ref.is_some()
            || second.subpat.is_some()
            || !(self.names.stay(&name) || !self.names.has(&name) && is_constant(&name))
            || [&of, &name].iter().any(|n| self.touched.contains(*n))
        {
            return;
        }
        if of != name {
            let mut uses = Uses { of: &second.ident, first, all: Vec::new(), other: 0, again: false };
            then.iter().for_each(|s| uses.visit_stmt(s));
            let there: usize = then.iter().map(|s| times_alone(s.to_token_stream(), &second.ident)).sum();
            if uses.again || uses.all.len() + uses.other != there {
                return;
            }
            for (at, text) in uses.all {
                self.edits.put(at, text);
            }
        }
        self.edits.without(at(l));
        self.touched.extend([of, name]);
    }
}

impl<'a> Visit<'a> for Seconds<'_, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(l) = s {
                self.second(l, &b.stmts[i + 1..]);
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        let mut look = Look { text, names: Names::of(sig, block), found: Vec::new() };
        look.visit_block(block);
        // One change at a time where they are in each other's way.
        let mut done: Vec<At> = Vec::new();
        for change in look.found {
            let whole = change.whole();
            if done.iter().any(|d| d.start < whole.end && whole.start < d.end) {
                continue;
            }
            done.push(whole);
            found = true;
            match change {
                Change::Name { at: gone, from, to, within } => {
                    renamed(within, &from, &to, &mut edits);
                    edits.without(gone);
                }
                Change::Parts(parts) => parts.into_iter().for_each(|(at, new)| edits.instead(at, new)),
            }
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

enum Change {
    /// The statement at a place goes, and what it names has the other name in what follows.
    Name {
        at: At,
        from: String,
        to: String,
        within: proc_macro2::TokenStream,
    },
    Parts(Vec<(At, String)>),
}

impl Change {
    fn whole(&self) -> At {
        let around = |all: &mut dyn Iterator<Item = At>| {
            all.reduce(|a, b| a.start.min(b.start)..a.end.max(b.end)).unwrap_or(0..0)
        };
        match self {
            Change::Name { at: gone, within, .. } => around(
                &mut std::iter::once(gone.clone())
                    .chain(within.clone().into_iter().map(|t| t.span().byte_range())),
            ),
            Change::Parts(parts) => around(&mut parts.iter().map(|p| p.0.clone())),
        }
    }
}

struct Look<'t> {
    text: &'t str,
    names: Names,
    found: Vec<Change>,
}

/// The one name that a pattern gives, to what does not change.
fn plain_name(p: &Pat) -> Option<String> {
    match p {
        Pat::Ident(p) if p.by_ref.is_none() && p.mutability.is_none() && p.subpat.is_none() => {
            Some(p.ident.to_string())
        }
        _ => None,
    }
}

/// `x`, for `let x = value;` with the value.
fn named(s: &Stmt) -> Option<(String, &Expr)> {
    let Stmt::Local(l) = s else { return None };
    let init = l.init.as_ref().filter(|i| i.diverge.is_none() && l.attrs.is_empty())?;
    Some((plain_name(&l.pat)?, &init.expr))
}

/// The place in `place.unwrap()`.
fn unwrapped(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::MethodCall(m) if m.method == "unwrap" && m.args.is_empty() => Some(&m.receiver),
        _ => None,
    }
}

/// The blocks of a choice of which one runs in any case.
fn ways(i: &syn::ExprIf) -> Option<Vec<&Block>> {
    let mut out = vec![&i.then_branch];
    match &*i.else_branch.as_ref()?.1 {
        Expr::Block(b) => out.push(&b.block),
        Expr::If(next) => out.extend(ways(next)?),
        _ => return None,
    }
    Some(out)
}

/// Whether it is the block for all other cases.
fn is_last(way: &Block, ways: &[&Block]) -> bool {
    ways.last().is_some_and(|last| std::ptr::eq(*last, way))
}

/// Whether it is a value that is worked out of names and numbers, which nothing can stop.
fn is_worked_out(e: &Expr) -> bool {
    use syn::BinOp::{Add, Mul, Sub};
    match e {
        Expr::Lit(_) | Expr::Path(_) => true,
        Expr::Paren(p) => is_worked_out(&p.expr),
        Expr::Field(f) => is_worked_out(&f.base),
        Expr::Binary(b) => {
            matches!(b.op, Add(_) | Sub(_) | Mul(_)) && is_worked_out(&b.left) && is_worked_out(&b.right)
        }
        Expr::MethodCall(m) => m.method == "len" && m.args.is_empty() && is_worked_out(&m.receiver),
        _ => false,
    }
}

fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Path(_) => true,
        Expr::Field(f) => is_place(&f.base),
        Expr::Index(i) => is_place(&i.expr) && is_place(&i.index),
        _ => false,
    }
}

impl Look<'_> {
    fn at(&self, e: &Expr) -> &str {
        &self.text[at(e)]
    }

    /// A statement with the end of its line.
    fn line(&self, s: &Stmt) -> At {
        let at = at(s);
        at.start..at.end + usize::from(self.text[at.end..].starts_with('\n'))
    }

    /// Whether the names stay what they are in what follows. `to` is one that never changes.
    fn stay(&self, from: &str, to: &str, then: &[Stmt]) -> bool {
        let mut again = Names::default();
        then.iter().for_each(|s| again.visit_stmt(s));
        self.names.stay(to) && !again.has(from) && !again.has(to)
    }

    /// What is known of a place by what it was just given: `node.left = Some(n); let left =
    /// node.left.unwrap();`.
    fn known(&self, before: Option<&Stmt>, s: &Stmt, then: &[Stmt]) -> Option<Change> {
        let (name, value) = named(s)?;
        let place = unwrapped(value)?;
        let Some(Stmt::Expr(Expr::Assign(a), Some(_))) = before else { return None };
        if !is_place(place) || self.at(&a.left) != self.at(place) {
            return None;
        }
        let given = match &*a.right {
            Expr::Call(some) if is_name(&some.func, "Some") => some.args.first()?,
            // `let left = other.left.unwrap(); node.left = Some(left);`
            from => {
                let first = format!("let {name} = {}.unwrap();\n", self.at(from));
                let line = self.line(s);
                return (is_place(from) || matches!(from, Expr::MethodCall(_) | Expr::Call(_))).then(|| {
                    Change::Parts(vec![
                        (at(a).start..at(a).start, first),
                        (at(from), format!("Some({name})")),
                        (line, String::new()),
                    ])
                });
            }
        };
        let Expr::Path(p) = given else { return None };
        let to = p.path.get_ident()?.to_string();
        self.stay(&name, &to, then).then(|| Change::Name {
            at: at(s),
            from: name,
            to,
            within: then.iter().map(|s| s.to_token_stream()).collect(),
        })
    }

    /// `let parent = n.unwrap();` before the choice, where both ways begin with it. `then`: what comes
    /// after the choice where the name is known then.
    fn both(&self, i: &syn::ExprIf, then: &[Stmt], inner: bool) -> Option<Change> {
        let Expr::Block(other) = &*i.else_branch.as_ref()?.1 else { return None };
        let (a, b) = (i.then_branch.stmts.first()?, other.block.stmts.first()?);
        let ((name, value), same) = (named(a)?, named(b)?);
        let place = unwrapped(value);
        let ident = syn::Ident::new(&name, proc_macro2::Span::call_site());
        let mut rest = then.iter().map(|s| times_alone(s.to_token_stream(), &ident));
        if name != same.0
            || self.at(value) != self.at(same.1)
            || !place.map_or_else(|| is_worked_out(value), is_place)
            || !is_quiet(&i.cond)
            || times_alone(i.cond.to_token_stream(), &ident) > 0
            || rest.any(|n| n > 0)
        {
            return None;
        }
        let mut again = Same { text: self.text, value: self.at(value), found: Vec::new() };
        again.visit_expr(&i.cond);
        if again.found.is_empty() && place.is_some() {
            return None;
        }
        let mut parts = vec![(self.line(a), String::new()), (self.line(b), String::new())];
        parts.extend(again.found.into_iter().map(|at| (at, name.clone())));
        let whole = at(i);
        let first = &self.text[at(a)];
        let (open, close) = if inner { ("{\n", "\n}") } else { ("", "") };
        parts.push((whole.start..whole.start, format!("{open}{first}\n")));
        if inner {
            parts.push((whole.end..whole.end, close.to_string()));
        }
        Some(Change::Parts(parts))
    }

    /// What all ways of a choice end with comes after it.
    fn last(&self, s: &Stmt, i: &syn::ExprIf) -> Option<Change> {
        let ways = ways(i)?;
        let mut names = Names::default();
        let mut all = i;
        loop {
            names.visit_expr(&all.cond);
            let Some((_, other)) = &all.else_branch else { break };
            let Expr::If(next) = &**other else { break };
            all = next;
        }
        let ends = |way: &Block| match way.stmts.last() {
            Some(Stmt::Expr(_, None)) => false,
            Some(Stmt::Macro(m)) => m.semi_token.is_some(),
            Some(Stmt::Expr(..)) => true,
            _ => false,
        };
        let mut shared = 0;
        while ways.iter().all(|w| w.stmts.len() > shared + 1 || w.stmts.len() > shared && is_last(w, &ways))
            && ways.iter().all(|w| ends(w))
        {
            let of = |w: &Block| w.stmts[w.stmts.len() - 1 - shared].to_token_stream().to_string();
            let first = of(ways[0]);
            let plain =
                !matches!(ways[0].stmts[ways[0].stmts.len() - 1 - shared], Stmt::Local(_) | Stmt::Item(_));
            if !plain || ways.iter().any(|w| of(w) != first) {
                break;
            }
            shared += 1;
        }
        if shared == 0 {
            return None;
        }
        let kept = ways.iter().flat_map(|w| &w.stmts[..w.stmts.len() - shared]);
        kept.for_each(|s| names.visit_stmt(s));
        let own = &ways[0].stmts[ways[0].stmts.len() - shared..];
        let mut used = HashSet::new();
        own.iter().for_each(|s| super::syntax::names_in(s.to_token_stream(), &mut used));
        if used.iter().any(|n| names.has(n)) {
            return None;
        }
        let lines = |stmts: &[Stmt]| at(&stmts[0]).start..self.line(&stmts[stmts.len() - 1]).end;
        let mut parts: Vec<(At, String)> = Vec::new();
        for w in &ways {
            match w.stmts.len() - shared {
                // `else { shared }`
                0 => {
                    let from = at(ways[ways.len() - 2]).end;
                    parts.push((from..at(*w).end, String::new()));
                }
                kept => parts.push((lines(&w.stmts[kept..]), String::new())),
            }
        }
        let end = at(s).end;
        let code = self.text[lines(own)].trim_end();
        parts.push((end..end, format!("\n{code}")));
        Some(Change::Parts(parts))
    }

    /// `if n.left.is_none() { return n; } n.left`, for one that is taken apart to be put together again.
    fn whole(&self, s: &Stmt, last: &Stmt) -> Option<Change> {
        let (Stmt::Local(l), Stmt::Expr(Expr::Call(some), None)) = (s, last) else { return None };
        let Pat::TupleStruct(p) = &l.pat else { return None };
        let init = l.init.as_ref().filter(|_| l.attrs.is_empty())?;
        let Expr::Block(other) = &*init.diverge.as_ref()?.1 else { return None };
        let name = plain_name(p.elems.first()?)?;
        let given = matches!(&some.args.iter().collect::<Vec<_>>()[..], [e] if is_name(e, &name));
        if !given || !p.path.is_ident("Some") || !is_name(&some.func, "Some") || !is_place(&init.expr) {
            return None;
        }
        let place = self.at(&init.expr);
        Some(Change::Parts(vec![
            (at(s), format!("if {place}.is_none() {}", &self.text[at(&other.block)])),
            (at(last), place.to_string()),
        ]))
    }
}

/// The places that ask for the same value, and always do.
struct Same<'t> {
    text: &'t str,
    value: &'t str,
    found: Vec<At>,
}

impl<'a> Visit<'a> for Same<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::MethodCall(_) if self.text[at(e)] == *self.value => self.found.push(at(e)),
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
                self.visit_expr(&b.left)
            }
            _ => visit::visit_expr(self, e),
        }
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            let then = &b.stmts[i + 1..];
            let before = i.checked_sub(1).map(|i| &b.stmts[i]);
            let new = match s {
                Stmt::Expr(Expr::If(c), _) => self.both(c, then, false).or_else(|| self.last(s, c)),
                Stmt::Local(_) if then.len() == 1 => {
                    self.known(before, s, then).or_else(|| self.whole(s, &then[0]))
                }
                _ => self.known(before, s, then),
            };
            self.found.extend(new);
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Some((_, other)) = &i.else_branch
            && let Expr::If(next) = &**other
        {
            let new = self.both(next, &[], true);
            self.found.extend(new);
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::repeated;

    fn becomes(before: &str, after: &str) {
        let whole = |f: &str| {
            format!("fn f(n: usize, a: Option<usize>, b: &mut Node) -> Option<usize> {{\n{f}\n}}\n")
        };
        let new = repeated(&whole(before)).unwrap_or(whole(before));
        assert_eq!(new, whole(after));
    }

    #[test]
    fn what_has_a_name_gets_no_other() {
        becomes("let x = n;\nall[x].left = Some(x);\nNone", "all[n].left = Some(n);\nNone");
        becomes(
            "b.left = Some(n);\nlet left = b.left.unwrap();\nall[left] = 1;\nNone",
            "b.left = Some(n);\nall[n] = 1;\nNone",
        );
        becomes(
            "b.left = c.left;\nlet left = b.left.unwrap();\nall[left] = 1;\nNone",
            "let left = c.left.unwrap();\nb.left = Some(left);\nall[left] = 1;\nNone",
        );
        let changed = "let mut m = n;\nlet x = m;\nm += 1;\ng(x)";
        becomes(changed, changed);
    }

    #[test]
    fn what_both_ways_begin_with_comes_first() {
        becomes(
            "if a.is_none() {\nh();\n} else if all[a.unwrap()] < 2 {\nlet x = a.unwrap();\ng(x);\n} else {\nlet x = a.unwrap();\nh(x);\n}\nNone",
            "if a.is_none() {\nh();\n} else {\nlet x = a.unwrap();\nif all[x] < 2 {\ng(x);\n} else {\nh(x);\n}\n}\nNone",
        );
    }

    #[test]
    fn what_all_ways_end_with_comes_last() {
        becomes(
            "if n > 2 {\nb.left = a;\nb.up = a;\n} else if n > 1 {\nb.up = a;\n} else {\nb.right = a;\nb.up = a;\n}\nNone",
            "if n > 2 {\nb.left = a;\nb.up = a;\n} else if n > 1 {\nb.up = a;\n} else {\nb.right = a;\nb.up = a;\n}\nNone",
        );
        becomes(
            "if n > 2 {\nb.left = a;\nb.up = a;\n} else {\nb.right = a;\nb.up = a;\n}\nNone",
            "if n > 2 {\nb.left = a;\n} else {\nb.right = a;\n}\nb.up = a;\nNone",
        );
        becomes("if n > 2 {\nh();\ng();\n} else {\ng();\n}\nNone", "if n > 2 {\nh();\n}\ng();\nNone");
        let own = "if n > 2 {\nlet x = h();\ng(x);\n} else {\nlet x = k();\ng(x);\n}\nNone";
        becomes(own, own);
    }

    #[test]
    fn a_name_that_both_ways_give_comes_first() {
        becomes(
            "if n > 2 {\nlet x = n * 2;\ng(x);\n} else {\nlet x = n * 2;\nh(x);\n}\nNone",
            "let x = n * 2;\nif n > 2 {\ng(x);\n} else {\nh(x);\n}\nNone",
        );
    }

    #[test]
    fn what_is_put_together_again_stays_whole() {
        becomes(
            "let Some(x) = b.left else {\nreturn Some(n);\n};\nSome(x)",
            "if b.left.is_none() {\nreturn Some(n);\n}\nb.left",
        );
    }

    fn becomes_whole(text: &str, new: &str) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let found = repeated(text).unwrap_or_else(|| text.to_string());
        assert_eq!(plain(&found), plain(new), "{found}");
    }

    #[test]
    fn second_names() {
        becomes_whole(
            "fn aim(units: &[Unit], target: usize) -> Shot {
                 let unit = target;
                 let kind = KIND_SHOT;
                 let level = units[unit].level;
                 println!(\"{unit} {:>3} {unit:>4}\", unit + 1);
                 let again = unit;
                 Shot { unit, kind, level: level + again }
             }",
            "fn aim(units: &[Unit], target: usize) -> Shot {
                 let level = units[target].level;
                 println!(\"{target} {:>3} {target:>4}\", target + 1);
                 Shot { unit: target, kind: KIND_SHOT, level: level + target }
             }",
        );
    }

    #[test]
    fn names_of_their_own() {
        // What the first name stands for changes, or it stands for something else later.
        let text = "fn sum(mut at: usize, to: usize, all: &[usize]) -> usize {
                 let from = at;
                 at += to;
                 let end = to;
                 let sum: usize = all.iter().map(|to| to + end).sum();
                 let mut left = to;
                 left -= from;
                 sum + at + left
             }";
        becomes_whole(text, text);
        let text = "fn main() { let _flush = Flush; run(); }";
        becomes_whole(text, text);
    }
}
