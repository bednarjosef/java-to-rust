//! The elements of a small array by their names: `for &[x, y] in &MOVES` for `for &m in &MOVES` with
//! `let x = m[0]; let y = m[1];` in it, where nothing else asks for the array.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, bare, is_name, times};
use super::typed::{Locals, Types};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Pat, Stmt};

pub fn pieces(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut any = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let mut look = Look { types: &types, locals: &locals, found: Vec::new() };
        look.visit_block(block);
        any |= !look.found.is_empty();
        for (at, new) in look.found {
            if new.is_empty() { edits.without(at) } else { edits.instead(at, new) }
        }
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    types: &'t Types,
    locals: &'t Locals<'t>,
    found: Vec<(At, String)>,
}

/// `let x = m[1];`: the name, the place, and whether the name can change.
fn piece<'a>(s: &'a Stmt, array: &str) -> Option<(&'a syn::PatIdent, usize)> {
    let Stmt::Local(l) = s else { return None };
    let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
    let Expr::Index(i) = &*init.expr else { return None };
    let Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) = &*i.index else { return None };
    (is_name(&i.expr, array) && name.by_ref.is_none() && init.diverge.is_none())
        .then_some((name, n.base10_parse().ok()?))
}

/// Whether it is surely not a loan of an array, or of several.
fn is_own(e: &Expr) -> bool {
    match bare(e) {
        Expr::Index(_) | Expr::Array(_) => true,
        // A constant.
        Expr::Path(p) => p.path.get_ident().is_some_and(|n| !n.to_string().contains(char::is_lowercase)),
        Expr::MethodCall(m) => match m.method.to_string().as_str() {
            "pop" | "pop_front" | "pop_back" | "remove" | "clone" | "copied" | "cloned" | "drain"
            | "into_iter" => true,
            "unwrap" | "expect" | "rev" | "skip" | "take" => is_own(&m.receiver),
            _ => false,
        },
        _ => false,
    }
}

impl Look<'_> {
    /// Gives the elements of the array `name` their names in its pattern, if the statements begin with
    /// that and do nothing else with it.
    fn named(&mut self, name: &syn::PatIdent, array: &Expr, inside: bool, rest: &[Stmt]) {
        if name.by_ref.is_some() || name.mutability.is_some() || name.subpat.is_some() {
            return;
        }
        let array = self.types.of(array, self.locals);
        let array = if inside { array.as_ref().and_then(super::typed::element) } else { array };
        let Some(syn::Type::Array(array)) = array else { return };
        let Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) = &array.len else { return };
        let Ok(n) = n.base10_parse::<usize>() else { return };
        let of = name.ident.to_string();
        let pieces: Vec<_> = rest.iter().map_while(|s| Some((s, piece(s, &of)?))).collect();
        let uses: usize = rest.iter().map(|s| times(s.to_token_stream(), &name.ident)).sum();
        let mut names = vec!["_".to_string(); n];
        for (_, (name, i)) in &pieces {
            match names.get_mut(*i) {
                Some(place) if place == "_" => *place = name.to_token_stream().to_string(),
                _ => return,
            }
        }
        if uses != pieces.len() || pieces.len() < 2 {
            return;
        }
        let unnamed = names.iter().rev().take_while(|n| *n == "_").count();
        if unnamed > 2 {
            names.truncate(n - unnamed);
            names.push("..".to_string());
        }
        self.found.push((at(name), format!("[{}]", names.join(", "))));
        self.found.extend(pieces.iter().map(|(s, _)| (at(*s), String::new())));
    }

    /// The same for `Some(name)`, or `name` alone.
    fn opened(&mut self, pat: &Pat, value: &Expr, some: bool, rest: &[Stmt]) {
        match pat {
            Pat::Ident(name) if !some && is_own(value) => self.named(name, value, false, rest),
            Pat::Reference(r) if !some => {
                if let Pat::Ident(name) = &*r.pat {
                    self.named(name, value, false, rest);
                }
            }
            Pat::TupleStruct(t) if some && t.path.is_ident("Some") && t.elems.len() == 1 => {
                let pat = match &t.elems[0] {
                    Pat::Reference(r) => &*r.pat,
                    pat if is_own(value) => pat,
                    _ => return,
                };
                if let Pat::Ident(name) = pat {
                    self.named(name, value, true, rest);
                }
            }
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_expr_for_loop(&mut self, f: &'a syn::ExprForLoop) {
        let name = match &*f.pat {
            Pat::Reference(r) => &*r.pat,
            pat if is_own(&f.expr) => pat,
            _ => return visit::visit_expr_for_loop(self, f),
        };
        if let Pat::Ident(name) = name {
            self.named(name, &f.expr, true, &f.body.stmts);
        }
        visit::visit_expr_for_loop(self, f);
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        if let Expr::Let(l) = &*w.cond {
            self.opened(&l.pat, &l.expr, true, &w.body.stmts);
        }
        visit::visit_expr_while(self, w);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Expr::Let(l) = &*i.cond {
            self.opened(&l.pat, &l.expr, true, &i.then_branch.stmts);
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_block(&mut self, b: &'a Block) {
        for (n, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(l) = s
                && let Some(init) = &l.init
            {
                self.opened(&l.pat, &init.expr, init.diverge.is_some(), &b.stmts[n + 1..]);
            }
        }
        visit::visit_block(self, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn becomes(text: &str, new: &str) {
        let whole = |f: &str| {
            format!("const MOVES: [[i32; 2]; 2] = [[1, 0], [0, 1]];\nfn f(all: &[[i32; 3]]) {{\n{f}\n}}\n")
        };
        assert_eq!(pieces(&whole(text)).map(|t| t.replace("  ", " ")).as_deref(), Some(whole(new).as_str()));
    }

    #[test]
    fn the_elements_of_an_array_get_their_names_at_once() {
        becomes(
            "for &m in &MOVES {\nlet x = m[0];\nlet y = m[1];\ng(x, y);\n}",
            "for &[x, y] in &MOVES {\ng(x, y);\n}",
        );
        becomes(
            "for &m in all {\nlet x = m[0];\nlet mut z = m[2];\nz += g(x);\n}",
            "for &[x, _, mut z] in all {\nz += g(x);\n}",
        );
        becomes(
            "let mut q = VecDeque::new();\nq.push_back([1, 2]);\nwhile let Some(m) = q.pop_front() {\nlet x = m[0];\nlet y = m[1];\ng(x, y);\n}",
            "let mut q = VecDeque::new();\nq.push_back([1, 2]);\nwhile let Some([x, y]) = q.pop_front() {\ng(x, y);\n}",
        );
        let kept = |t: &str| assert_eq!(pieces(&format!("fn f(all: &[[i32; 3]]) {{\n{t}\n}}\n")), None);
        kept("for &m in all {\nlet x = m[0];\nlet y = m[1];\ng(x, y, m);\n}");
        kept("for m in &unknown {\nlet x = m[0];\nlet y = m[1];\ng(x, y);\n}");
        kept("for &m in all {\nlet x = m[0];\ng(x);\n}");
    }
}
