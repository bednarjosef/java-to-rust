//! A loop that ends where there is nothing more for it says so at its head:
//! `while let Some(task) = waiting.pop() { .. }` for `loop { let Some(task) = waiting.pop() else { break; }; .. }`,
//! and what is only asked whether it is there has no name of its own before that:
//! `let Some(task) = next(n) else { return };` for `let task = next(n); let Some(task) = task else { return };`.

use super::edits::{Edits, at};
use super::syntax::{is_name, names_in, parsed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Block, Expr, Pat, Stmt};

/// The program with such loops and tests.
pub fn heads(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut heads = Heads { edits: Edits::new(text), found: false };
    heads.visit_file(&file);
    heads.found.then(|| heads.edits.rendered(&(0..text.len())))
}

struct Heads<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// `let pattern = of else { other };`, whose value may have a name in the statement before.
struct Test<'a> {
    pattern: &'a Pat,
    of: &'a Expr,
    other: &'a Expr,
    /// How many statements it takes.
    many: usize,
}

/// The test at the beginning of the statements.
fn test(stmts: &[Stmt]) -> Option<Test<'_>> {
    let (Stmt::Local(first), after) = stmts.split_first()? else { return None };
    let init = first.init.as_ref()?;
    if let Some((_, other)) = &init.diverge {
        return Some(Test { pattern: &first.pat, of: &init.expr, other, many: 1 });
    }
    let (Pat::Ident(name), [Stmt::Local(second), rest @ ..]) = (&first.pat, after) else { return None };
    let asked = second.init.as_ref()?;
    let (_, other) = asked.diverge.as_ref()?;
    let name = name.ident.to_string();
    if !is_name(&asked.expr, &name) {
        return None;
    }
    // Nothing else asks for it: what the pattern finds may have its name.
    let mut names = HashSet::new();
    names_in(other.to_token_stream(), &mut names);
    let mut bound = HashSet::new();
    names_in(second.pat.to_token_stream(), &mut bound);
    if !bound.contains(&name) {
        rest.iter().for_each(|s| names_in(s.to_token_stream(), &mut names));
    }
    (!names.contains(&name)).then_some(Test { pattern: &second.pat, of: &init.expr, other, many: 2 })
}

impl Heads<'_> {
    /// `while let pattern = of { .. }`, if that is what the loop does.
    fn head(&self, l: &syn::ExprLoop) -> Option<String> {
        let test = test(&l.body.stmts)?;
        let mut other = test.other;
        while let Expr::Block(b) = other {
            let [Stmt::Expr(one, _)] = &b.block.stmts[..] else { return None };
            other = one;
        }
        let Expr::Break(end) = other else { return None };
        let own = l.label.as_ref().map(|l| &l.name);
        if end.expr.is_some() || end.label.is_some() && end.label.as_ref() != own {
            return None;
        }
        let of = self.edits.rendered(&at(test.of));
        // What is lent for the head of such a loop is lent until the round ends.
        if ["borrow", "lock(", ".read()", ".write()"].iter().any(|w| of.contains(w)) || has_block(&of) {
            return None;
        }
        let begin = at(&l.body.stmts[test.many - 1]).end;
        let rest = self.edits.rendered(&(begin..at(&l.body).end));
        let label = l.label.as_ref().map_or(String::new(), |l| format!("{} ", self.edits.text(&at(l))));
        Some(format!("{label}while let {} = {of} {{{rest}", self.edits.text(&at(test.pattern))))
    }
}

/// Whether there is a block in the code that no brackets are around.
fn has_block(code: &str) -> bool {
    let mut depth = 0;
    code.chars().any(|c| {
        depth += match c {
            '(' | '[' => 1,
            ')' | ']' => -1,
            _ => 0,
        };
        c == '{' && depth == 0
    })
}

impl<'a> Visit<'a> for Heads<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        visit::visit_block(self, b);
        for i in 0..b.stmts.len() {
            if let Some(test) = test(&b.stmts[i..]).filter(|t| t.many == 2) {
                let of = self.edits.rendered(&at(test.of));
                if has_block(&of) {
                    continue;
                }
                let second = &b.stmts[i + 1];
                let Stmt::Local(syn::Local { init: Some(asked), .. }) = second else { continue };
                self.edits.instead(at(&*asked.expr), of);
                self.edits.instead(at(&b.stmts[i]).start..at(second).start, String::new());
                self.found = true;
            }
        }
    }

    fn visit_expr_loop(&mut self, l: &'a syn::ExprLoop) {
        visit::visit_expr_loop(self, l);
        if let Some(new) = self.head(l) {
            self.edits.instead(at(l), new);
            self.found = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(body: &str) -> Option<String> {
        let new = heads(&format!("fn f() {{\n{body}\n}}\n"))?;
        Some(new.strip_prefix("fn f() {\n")?.strip_suffix("\n}\n")?.to_string())
    }

    #[test]
    fn a_loop_ends_where_there_is_nothing_more() {
        assert_eq!(
            of("loop {\nlet Some(x) = q.pop() else { break; };\ng(x);\n}").as_deref(),
            Some("while let Some(x) = q.pop() {\ng(x);\n}")
        );
        assert_eq!(
            of("'a: loop {\nlet x = q.pop().map(|it| it.0);\nlet Some(x) = x else { break 'a };\ng(x);\n}")
                .as_deref(),
            Some("'a: while let Some(x) = q.pop().map(|it| it.0) {\ng(x);\n}")
        );
        assert_eq!(of("loop {\nlet Some(x) = q.pop() else { return; };\ng(x);\n}"), None);
        assert_eq!(of("loop {\nlet Some(x) = q.lock().unwrap().pop() else { break; };\ng(x);\n}"), None);
    }

    #[test]
    fn what_is_only_asked_for_has_no_name_before() {
        assert_eq!(
            of("let x = next(n);\nlet Some(x) = x else { return };\ng(x);").as_deref(),
            Some("let Some(x) = next(n) else { return };\ng(x);")
        );
        assert_eq!(of("let x = next(n);\nlet Some(y) = x else { return };\ng(x, y);"), None);
    }
}
