//! Where a name stands for what it stood for before some statements, and where they give it to something
//! else: in `let run = first; if run.done { let run = next(); run.start(); }` the second `run` has
//! nothing to do with the first.

use super::edits::{At, at};
use super::syntax::{arguments, names_in};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::{Block, Expr, Pat, Stmt};

/// What some statements do with a name.
pub struct Shadows<'n> {
    name: &'n str,
    /// Where they ask for what it is before them.
    pub free: Vec<At>,
    /// Where it is the name of something of their own.
    pub own: Vec<At>,
    bound: bool,
}

impl<'n> Shadows<'n> {
    pub fn new(name: &'n str) -> Shadows<'n> {
        Shadows { name, free: Vec::new(), own: Vec::new(), bound: false }
    }

    /// Of statements that come one after the other.
    pub fn of(name: &'n str, stmts: &[Stmt]) -> Shadows<'n> {
        let mut shadows = Shadows::new(name);
        let end = stmts.last().map_or(0, |s| at(s).end);
        stmts.iter().for_each(|s| shadows.stmt(s, end));
        shadows
    }

    /// Whether the name can be given to what is used at these places, right before the statements.
    pub fn fits(&self, uses: &[At]) -> bool {
        let inside = |part: &At, whole: &At| whole.start <= part.start && part.end <= whole.end;
        self.free.iter().all(|f| uses.iter().any(|u| inside(f, u))) && self.fits_own(uses)
    }

    /// Whether nothing else has the name at these places.
    pub fn fits_own(&self, uses: &[At]) -> bool {
        !uses.iter().any(|u| self.own.iter().any(|o| o.start <= u.start && u.end <= o.end))
    }

    fn gives(&self, pat: &Pat) -> bool {
        struct Gives<'n>(&'n str, bool);
        impl<'a> Visit<'a> for Gives<'_> {
            fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
                self.1 |= p.ident == self.0;
                visit::visit_pat_ident(self, p);
            }
        }
        let mut gives = Gives(self.name, false);
        gives.visit_pat(pat);
        gives.1
    }

    /// The name is something else's in this part, if one of the patterns gives it.
    fn given(&mut self, given: bool, part: At) {
        if given && !self.bound {
            self.bound = true;
            self.own.push(part);
        }
    }

    /// The next statement of a list that goes up to `end`.
    pub fn stmt(&mut self, s: &Stmt, end: usize) {
        let Stmt::Local(l) = s else { return self.visit_stmt(s) };
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            init.diverge.iter().for_each(|(_, e)| self.visit_expr(e));
        }
        self.given(self.gives(&l.pat), at(l).end..end);
    }

    /// A condition, whose patterns give names to what comes after them.
    fn condition(&mut self, cond: &Expr, end: usize) {
        match cond {
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
                self.condition(&b.left, end);
                self.condition(&b.right, end);
            }
            Expr::Let(l) => {
                self.visit_expr(&l.expr);
                self.given(self.gives(&l.pat), at(l).end..end);
            }
            e => self.visit_expr(e),
        }
    }
}

impl<'a> Visit<'a> for Shadows<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        let before = self.bound;
        b.stmts.iter().for_each(|s| self.stmt(s, at(b).end));
        self.bound = before;
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        let before = self.bound;
        match e {
            Expr::If(i) => {
                self.condition(&i.cond, at(&i.then_branch).end);
                self.visit_block(&i.then_branch);
                self.bound = before;
                i.else_branch.iter().for_each(|(_, e)| self.visit_expr(e));
            }
            Expr::While(w) => {
                self.condition(&w.cond, at(&w.body).end);
                self.visit_block(&w.body);
            }
            Expr::ForLoop(l) => {
                self.visit_expr(&l.expr);
                self.given(self.gives(&l.pat), at(&l.body));
                self.visit_block(&l.body);
            }
            Expr::Closure(c) => {
                let gives = c.inputs.iter().any(|p| self.gives(p));
                self.given(gives, at(c));
                self.visit_expr(&c.body);
            }
            _ => visit::visit_expr(self, e),
        }
        self.bound = before;
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        let before = self.bound;
        self.given(self.gives(&a.pat), at(a));
        a.guard.iter().for_each(|(_, g)| self.condition(g, at(a).end));
        self.visit_expr(&a.body);
        self.bound = before;
    }

    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        if p.path.is_ident(self.name) && !self.bound {
            self.free.push(at(p));
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let args = arguments(m);
        let mut texts = TokenStream::new();
        match &args {
            Some(args) => {
                args.iter().filter(|a| matches!(a, Expr::Lit(_))).for_each(|a| a.to_tokens(&mut texts))
            }
            None => texts = m.tokens.clone(),
        }
        // One in a text that is filled in stands there in no other way.
        let mut names = HashSet::new();
        names_in(texts, &mut names);
        if names.contains(self.name) && !self.bound {
            self.free.push(at(m));
        }
        args.into_iter().flatten().for_each(|a| self.visit_expr(a));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(body: &str) -> (Vec<String>, Vec<String>) {
        let f = super::super::syntax::parsed(&format!("fn f() {{{body}}}")).unwrap();
        let text = format!("fn f() {{{body}}}");
        let syn::Item::Fn(f) = &f.items[0] else { panic!() };
        let shadows = Shadows::of("run", &f.block.stmts);
        let of = |all: &[At]| all.iter().map(|a| text[a.clone()].to_string()).collect();
        (of(&shadows.free), of(&shadows.own))
    }

    #[test]
    fn names_of_their_own() {
        assert_eq!(look("g(run); let run = 1; g(run);").0, ["run"]);
        assert_eq!(look("let run = run + 1; g(run);"), (vec!["run".into()], vec![" g(run);".into()]));
        assert_eq!(look("if a { let run = 1; g(run); }").0, Vec::<String>::new());
        assert_eq!(look("if a { let run = 1; g(run); } g(run);").0, ["run"]);
        assert_eq!(look("if let Some(run) = b && run > 1 { g(run); } else { h(run); }").0, ["run"]);
        assert_eq!(look("match a { B(run) => run, _ => run }").0, ["run"]);
        assert_eq!(look("g(|run| run, a.run, a.run());").0, Vec::<String>::new());
        assert_eq!(look("println!(\"{run}\");").0, ["println!(\"{run}\")"]);
        assert_eq!(look("println!(\"run {}\", all[run].x);").0, ["run"]);
    }
}
