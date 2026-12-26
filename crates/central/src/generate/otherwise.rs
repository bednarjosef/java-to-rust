//! What a block leaves out is what an `else` is for: `if a { x } else { f(); y }` for
//! `'value: { if a { break 'value x; } f(); y }`.

use super::edits::{Edits, at};
use super::maybe::opposite;
use super::syntax::{all_functions, arguments};
use super::tails::tails;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Lifetime, Stmt};

/// How deep the choices may come to stand in one another.
const DEEPEST: usize = 3;

/// How often a choice can make room for the next.
const ROUNDS: usize = 4;

/// The program with choices for its jumps out of blocks.
pub fn otherwise(text: &str) -> Option<String> {
    let mut now = tails(text);
    for _ in 0..ROUNDS {
        let Some(next) = once(now.as_deref().unwrap_or(text)) else { break };
        now = tails(&next).or(Some(next));
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut blocks = Blocks { edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|f| blocks.visit_block(f.3));
    blocks.found.then(|| blocks.edits.rendered(&(0..text.len())))
}

struct Blocks<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// How often something leaves the block by its name.
struct Leaves<'a>(&'a Lifetime, usize);

impl<'a> Visit<'a> for Leaves<'_> {
    fn visit_lifetime(&mut self, l: &'a Lifetime) {
        self.1 += usize::from(l.ident == self.0.ident);
    }
}

/// The block by its name.
struct Own<'a>(&'a Lifetime);

impl Own<'_> {
    fn stays(&self, s: &Stmt) -> bool {
        let mut leaves = Leaves(self.0, 0);
        leaves.visit_stmt(s);
        leaves.1 == 0
    }

    fn stays_in(&self, e: &Expr) -> bool {
        let mut leaves = Leaves(self.0, 0);
        leaves.visit_expr(e);
        leaves.1 == 0
    }

    /// Whether nothing leaves the block but at the end of the statements.
    fn at_end(&self, list: &[Stmt]) -> bool {
        let Some((last, first)) = list.split_last() else { return true };
        let ends = match last {
            Stmt::Expr(e, _) => self.ends(e),
            s => self.stays(s),
        };
        ends && first.iter().all(|s| self.stays(s))
    }

    fn ends(&self, e: &Expr) -> bool {
        self.stays_in(e)
            || match e {
                Expr::Break(b) => b.expr.as_ref().is_none_or(|e| self.stays_in(e)),
                Expr::Block(b) => b.label.is_none() && self.at_end(&b.block.stmts),
                Expr::If(i) => {
                    self.stays_in(&i.cond)
                        && self.at_end(&i.then_branch.stmts)
                        && i.else_branch.as_ref().is_none_or(|(_, e)| self.ends(e))
                }
                Expr::Match(m) => {
                    let asks = |a: &syn::Arm| a.guard.as_ref().is_none_or(|(_, g)| self.stays_in(g));
                    self.stays_in(&m.expr) && m.arms.iter().all(|a| asks(a) && self.ends(&a.body))
                }
                _ => false,
            }
    }

    /// Whether the statements end with the jump, and do not jump before.
    fn leaves(&self, list: &[Stmt]) -> bool {
        let jumps = matches!(list.last(), Some(Stmt::Expr(Expr::Break(_), _)));
        jumps && list.last().is_some_and(|s| !self.stays(s)) && self.at_end(list)
    }

    /// The blocks that end where the block does, from the outermost on.
    fn last<'a>(&self, b: &'a Block) -> Vec<&'a Block> {
        fn within(e: &Expr) -> Vec<&Block> {
            match e {
                Expr::Block(b) if b.label.is_none() => vec![&b.block],
                Expr::If(i) => {
                    let mut all = vec![&i.then_branch];
                    all.extend(i.else_branch.iter().flat_map(|(_, e)| within(e)));
                    all
                }
                Expr::Match(m) => m.arms.iter().flat_map(|a| within(&a.body)).collect(),
                _ => Vec::new(),
            }
        }
        let mut all = vec![b];
        if let Some(Stmt::Expr(e, _)) = b.stmts.last() {
            all.extend(within(e).into_iter().flat_map(|b| self.last(b)));
        }
        all
    }

    /// The statements that leave the block and go on after them otherwise, if there is no other jump.
    fn choices<'a>(&self, list: &'a [Stmt]) -> Option<Vec<&'a Stmt>> {
        let mut out = Vec::new();
        let mut depth = 0;
        for (i, s) in list.iter().enumerate() {
            if self.stays(s) {
                continue;
            }
            let rest = &list[i + 1..];
            if rest.is_empty() && self.at_end(std::slice::from_ref(s)) {
                break;
            }
            let fine = match s {
                Stmt::Expr(Expr::If(c), _) => {
                    c.else_branch.is_none() && self.stays_in(&c.cond) && self.leaves(&c.then_branch.stmts)
                }
                Stmt::Local(l) => {
                    match l.init.as_ref().and_then(|i| Some((&i.expr, &*i.diverge.as_ref()?.1))) {
                        Some((value, Expr::Block(b))) => self.stays_in(value) && self.leaves(&b.block.stmts),
                        Some((value, e)) => self.stays_in(value) && matches!(e, Expr::Break(_)),
                        None => false,
                    }
                }
                _ => false,
            };
            if !fine || rest.is_empty() {
                return None;
            }
            depth += usize::from(i == 0 || self.stays(&list[i - 1]));
            out.push(s);
        }
        (!out.is_empty() && depth <= DEEPEST).then_some(out)
    }
}

