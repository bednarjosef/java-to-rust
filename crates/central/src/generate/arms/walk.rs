//! Where the code of a function uses a name, and as what: a name that something in between takes for
//! itself is another one there.

use crate::generate::edits::{At, at};
use crate::generate::syntax::arguments;
use std::collections::HashSet;
use syn::visit::{self, Visit};
use syn::{Expr, Pat, Stmt};

/// What an expression is a part of, as far as it matters for how it can be written there.
#[derive(Clone, Debug, PartialEq)]
pub enum Parent {
    /// Its method of this name is called.
    Receiver(String),
    /// A field of it is used.
    Field,
    /// It is borrowed.
    Borrowed(At),
    /// It gives the field of the same name in an object that is made.
    Shorthand,
    /// It goes into a text.
    Shown,
    /// It is what a `match` or a test looks at.
    Looked,
    Other,
}

#[derive(Clone, Copy)]
pub enum Part<'a> {
    Stmts(&'a [Stmt]),
    Expr(&'a Expr),
}

/// Calls `f` on each expression in the parts that sees the name `root` as it is outside of them, and
/// `shown` on the names in the texts there, with the text.
pub fn walk<'a>(
    parts: &[Part<'a>],
    root: &str,
    f: &mut dyn FnMut(&'a Expr, &Parent),
    shown: &mut dyn FnMut(&str, At),
) {
    let mut w = Walk { root, hidden: false, parent: Parent::Other, f, shown };
    for p in parts {
        w.hidden = false;
        match p {
            Part::Stmts(list) => list.iter().for_each(|s| w.visit_stmt(s)),
            Part::Expr(e) => w.visit_expr(e),
        }
    }
}

/// Whether a pattern gives something the name.
pub fn binds(p: &Pat, name: &str) -> bool {
    let mut all = HashSet::new();
    names_of(p, &mut all);
    all.contains(name)
}

/// The names that a pattern gives.
pub fn names_of(p: &Pat, out: &mut HashSet<String>) {
    struct Names<'o>(&'o mut HashSet<String>);
    impl<'a> Visit<'a> for Names<'_> {
        fn visit_pat_ident(&mut self, i: &'a syn::PatIdent) {
            self.0.insert(i.ident.to_string());
            visit::visit_pat_ident(self, i);
        }
    }
    Names(out).visit_pat(p);
}

struct Walk<'w, 'a> {
    root: &'w str,
    hidden: bool,
    parent: Parent,
    f: &'w mut dyn FnMut(&'a Expr, &Parent),
    shown: &'w mut dyn FnMut(&str, At),
}

impl<'a> Walk<'_, 'a> {
    fn hide(&mut self, p: &Pat) {
        self.hidden |= binds(p, self.root);
    }

    fn part(&mut self, e: &'a Expr, parent: Parent) {
        self.parent = parent;
        self.visit_expr(e);
    }
}

/// `matches!(e, pattern if guard)`, taken apart. It stays in memory, as the program does.
pub fn tested(m: &syn::Macro) -> Option<(&'static Expr, &'static Pat, Option<&'static Expr>)> {
    if !m.path.is_ident("matches") {
        return None;
    }
    let parts = |input: syn::parse::ParseStream| {
        let e: Expr = input.parse()?;
        let _: syn::Token![,] = input.parse()?;
        let p = Pat::parse_multi_with_leading_vert(input)?;
        let guard = if input.peek(syn::Token![if]) {
            let _: syn::Token![if] = input.parse()?;
            Some(input.parse::<Expr>()?)
        } else {
            None
        };
        let _: Option<syn::Token![,]> = input.parse()?;
        Ok((e, p, guard))
    };
    let (e, p, guard) = m.parse_body_with(parts).ok()?;
    Some((Box::leak(Box::new(e)), Box::leak(Box::new(p)), guard.map(|g| &*Box::leak(Box::new(g)))))
}

