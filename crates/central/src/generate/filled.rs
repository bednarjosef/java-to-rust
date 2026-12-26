//! What an object begins with is said where it is made: `Item { status: Status::Todo, parts: Vec::new() }`
//! for `let status = Status::Todo; let parts = Vec::new(); .. Item { status, parts }`.

use super::edits::{Edits, at};
use super::syntax::{all_functions, parsed, times};
use crate::visit::{self, Visit};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// The program without names for such values.
pub fn filled(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut starts = Starts { edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|(_, _, _, block)| starts.visit_block(block));
    starts.found.then(|| starts.edits.rendered(&(0..text.len())))
}

struct Starts<'t> {
    edits: Edits<'t>,
    found: bool,
}

impl<'ast> Visit<'ast> for Starts<'_> {
    fn visit_block(&mut self, b: &'ast syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
            let plain = name.by_ref.is_none() && name.mutability.is_none() && name.subpat.is_none();
            if !plain || !l.attrs.is_empty() || init.diverge.is_some() || !is_start(&init.expr) {
                continue;
            }
            let uses: usize = b.stmts[i + 1..].iter().map(|s| times(s.to_token_stream(), &name.ident)).sum();
            let mut field = Field { name: &name.ident, found: None };
            b.stmts[i + 1..].iter().for_each(|s| field.visit_stmt(s));
            let Some(found) = field.found.filter(|_| uses == 1) else { continue };
            let value = self.edits.text(&at(&*init.expr));
            self.edits.put(at(found), format!("{}: {value}", found.member.to_token_stream()));
            self.edits.without(at(l));
            self.found = true;
        }
        visit::visit_block(self, b);
    }
}

/// The field of an object that is made with the name, but for one that is made later, or again and again.
struct Field<'a, 'ast> {
    name: &'a syn::Ident,
    found: Option<&'ast syn::FieldValue>,
}

impl<'ast> Visit<'ast> for Field<'_, 'ast> {
    fn visit_expr_struct(&mut self, e: &'ast syn::ExprStruct) {
        for f in &e.fields {
            if matches!(&f.expr, Expr::Path(p) if p.path.is_ident(self.name)) {
                self.found = Some(f);
            }
        }
        visit::visit_expr_struct(self, e);
    }

    fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}

    fn visit_expr_for_loop(&mut self, _: &'ast syn::ExprForLoop) {}

    fn visit_expr_while(&mut self, _: &'ast syn::ExprWhile) {}

    fn visit_expr_loop(&mut self, _: &'ast syn::ExprLoop) {}
}

/// Whether the value is the same whenever it is worked out, and short: a number, `None`, `Kind::First`
/// or a container with nothing in it.
fn is_start(e: &Expr) -> bool {
    let upper = |i: &syn::Ident| i.to_string().starts_with(|c: char| c.is_uppercase());
    match e {
        Expr::Lit(l) => !matches!(&l.lit, syn::Lit::Str(s) if s.value().len() > 20),
        Expr::Unary(u) => matches!((&u.op, &*u.expr), (syn::UnOp::Neg(_), Expr::Lit(_))),
        Expr::Path(p) => {
            let last = p.path.segments.last().is_some_and(|s| upper(&s.ident));
            last && p.path.segments.len() < 3 && p.path.segments.iter().all(|s| s.arguments.is_empty())
        }
        Expr::Call(c) => {
            let Expr::Path(p) = &*c.func else { return false };
            let segments: Vec<_> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
            let [of, make] = &segments[..] else { return false };
            let ends = |all: &[&str]| all.iter().any(|end| of.ends_with(end));
            c.args.is_empty()
                && matches!(make.as_str(), "new" | "default")
                && (of == "Vec" || of == "String" || ends(&["Map", "Set", "Deque", "Heap"]))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_says_what_it_begins_with() {
        let text = "fn add(all: &mut Vec<Item>, title: String) {\nlet status = Status::Todo;\nlet parts = Vec::new();\nlet n = all.len();\nall.push(Item { n, title, status, parts });\n}\n";
        let new = "fn add(all: &mut Vec<Item>, title: String) {\nlet n = all.len();\nall.push(Item { n, title, status: Status::Todo, parts: Vec::new() });\n}\n";
        assert_eq!(filled(text).as_deref(), Some(new));
        // What is used twice has a name.
        assert_eq!(
            filled(&text.replace("let n = all.len()", "let n = parts.len()")),
            Some(
                new.replace("let n = all.len();\n", "let parts = Vec::new();\nlet n = parts.len();\n")
                    .replace("parts: Vec::new()", "parts")
            )
        );
        assert_eq!(
            filled(&text.replace("all.push(", "for _ in 0..2 { all.push(").replace(");\n}", "); }\n}")),
            None
        );
    }
}
