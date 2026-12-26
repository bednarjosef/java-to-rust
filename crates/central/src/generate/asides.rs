//! A choice that is itself what a test looks at gets a name before it:
//! `let rules = if text.is_empty() { &self.none } else { self.find(text) };` and then
//! `if let Some(rules) = rules {`, where `if let Some(rules) = if text.is_empty() {` has to be read twice.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, parsed, times};
use crate::visit::Visit;
use quote::ToTokens;
use syn::{BinOp, Block, Expr, ExprLet, Pat, Stmt};

/// The program with such names.
pub fn asides(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut tests = Tests { edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|(_, _, _, block)| tests.visit_block(block));
    tests.found.then(|| tests.edits.rendered(&(0..text.len())))
}

struct Tests<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// What a condition looks at first.
fn first(cond: &Expr) -> Option<&ExprLet> {
    match cond {
        Expr::Let(l) => Some(l),
        Expr::Binary(b) if matches!(b.op, BinOp::And(_)) => first(&b.left),
        _ => None,
    }
}

/// The one name that a pattern gives.
fn given(p: &Pat) -> Option<&syn::Ident> {
    match p {
        Pat::Ident(p) if p.subpat.is_none() => Some(&p.ident),
        Pat::TupleStruct(t) if t.elems.len() == 1 => given(&t.elems[0]),
        Pat::Reference(r) => given(&r.pat),
        _ => None,
    }
}

impl Tests<'_> {
    /// The choice that the statement looks at, and a name for it that nothing after it means.
    fn choice(&self, s: &Stmt, then: &[Stmt]) -> Option<(At, String)> {
        let Stmt::Expr(Expr::If(test), _) = s else { return None };
        let looked = first(&test.cond)?;
        let chosen = matches!(&*looked.expr, Expr::If(_) | Expr::Match(_));
        let name = given(&looked.pat)?;
        let other = test.else_branch.as_ref().map_or(0, |(_, e)| times(e.to_token_stream(), name));
        let after: usize = then.iter().map(|s| times(s.to_token_stream(), name)).sum();
        (chosen && other + after == 0).then(|| (at(&*looked.expr), name.to_string()))
    }
}

impl<'ast> Visit<'ast> for Tests<'_> {
    fn visit_block(&mut self, b: &'ast Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Some((choice, name)) = self.choice(s, &b.stmts[i + 1..]) {
                let start = at(s).start;
                self.edits.put(start..start, format!("let {name} = {};\n", self.edits.text(&choice)));
                self.edits.instead(choice, name);
                self.found = true;
            } else {
                self.visit_stmt(s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::asides;

    fn of(body: &str) -> Option<String> {
        let text = asides(&format!("fn f() {{\n{body}\n}}\n"))?;
        Some(text.strip_prefix("fn f() {\n")?.strip_suffix("\n}\n")?.to_string())
    }

    #[test]
    fn a_choice_that_a_test_looks_at_gets_a_name() {
        assert_eq!(
            of("if let Some(rules) = if early { first() } else { second() } {\nshow(rules);\n}").unwrap(),
            "let rules = if early { first() } else { second() };\nif let Some(rules) = rules {\nshow(rules);\n}"
        );
        assert_eq!(
            of("if let Some(&n) = match way { Way::Up => a.get(0), _ => None } && n > 1 {\nshow(n);\n}")
                .unwrap(),
            "let n = match way { Way::Up => a.get(0), _ => None };\nif let Some(&n) = n && n > 1 {\nshow(n);\n}"
        );
    }

    #[test]
    fn a_name_that_means_something_else_stays() {
        assert_eq!(of("if let Some(n) = if early { a } else { b } {\nshow(n);\n}\nshow(n);"), None);
        assert_eq!(of("if let Some(n) = if early { a } else { b } {\nshow(1);\n} else {\nshow(n);\n}"), None);
        assert_eq!(of("if let Some(n) = a {\nshow(n);\n}"), None);
    }
}
