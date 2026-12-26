//! What a value is called first is what it is called: `for id in 0..n { .. }` for
//! `for i in 0..n { let id = i; .. }`, and `let Some(next) = queue.pop() else { break };` for one that
//! gives `next` the value after it. Where both names are used, the first is enough. And a name begins
//! where it has its value.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, is_name, parsed, renamed, times_alone};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{Expr, Pat, PatIdent, Stmt};

/// The program without the second names of its values.
pub fn one_name(text: &str) -> Option<String> {
    let mut now = once(text, false);
    for moves in [false, true, true, true] {
        now = once(now.as_deref().unwrap_or(text), moves).or(now);
    }
    now
}

/// `moves`: whether to look for values that get another name after they are made.
fn once(text: &str, moves: bool) -> Option<String> {
    let file = parsed(text)?;
    let mut names = Names { edits: Edits::new(text), moves, found: false };
    all_functions(&file).for_each(|(_, _, _, block)| names.visit_block(block));
    names.found.then(|| names.edits.rendered(&(0..text.len())))
}

struct Names<'t> {
    edits: Edits<'t>,
    moves: bool,
    found: bool,
}

impl Names<'_> {
    /// Declares a name where it gets its first value, if that is one of the statements after it.
    fn declared(&mut self, l: &syn::Local, then: &[Stmt]) {
        let Pat::Type(t) = &l.pat else { return };
        let (Pat::Ident(name), None) = (&*t.pat, &l.init) else { return };
        let uses = |code: &dyn ToTokens| times_alone(code.to_token_stream(), &name.ident);
        let first = |list: &'_ [Stmt]| list.iter().position(|s| uses(s) > 0);
        let mut list = then;
        while let Some(i) = first(list) {
            let Stmt::Expr(e, _) = &list[i] else { return };
            if let Expr::Assign(a) = e {
                if !is_name(&a.left, &name.ident.to_string()) || uses(&a.right) > 0 {
                    return;
                }
                let pat = self.edits.text(&at(&l.pat)).to_string();
                self.edits.put(at(&a.left), format!("let {pat}"));
                self.edits.without(at(l));
                self.found = true;
                return;
            }
            // All that has to do with it is in one of the blocks of a choice.
            let all: usize = list.iter().map(|s| uses(s)).sum();
            let Some(block) = blocks(e).into_iter().find(|b| uses(b) == all) else { return };
            list = &block.stmts;
        }
    }

    /// Gives a value from the start the name that it has in the end: `let mut list = Vec::new();
    /// list.push(1); let words = list;`.
    fn moved(&mut self, b: &syn::Block) -> bool {
        for (j, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            let (Pat::Ident(to), Some(init)) = (&l.pat, &l.init) else { continue };
            let Expr::Path(from) = &*init.expr else { continue };
            let Some(from) = from.path.get_ident() else { continue };
            let uses = |list: &[Stmt], name| {
                list.iter().map(|s| times_alone(s.to_token_stream(), name)).sum::<usize>()
            };
            let plain = |p: &PatIdent| p.by_ref.is_none() && p.subpat.is_none();
            let begins = b.stmts[..j].iter().enumerate().rev().find_map(|(i, s)| match s {
                Stmt::Local(syn::Local { pat: Pat::Ident(p), init: Some(_), .. }) if p.ident == *from => {
                    plain(p).then_some((i, p.mutability.is_some()))
                }
                _ => None,
            });
            let Some((i, mutable)) = begins else { continue };
            if init.diverge.is_some()
                || !plain(to)
                || to.ident.to_string().ends_with(|c: char| c.is_ascii_digit())
                || !l.attrs.is_empty()
                || uses(&b.stmts[j + 1..], from) > 0
                || uses(&b.stmts[i..j], &to.ident) > 0
                || b.stmts[i..j].iter().any(|s| Field::finds(s, from))
            {
                continue;
            }
            let Stmt::Local(first) = &b.stmts[i] else { continue };
            let mark = if mutable || to.mutability.is_some() { "mut " } else { "" };
            for s in &b.stmts[i + 1..j] {
                renamed(s.to_token_stream(), &from.to_string(), &to.ident.to_string(), &mut self.edits);
            }
            self.edits.put(at(&first.pat), format!("{mark}{}", to.ident));
            self.edits.without(at(l));
            self.found = true;
            return true;
        }
        false
    }

    /// Gives what `pat` binds the name that the first statement gives it, or takes that name away if
    /// something else uses the first one.
    fn renamed(&mut self, pat: &Pat, then: &[Stmt]) {
        if self.moves {
            return;
        }
        let Some(Stmt::Local(l)) = then.first() else { return };
        let to = if let Pat::Type(t) = &l.pat { &*t.pat } else { &l.pat };
        let (Pat::Ident(to), Some(init)) = (to, &l.init) else { return };
        let Expr::Path(from) = &*init.expr else { return };
        let Some(from) = from.path.get_ident() else { return };
        let used: usize = then.iter().map(|s| times_alone(s.to_token_stream(), from)).sum();
        if init.diverge.is_some() || to.by_ref.is_some() || to.subpat.is_some() || !l.attrs.is_empty() {
            return;
        }
        let mut bound = Bound(Vec::new());
        bound.visit_pat(pat);
        let named = |name: &syn::Ident| bound.0.iter().filter(|p| p.ident == *name).count();
        if named(from) != 1 || named(&to.ident) > 0 {
            return;
        }
        let Some(p) = bound.0.into_iter().find(|p| p.ident == *from) else { return };
        if used > 1 {
            let mut inside = Bound(Vec::new());
            then[1..].iter().for_each(|s| inside.visit_stmt(s));
            let again = inside.0.iter().any(|p| p.ident == *from || p.ident == to.ident);
            let stays = p.mutability.is_none() && p.by_ref.is_none() && to.mutability.is_none();
            if stays && !again && !then.iter().any(|s| Field::finds(s, &to.ident)) {
                for s in &then[1..] {
                    renamed(s.to_token_stream(), &to.ident.to_string(), &from.to_string(), &mut self.edits);
                }
                self.edits.without(at(l));
                self.found = true;
            }
            return;
        }
        if p.by_ref.is_none() && p.mutability.is_none() && p.subpat.is_none() {
            // `Point { x }` gives the field its own name.
            let text = self.edits.text(&at(to));
            let short = Short::finds(pat, from);
            self.edits.put(at(p), if short { format!("{from}: {text}") } else { text.to_string() });
            self.edits.without(at(l));
            self.found = true;
        }
    }
}

