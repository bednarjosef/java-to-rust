//! A place is used before it is counted on: `all[self.size] = x;` and `self.size += 1;` for an index that
//! counts while it is worked out. Where it is the last thing that a block gives, the count comes first,
//! and `left[i - 1]` after it.

use crate::generate::edits::{Edits, at};
use crate::generate::plainly::is_quiet;
use crate::generate::syntax::{all_functions, arguments, bare, is_name, parsed, times_alone};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// The program with such places, but for those in the `refused` functions, and which functions have some.
pub fn counted(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        let function = format!("{of}::{}", sig.ident);
        if refused.contains(&function) {
            continue;
        }
        let mut counts = Counts { edits: &mut edits, found: false };
        counts.visit_block(block);
        if counts.found {
            changed.insert(function);
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// The statements that say what a place was and count on from it, with the name for what it was.
fn step(stmts: &[Stmt]) -> Option<(&syn::Ident, &Expr, &Stmt)> {
    let [Stmt::Local(l), count] = stmts else { return None };
    let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
    let Stmt::Expr(Expr::Binary(b), Some(_)) = count else { return None };
    let same = |a: &Expr, b: &Expr| a.to_token_stream().to_string() == b.to_token_stream().to_string();
    let fine = matches!(b.op, syn::BinOp::AddAssign(_))
        && init.diverge.is_none()
        && name.mutability.is_none()
        && same(&init.expr, &b.left)
        && is_quiet(&init.expr)
        && matches!(&*b.right, Expr::Lit(l) if l.to_token_stream().to_string() == "1");
    fine.then_some((&name.ident, &init.expr, count))
}

/// Finds the blocks in a statement that give what a place was before it was counted on.
struct Blocks<'a> {
    found: Vec<(&'a syn::ExprBlock, &'a Expr, &'a Stmt)>,
}

impl<'a> Visit<'a> for Blocks<'a> {
    fn visit_expr_block(&mut self, b: &'a syn::ExprBlock) {
        if let [first @ .., Stmt::Expr(last, None)] = &b.block.stmts[..]
            && let Some((name, place, count)) = step(first)
            && is_name(last, &name.to_string())
            && b.label.is_none()
        {
            self.found.push((b, place, count));
        }
        visit::visit_expr_block(self, b);
    }
}

struct Counts<'e, 't> {
    edits: &'e mut Edits<'t>,
    found: bool,
}

impl Counts<'_, '_> {
    /// A statement in which one place is counted on.
    fn statement(&mut self, s: &Stmt) {
        let mut blocks = Blocks { found: Vec::new() };
        blocks.visit_stmt(s);
        let [(block, place, count)] = blocks.found[..] else { return };
        let place = self.edits.text(&at(place)).to_string();
        let part = at(s);
        let all = self.edits.text(&part);
        let inner = at(block);
        let mut new =
            format!("{}{place}{}", &all[..inner.start - part.start], &all[inner.end - part.start..]);
        new = new.replacen(&format!("({place}) as "), &format!("{place} as "), 1);
        let Ok(Stmt::Local(syn::Local { init: Some(_), .. }) | Stmt::Expr(Expr::Assign(_), Some(_))) =
            syn::parse_str::<Stmt>(&new)
        else {
            return;
        };
        let fine = match syn::parse_str::<Stmt>(&new) {
            Ok(Stmt::Local(l)) => {
                let lent = |i: &syn::LocalInit| matches!(&*i.expr, Expr::Reference(_));
                l.init.is_some_and(|i| i.diverge.is_none() && is_quiet(&i.expr) && !lent(&i))
            }
            Ok(Stmt::Expr(Expr::Assign(a), _)) => {
                let Expr::Index(into) = &*a.left else { return };
                let list = into.expr.to_token_stream().to_string().replace(' ', "");
                // The list could hold the count itself.
                is_quiet(&a.left) && is_quiet(&a.right) && !place.replace(' ', "").starts_with(&list)
            }
            _ => false,
        };
        if !fine || new.matches(&place).count() != 1 {
            return;
        }
        let count = self.edits.text(&at(count));
        self.edits.instead(part, format!("{new}\n{count}"));
        self.found = true;
    }

    /// A block whose last line takes something from the place that has been counted on.
    fn last(&mut self, stmts: &[Stmt]) {
        let [.., first, count, Stmt::Expr(last, None)] = stmts else { return };
        let Some((name, place, _)) = step(&stmts[stmts.len() - 3..stmts.len() - 1]) else { return };
        let Expr::Index(i) = last else { return };
        let list = i.expr.to_token_stream().to_string();
        let place = self.edits.text(&at(place)).to_string();
        let fine = is_name(bare(&i.index), &name.to_string())
            && is_quiet(&i.expr)
            && times_alone(i.expr.to_token_stream(), name) == 0
            && !list.replace(' ', "").contains(&place);
        if fine {
            self.edits.put(at(first).start..at(count).start, "");
            self.edits.put(at(&i.index), format!("{place} - 1"));
            self.found = true;
        }
    }
}

impl<'a> Visit<'a> for Counts<'_, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for s in &b.stmts {
            self.statement(s);
        }
        self.last(&b.stmts);
        visit::visit_block(self, b);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(body: &str) -> Option<String> {
        counted(&format!("fn f() {{\n{body}}}\n"), &HashSet::new()).map(|(new, _)| new)
    }

    #[test]
    fn a_place_is_used_before_it_is_counted_on() {
        let block = "{\n    let before = self.size;\n    self.size += 1;\n    before\n}";
        let text = format!("self.all[{block}] = x;\n");
        assert_eq!(new(&text).as_deref(), Some("fn f() {\nself.all[self.size] = x;\nself.size += 1;\n}\n"));
        let text = format!("let c = bytes[({block}) as usize];\n");
        assert_eq!(
            new(&text).as_deref(),
            Some("fn f() {\nlet c = bytes[self.size as usize];\nself.size += 1;\n}\n")
        );
        let text = "x = if a {\n    let before = i;\n    i += 1;\n    left[before]\n} else {\n    0\n};\n";
        assert_eq!(
            new(text).as_deref(),
            Some("fn f() {\nx = if a {\n    i += 1;\n    left[i - 1]\n} else {\n    0\n};\n}\n")
        );
    }

    #[test]
    fn who_asks_for_the_place_meanwhile_counts_first() {
        let block = "{\n    let before = n;\n    n += 1;\n    before\n}";
        assert_eq!(new(&format!("all[{block}] = n;\n")), None);
        assert_eq!(new(&format!("all[{block}] = g(&mut all);\n")), None);
        let block = "{\n    let before = all[0];\n    all[0] += 1;\n    before\n}";
        assert_eq!(new(&format!("all[{block}] = 3;\n")), None);
    }
}