/// Whether part of the condition gives names.
fn names_something(c: &Expr) -> bool {
    match c {
        Expr::Let(_) => true,
        Expr::Binary(b) => names_something(&b.left) || names_something(&b.right),
        _ => false,
    }
}

impl<'a> Visit<'a> for Blocks<'_> {
    fn visit_expr_block(&mut self, b: &'a syn::ExprBlock) {
        let own = b.label.as_ref().map(|l| Own(&l.name));
        let found = own.and_then(|own| {
            let mut last = own.last(&b.block);
            last.reverse();
            last.into_iter().find_map(|b| Some((b, own.choices(&b.stmts)?)))
        });
        let Some((block, choices)) = found else {
            visit::visit_expr_block(self, b);
            return;
        };
        let end = at(&block.brace_token.span.close()).start;
        let mut ends: Vec<String> = Vec::new();
        for s in choices {
            match s {
                Stmt::Expr(Expr::If(c), _) => {
                    let only = matches!(&c.then_branch.stmts[..], [Stmt::Expr(Expr::Break(b), _)] if b.expr.is_none());
                    if only && !names_something(&c.cond) {
                        let not = opposite(&c.cond, &self.edits).map(|n| n.0);
                        let not = not.unwrap_or_else(|| format!("!({})", self.edits.text(&at(&*c.cond))));
                        self.edits.put(at(s), format!("if {not} {{"));
                    } else {
                        let after = at(&c.then_branch).end;
                        self.edits.put(after..at(s).end, " else {");
                    }
                    ends.push("}\n".to_string());
                }
                Stmt::Local(l) => {
                    let Some((init, (_, other))) =
                        l.init.as_ref().and_then(|i| Some((i, i.diverge.as_ref()?)))
                    else {
                        return;
                    };
                    let (pat, value) = (self.edits.text(&at(&l.pat)), self.edits.text(&at(&*init.expr)));
                    let nothing = |b: &Block| matches!(&b.stmts[..], [Stmt::Expr(Expr::Break(b), _)] if b.expr.is_none());
                    let other = match &**other {
                        Expr::Block(b) if nothing(&b.block) => String::new(),
                        Expr::Break(b) if b.expr.is_none() => String::new(),
                        Expr::Block(b) => format!(" else {}", self.edits.text(&at(&b.block))),
                        e => format!(" else {{ {} }}", self.edits.text(&at(e))),
                    };
                    self.edits.put(at(s), format!("if let {pat} = {value} {{"));
                    ends.push(format!("}}{other}\n"));
                }
                _ => return,
            }
        }
        // The last that opens is the first that ends.
        ends.into_iter().rev().for_each(|text| self.edits.put(end..end, text));
        self.found = true;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(text: &str) -> String {
        once(text).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_jump_to_the_end_is_a_choice() {
        let text = "fn f() {\n'next: {\nif a == 1 {\nbreak 'next;\n}\ng();\n}\ni += 1;\n}\n";
        assert_eq!(flat(text), "fn f() { 'next: { if a != 1 { g(); } } i += 1; }");
        let text = "fn f() -> i32 {\n'v: {\nif a {\nh();\nbreak 'v 1;\n}\nlet Some(x) = b else {\nbreak 'v 2;\n};\ng(x)\n}\n}\n";
        let new = "fn f() -> i32 { 'v: { if a { h(); break 'v 1; } else { if let Some(x) = b { g(x) } else { break 'v 2; } } } }";
        assert_eq!(flat(text), new);
    }

    #[test]
    fn a_jump_out_of_a_loop_stays() {
        let text = "fn f() {\n'next: {\nif a {\nbreak 'next;\n}\nfor x in y {\nif x {\nbreak 'next;\n}\n}\ng();\n}\n}\n";
        assert!(once(text).is_none());
    }
}
