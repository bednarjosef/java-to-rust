//! Statements that are within an expression come before the statement with it:
//! `let found = add(x); print(found.text());` for `print({ let found = add(x); found }.text());`. What
//! is worked out before them gets a name, so that everything still happens in the same order.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, first_in, is_assignment, names_in, renamed, still};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Pat, Stmt};

const ROUNDS: usize = 40;

pub fn flat(text: &str) -> Option<String> {
    let mut now: Option<String> = None;
    for _ in 0..ROUNDS {
        let Some(next) = once(now.as_deref().unwrap_or(text)) else { break };
        now = Some(next);
    }
    now
}

/// Moves the first statements that can be moved in each function.
fn once(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut edits = Edits::new(text);
    let mut any = false;
    for (_, _, sig, block) in all_functions(&file) {
        let mut look = Look { found: None };
        look.visit_block(block);
        if let Some((s, b)) = look.found {
            any |= moved(sig, block, s, b, &mut edits).is_some();
        }
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

/// Finds a statement and a block that is a value in it.
struct Look<'a> {
    found: Option<(&'a Stmt, &'a Block)>,
}

impl<'a> Visit<'a> for Look<'a> {
    fn visit_block(&mut self, b: &'a Block) {
        for s in &b.stmts {
            if self.found.is_some() {
                return;
            }
            let mut inner = Inner { found: None };
            inner.visit_stmt(s);
            if let Some(b) = inner.found.filter(|b| can_move(s, b)) {
                self.found = Some((s, b));
                return;
            }
            visit::visit_stmt(self, s);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// Finds the first block among the operands of a statement: not in what may not run, or later.
struct Inner<'a> {
    found: Option<&'a Block>,
}

impl<'a> Visit<'a> for Inner<'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if self.found.is_some() {
            return;
        }
        match e {
            Expr::Block(b) if b.label.is_none() && b.attrs.is_empty() => {
                if has_value(&b.block) {
                    self.found = Some(&b.block);
                }
            }
            Expr::If(i) => self.visit_expr(&i.cond),
            Expr::Match(m) => self.visit_expr(&m.expr),
            Expr::ForLoop(l) => self.visit_expr(&l.expr),
            Expr::Block(_)
            | Expr::While(_)
            | Expr::Loop(_)
            | Expr::Closure(_)
            | Expr::Async(_)
            | Expr::Unsafe(_) => {}
            e => visit::visit_expr(self, e),
        }
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(i) = &l.init {
            self.visit_expr(&i.expr);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// Whether the block has statements and then a value.
fn has_value(b: &Block) -> bool {
    matches!(&b.stmts[..], [Stmt::Local(_) | Stmt::Expr(..) | Stmt::Macro(_), .., Stmt::Expr(_, None)])
}

/// What a macro or a call in the statement is given, up to what has the part.
fn before(s: &Stmt, b: &Block) -> Option<Vec<At>> {
    let part = &at(b);
    let args = match s {
        Stmt::Macro(m) => arguments(&m.mac)?,
        Stmt::Expr(Expr::Macro(m), _) => arguments(&m.mac)?,
        _ => return None,
    };
    let has = args.iter().position(|a| at(*a).start <= part.start && part.end <= at(*a).end)?;
    let changed = changed(b);
    let same = |a: &Expr| still(a) && Before::of_all(a).is_disjoint(&changed);
    first_in(args[has], part).then(|| args[..has].iter().filter(|a| !same(a)).map(|a| at(*a)).collect())
}

/// Whether nothing that the block does is seen by what the statement works out before it.
fn goes_first(s: &Stmt, b: &Block) -> bool {
    let mut before = Before { of: at(b), names: HashSet::new() };
    before.visit_stmt(s);
    super::syntax::goes_first(s, &at(b)) && before.names.is_disjoint(&changed(b))
}

fn can_move(s: &Stmt, b: &Block) -> bool {
    let holds = b.stmts.iter().any(super::locks::holds);
    !holds && (goes_first(s, b) || before(s, b).is_some()) && !one_of_many(s, b)
}

/// Whether the block is an element of a list, and another element has statements that change the same:
/// `vec![{ rows.push(a); rows.len() - 1 }, { rows.push(b); rows.len() - 1 }]` stays as it is.
fn one_of_many(s: &Stmt, b: &Block) -> bool {
    struct Lists {
        part: At,
        changed: HashSet<String>,
        found: bool,
    }
    impl<'a> Visit<'a> for Lists {
        fn visit_macro(&mut self, m: &'a syn::Macro) {
            let args = arguments(m).unwrap_or_default();
            if m.path.is_ident("vec") && args.iter().any(|a| at(*a) == self.part) {
                self.found |= args.iter().any(|a| match a {
                    Expr::Block(b) => at(b) != self.part && !changed(&b.block).is_disjoint(&self.changed),
                    _ => false,
                });
            }
            args.into_iter().for_each(|a| self.visit_expr(a));
        }
    }
    let mut lists = Lists { part: at(b), changed: changed(b), found: false };
    lists.visit_stmt(s);
    lists.found
}

/// The names of what is in the text of a statement before a part of it, but for what is written to:
/// that is looked at last.
struct Before {
    of: At,
    names: HashSet<String>,
}

impl Before {
    fn of_all(e: &Expr) -> HashSet<String> {
        let mut all = Before { of: at(e).end..at(e).end, names: HashSet::new() };
        all.visit_expr(e);
        all.names
    }
}

impl<'a> Visit<'a> for Before {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Assign(a) => self.visit_expr(&a.right),
            Expr::Binary(b) if is_assignment(&b.op) => self.visit_expr(&b.right),
            Expr::Path(p) if at(e).end <= self.of.start => {
                self.names.extend(p.path.get_ident().map(ToString::to_string));
            }
            e if at(e).start >= self.of.start => {}
            e => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// The names of what the block can change: what it writes to, and what it calls something with.
fn changed(b: &Block) -> HashSet<String> {
    let mut all = Changes(HashSet::new());
    all.visit_block(b);
    all.0
}

struct Changes(HashSet<String>);

impl Changes {
    fn root(&mut self, e: &Expr) {
        match e {
            Expr::Path(p) => self.0.extend(p.path.get_ident().map(ToString::to_string)),
            Expr::Field(f) => self.root(&f.base),
            Expr::Index(i) => self.root(&i.expr),
            Expr::Paren(p) => self.root(&p.expr),
            Expr::Unary(u) => self.root(&u.expr),
            Expr::MethodCall(m) => self.root(&m.receiver),
            Expr::Reference(r) => self.root(&r.expr),
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Changes {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Assign(a) => self.root(&a.left),
            Expr::Binary(b) if is_assignment(&b.op) => self.root(&b.left),
            Expr::MethodCall(m) => {
                self.root(&m.receiver);
                m.args.iter().for_each(|a| self.root(a));
            }
            Expr::Call(c) => c.args.iter().for_each(|a| self.root(a)),
            Expr::Reference(r) if r.mutability.is_some() => self.root(&r.expr),
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

fn moved(sig: &syn::Signature, all: &Block, s: &Stmt, b: &Block, edits: &mut Edits) -> Option<()> {
    let place = at(b);
    let mut words = HashSet::new();
    names_in(sig.to_token_stream(), &mut words);
    names_in(all.to_token_stream(), &mut words);
    if let Some((own, name)) = named(s, b) {
        renamed(b.to_token_stream(), &own, &name, edits);
        let braces = b.brace_token.span;
        let last = at(b.stmts.last()?).start;
        let lines = edits.rendered(&(braces.open().byte_range().end..last));
        edits.instead(at(s), lines.trim());
        return Some(());
    }
    let start = at(s).start;
    if !goes_first(s, b) {
        // One by one: the next round has fewer.
        let part = before(s, b)?.into_iter().next()?;
        let name = free("part", &mut words);
        edits.put(start..start, format!("let {name} = {};\n", edits.text(&part)));
        edits.instead(part, name);
        return Some(());
    }
    let mut outside = Outside { of: place.clone(), names: HashSet::new() };
    names_in(sig.to_token_stream(), &mut outside.names);
    outside.block(all);
    for (i, l) in b.stmts.iter().enumerate() {
        let Stmt::Local(l) = l else { continue };
        let mut own = Names(Vec::new());
        own.visit_pat(&l.pat);
        for name in own.0.into_iter().filter(|n| outside.names.contains(n)) {
            let mut earlier = HashSet::new();
            b.stmts[..i].iter().for_each(|s| names_in(s.to_token_stream(), &mut earlier));
            l.init.iter().for_each(|i| names_in(i.expr.to_token_stream(), &mut earlier));
            if earlier.contains(&name) {
                return None;
            }
            let new = free(&name, &mut words);
            renamed(b.to_token_stream(), &name, &new, edits);
        }
    }
    let (Some(first), Some(Stmt::Expr(value, None))) = (b.stmts.first(), b.stmts.last()) else { return None };
    let atom = matches!(
        value,
        Expr::Path(_) | Expr::Lit(_) | Expr::Call(_) | Expr::MethodCall(_) | Expr::Field(_) | Expr::Index(_)
    );
    let (first, value) = (at(first).start, at(value));
    let lines = edits.rendered(&(first..value.start));
    // Between commas, or alone in brackets, nothing else can take a part of it.
    let text = edits.text(&at(s));
    let (left, right) = text.split_at(place.start - start);
    let right = &right[place.len()..];
    let alone = left.trim_end().ends_with(['(', ',', '=']) && right.trim_start().starts_with([')', ',', ';']);
    let value = edits.rendered(&value);
    let value = if atom || alone { value } else { format!("({value})") };
    edits.instead(place, value);
    edits.put(start..start, format!("{}\n", lines.trim_end()));
    Some(())
}

/// The name that a block has for the value that `let name = { .. };` gets from it, and that name.
fn named(s: &Stmt, b: &Block) -> Option<(String, String)> {
    let Stmt::Local(l) = s else { return None };
    let of = |p: &Pat| match p {
        Pat::Ident(i) if i.subpat.is_none() && i.by_ref.is_none() => {
            Some((i.ident.to_string(), i.mutability.is_some()))
        }
        _ => None,
    };
    let (Expr::Block(init), Some(Stmt::Expr(Expr::Path(value), None))) =
        (&*l.init.as_ref()?.expr, b.stmts.last())
    else {
        return None;
    };
    let (name, own) = (of(&l.pat)?, value.path.get_ident()?.to_string());
    let mut words = HashSet::new();
    b.stmts.iter().for_each(|s| names_in(s.to_token_stream(), &mut words));
    let made = b.stmts.iter().filter_map(|s| if let Stmt::Local(l) = s { of(&l.pat) } else { None });
    let mut made = made.filter(|m| m.0 == own);
    let same = made.next().is_some_and(|m| m.1 == name.1) && made.next().is_none();
    (at(&init.block) == at(b) && same && !words.contains(&name.0)).then_some((own, name.0))
}

fn free(base: &str, words: &mut HashSet<String>) -> String {
    let names = std::iter::once(base.to_string()).chain((2..).map(|n| format!("{base}{n}")));
    let name = names.into_iter().find(|n| !words.contains(n)).expect("one of them all");
    words.insert(name.clone());
    name
}

/// The names that a pattern gives.
struct Names(Vec<String>);

impl<'a> Visit<'a> for Names {
    fn visit_pat(&mut self, p: &'a Pat) {
        if let Pat::Ident(i) = p {
            self.0.push(i.ident.to_string());
        }
        visit::visit_pat(self, p);
    }
}

/// The names in a function outside of one block.
struct Outside {
    of: At,
    names: HashSet<String>,
}

impl Outside {
    fn block(&mut self, b: &Block) {
        self.tokens(b.to_token_stream());
    }

    fn tokens(&mut self, code: proc_macro2::TokenStream) {
        use proc_macro2::TokenTree;
        let mut part = false;
        for t in code {
            let before = std::mem::take(&mut part);
            match t {
                TokenTree::Group(g) if g.span().byte_range() == self.of => {}
                TokenTree::Group(g) => self.tokens(g.stream()),
                TokenTree::Punct(p) => part = p.as_char() == '.' && !before,
                TokenTree::Ident(_) if before => {}
                t => names_in(t.into(), &mut self.names),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_come_before_the_statement_that_they_are_in() {
        let text = "fn f(a: &mut A) {\nprintln!(\"{}{}\", ({\nlet x = a.next();\n&a.all[x]\n}).text(), a.len());\n}\n";
        let new =
            "fn f(a: &mut A) {\nlet x = a.next();\nprintln!(\"{}{}\", (&a.all[x]).text(), a.len());\n}\n";
        assert_eq!(flat(text).as_deref(), Some(new));
    }

    #[test]
    fn what_is_worked_out_first_stays_first() {
        let text =
            "fn f(a: &mut A) {\nlet x = 1;\nshow!(a.len(), {\nlet x = a.next();\na.all[x]\n}, x);\n}\n";
        let new = "fn f(a: &mut A) {\nlet x = 1;\nlet part = a.len();\nlet x2 = a.next();\nshow!(part, a.all[x2], x);\n}\n";
        assert_eq!(flat(text).as_deref(), Some(new));
    }

    #[test]
    fn a_value_with_a_name_gets_the_one_that_it_is_for() {
        let text =
            "fn f(a: &mut A) {\nlet found = {\nlet it = a.next();\nassert!(it.ok());\nit\n};\ng(found);\n}\n";
        let new = "fn f(a: &mut A) {\nlet found = a.next();\nassert!(found.ok());\ng(found);\n}\n";
        assert_eq!(flat(text).as_deref(), Some(new));
    }

    #[test]
    fn what_a_block_changes_is_not_looked_at_after_it() {
        assert_eq!(flat("fn f(mut x: i32) {\nx = x + {\nlet b = x;\nx += 1;\nb\n};\n}\n"), None);
        assert_eq!(flat("fn f(c: &mut C) {\nc.n = c.n + {\nlet b = c.next();\nb\n};\n}\n"), None);
        let text = "fn f(c: &mut C) {\nshow!(c.n, {\nlet b = c.next();\nc.all[b]\n});\n}\n";
        let new = "fn f(c: &mut C) {\nlet part = c.n;\nlet b = c.next();\nshow!(part, c.all[b]);\n}\n";
        assert_eq!(flat(text).as_deref(), Some(new));
    }

    #[test]
    fn what_may_not_run_stays_where_it_is() {
        assert_eq!(flat("fn f(a: bool) {\ng(a && {\nh();\nk()\n});\n}\n"), None);
        assert_eq!(flat("fn f(a: bool) {\ng(|| {\nh();\nk()\n});\n}\n"), None);
    }
}
