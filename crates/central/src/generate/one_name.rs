//! What a value is called first is what it is called: `for id in 0..n { .. }` for
//! `for i in 0..n { let id = i; .. }`, and `let Some(next) = queue.pop() else { break };` for one that
//! gives `next` the value after it. And a name begins where it has its value.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, is_name, times_alone};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Expr, Pat, PatIdent, Stmt};

/// The program without the second names of its values.
pub fn one_name(text: &str) -> Option<String> {
    let begun = once(text);
    once(begun.as_deref().unwrap_or(text)).or(begun)
}

fn once(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut names = Names { edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|(_, _, _, block)| names.visit_block(block));
    names.found.then(|| names.edits.rendered(&(0..text.len())))
}

struct Names<'t> {
    edits: Edits<'t>,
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

    /// Gives what `pat` binds the name that the first statement gives it, if nothing else uses the
    /// first name.
    fn renamed(&mut self, pat: &Pat, then: &[Stmt]) {
        let Some(Stmt::Local(l)) = then.first() else { return };
        let to = if let Pat::Type(t) = &l.pat { &*t.pat } else { &l.pat };
        let (Pat::Ident(to), Some(init)) = (to, &l.init) else { return };
        let Expr::Path(from) = &*init.expr else { return };
        let Some(from) = from.path.get_ident() else { return };
        let used: usize = then.iter().map(|s| times_alone(s.to_token_stream(), from)).sum();
        if used != 1
            || init.diverge.is_some()
            || to.by_ref.is_some()
            || to.subpat.is_some()
            || !l.attrs.is_empty()
        {
            return;
        }
        let mut bound = Bound(Vec::new());
        bound.visit_pat(pat);
        let named = |name: &syn::Ident| bound.0.iter().filter(|p| p.ident == *name).count();
        if named(from) != 1 || named(&to.ident) > 0 {
            return;
        }
        let Some(p) = bound.0.into_iter().find(|p| p.ident == *from) else { return };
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

impl<'a> Visit<'a> for Names<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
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