/// The blocks that a choice is between.
fn blocks(e: &Expr) -> Vec<&syn::Block> {
    match e {
        Expr::Block(b) => vec![&b.block],
        Expr::If(i) => {
            let mut all = vec![&i.then_branch];
            all.extend(i.else_branch.iter().flat_map(|(_, e)| blocks(e)));
            all
        }
        Expr::Match(m) => m.arms.iter().flat_map(|a| blocks(&a.body)).collect(),
        _ => Vec::new(),
    }
}

/// The names that a pattern gives.
struct Bound<'a>(Vec<&'a PatIdent>);

impl<'a> Visit<'a> for Bound<'a> {
    fn visit_pat_ident(&mut self, p: &'a PatIdent) {
        self.0.push(p);
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// Whether the pattern has the name for a field that is called the same.
struct Short<'a>(&'a syn::Ident, bool);

impl Short<'_> {
    fn finds(pat: &Pat, name: &syn::Ident) -> bool {
        let mut look = Short(name, false);
        look.visit_pat(pat);
        look.1
    }
}

impl<'a> Visit<'a> for Short<'_> {
    fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
        let own = matches!(&*f.pat, Pat::Ident(p) if p.ident == *self.0);
        self.1 |= f.colon_token.is_none() && own;
        visit::visit_field_pat(self, f);
    }
}

/// Whether the code makes or takes apart something with a field of the name.
struct Field<'a>(&'a syn::Ident, bool);

impl Field<'_> {
    fn finds(s: &Stmt, name: &syn::Ident) -> bool {
        let mut look = Field(name, false);
        look.visit_stmt(s);
        look.1
    }
}

impl<'a> Visit<'a> for Field<'_> {
    fn visit_member(&mut self, m: &'a syn::Member) {
        self.1 |= matches!(m, syn::Member::Named(n) if n == self.0);
    }

    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        self.visit_expr(&f.base);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

impl<'a> Visit<'a> for Names<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        if self.moves {
            // One by one: the next round sees what it is called then.
            if !self.moved(b) {
                visit::visit_block(self, b);
            }
            return;
        }
        for (i, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            match &l.init {
                None => self.declared(l, &b.stmts[i + 1..]),
                Some(init) if init.diverge.is_some() => self.renamed(&l.pat, &b.stmts[i + 1..]),
                Some(_) => {}
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.renamed(&l.pat, &l.body.stmts);
        visit::visit_expr_for_loop(self, l);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        if let (Expr::Block(b), [pat]) = (&*c.body, &c.inputs.iter().collect::<Vec<_>>()[..]) {
            self.renamed(pat, &b.block.stmts);
        }
        visit::visit_expr_closure(self, c);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        if let (Expr::Block(b), None) = (&*a.body, &a.guard) {
            self.renamed(&a.pat, &b.block.stmts);
        }
        visit::visit_arm(self, a);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Expr::Let(l) = &*i.cond {
            self.renamed(&l.pat, &i.then_branch.stmts);
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        if let Expr::Let(l) = &*w.cond {
            self.renamed(&l.pat, &w.body.stmts);
        }
        visit::visit_expr_while(self, w);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::one_name;

    #[test]
    fn a_value_that_stays_has_one_name() {
        let before = "fn f(all: &[i32]) {\n    for i in 0..9 {\n        let at = i;\n        g(i, || all[at]);\n        println!(\"{at}\");\n    }\n}\n";
        let after = "fn f(all: &[i32]) {\n    for i in 0..9 {\n                g(i, || all[i]);\n        println!(\"{i}\");\n    }\n}\n";
        assert_eq!(one_name(before).as_deref(), Some(after));
        let other = |inner: &str| {
            one_name(&format!(
                "fn f() {{\n    for i in 0..9 {{\n        let at = i;\n        {inner}\n    }}\n}}\n"
            ))
        };
        assert_eq!(other("let i = g(i); h(i, at);"), None);
        assert_eq!(other("h(i, P { at });"), None);
    }

    #[test]
    fn a_value_has_the_name_that_it_gets_in_the_end() {
        let before = "fn f() -> V {\n    let mut list = V::new();\n    list.push(1);\n    let words = list;\n    words.shown();\n    words\n}\n";
        let after = "fn f() -> V {\n    let mut words = V::new();\n    words.push(1);\n        words.shown();\n    words\n}\n";
        assert_eq!(one_name(before).as_deref(), Some(after));
        assert_eq!(
            one_name("fn f() {\n    let list = V::new();\n    let words = list;\n    list.b(words);\n}\n"),
            None
        );
        assert_eq!(
            one_name(
                "fn f() {\n    let list = 1;\n    let p = P { list: 2 };\n    let words = list;\n    g(words, p);\n}\n"
            ),
            None
        );
    }
}