impl<'a> Visit<'a> for Walk<'_, 'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        let hidden = self.hidden;
        visit::visit_block(self, b);
        self.hidden = hidden;
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(i) = &l.init {
            self.part(&i.expr, Parent::Other);
            if let Some((_, other)) = &i.diverge {
                self.part(other, Parent::Other);
            }
        }
        self.hide(&l.pat);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        let hidden = self.hidden;
        self.hide(&a.pat);
        if let Some((_, guard)) = &a.guard {
            self.part(guard, Parent::Other);
        }
        self.part(&a.body, Parent::Other);
        self.hidden = hidden;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if let Some((e, p, guard)) = tested(m) {
            self.part(e, Parent::Looked);
            if let Some(guard) = guard {
                let hidden = self.hidden;
                self.hide(p);
                self.part(guard, Parent::Other);
                self.hidden = hidden;
            }
            return;
        }
        let shows = m.path.segments.last().is_some_and(|s| {
            ["println", "print", "format", "write", "writeln", "eprintln", "eprint", "panic"]
                .iter()
                .any(|n| s.ident == n)
        });
        if shows && !self.hidden {
            let texts = m.tokens.clone().into_iter().filter_map(|t| match t {
                proc_macro2::TokenTree::Literal(l) => Some((l.to_string(), l.span().byte_range())),
                _ => None,
            });
            for (text, all) in texts {
                for inside in text.split('{').skip(1) {
                    let end = inside.find(|c: char| !c.is_alphanumeric() && c != '_');
                    (self.shown)(&inside[..end.unwrap_or(inside.len())], all.clone());
                }
            }
        }
        for (i, e) in arguments(m).unwrap_or_default().into_iter().enumerate() {
            let target =
                i == 0 && m.path.segments.last().is_some_and(|s| s.ident == "write" || s.ident == "writeln");
            self.part(e, if shows && !target { Parent::Shown } else { Parent::Other });
        }
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        let parent = std::mem::replace(&mut self.parent, Parent::Other);
        if !self.hidden {
            (self.f)(e, &parent);
        }
        match e {
            Expr::Paren(p) => self.part(&p.expr, parent),
            Expr::MethodCall(c) => {
                self.part(&c.receiver, Parent::Receiver(c.method.to_string()));
                c.args.iter().for_each(|a| self.part(a, Parent::Other));
            }
            Expr::Field(f) => self.part(&f.base, Parent::Field),
            Expr::Reference(r) => self.part(&r.expr, Parent::Borrowed(at(r))),
            Expr::Struct(s) => {
                for f in &s.fields {
                    let short = f.colon_token.is_none();
                    self.part(&f.expr, if short { Parent::Shorthand } else { Parent::Other });
                }
                if let Some(rest) = &s.rest {
                    self.part(rest, Parent::Other);
                }
            }
            Expr::Let(l) => {
                self.part(&l.expr, Parent::Looked);
                self.hide(&l.pat);
            }
            Expr::Match(m) => {
                self.part(&m.expr, Parent::Looked);
                m.arms.iter().for_each(|a| self.visit_arm(a));
            }
            Expr::If(i) => {
                let hidden = self.hidden;
                self.part(&i.cond, Parent::Other);
                self.visit_block(&i.then_branch);
                self.hidden = hidden;
                if let Some((_, other)) = &i.else_branch {
                    self.part(other, Parent::Other);
                }
            }
            Expr::While(w) => {
                let hidden = self.hidden;
                self.part(&w.cond, Parent::Other);
                self.visit_block(&w.body);
                self.hidden = hidden;
            }
            Expr::ForLoop(l) => {
                self.part(&l.expr, Parent::Other);
                let hidden = self.hidden;
                self.hide(&l.pat);
                self.visit_block(&l.body);
                self.hidden = hidden;
            }
            Expr::Closure(c) => {
                let hidden = self.hidden;
                c.inputs.iter().for_each(|p| self.hide(p));
                self.part(&c.body, Parent::Other);
                self.hidden = hidden;
            }
            _ => visit::visit_expr(self, e),
        }
    }
}
