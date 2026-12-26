//! An arm that only leaves needs no braces: `']' => return true,`.

use super::edits::{Edits, at};
use super::syntax::{arguments, parsed};
use crate::visit::{self, Visit};
use syn::{Arm, Expr, Stmt};

/// The program with such arms.
pub fn unbraced(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut look = Look { edits: Edits::new(text), found: false };
    look.visit_file(&file);
    look.found.then(|| look.edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// What the block does, if that is only to leave.
fn leaves(body: &Expr) -> Option<&Expr> {
    let Expr::Block(b) = body else { return None };
    match &b.block.stmts[..] {
        [Stmt::Expr(e @ (Expr::Return(_) | Expr::Break(_) | Expr::Continue(_)), _)] if b.label.is_none() => {
            Some(e)
        }
        _ => None,
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_arm(&mut self, a: &'a Arm) {
        visit::visit_arm(self, a);
        let Some(e) = leaves(&a.body) else { return };
        let (whole, inner) = (at(&*a.body), at(e));
        // A remark in the block has no other place.
        let between = |part: &str| part.trim_matches(['{', '}', ';']).trim().is_empty();
        if between(&self.edits.all()[whole.start..inner.start])
            && between(&self.edits.all()[inner.end..whole.end])
        {
            self.edits.without(whole.start..inner.start);
            self.edits.instead(inner.end..whole.end, if a.comma.is_none() { "," } else { "" });
            self.found = true;
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::unbraced;

    #[test]
    fn what_only_leaves_has_no_braces() {
        let of = |arms: &str| {
            let text = format!("fn f() {{ match c {{ {arms} }} }}");
            unbraced(&text).map(|t| t[19..t.len() - 4].to_string())
        };
        assert_eq!(of("1 => { return x; } _ => {}").as_deref(), Some("1 => return x, _ => {}"));
        assert_eq!(
            of("1 => { break 'a }, _ => { continue; }").as_deref(),
            Some("1 => break 'a, _ => continue,")
        );
        assert_eq!(
            of("1 => { return match d { 2 => { return y; } _ => z }; }").as_deref(),
            Some("1 => return match d { 2 => return y, _ => z },")
        );
        assert_eq!(of("1 => { g(); return x; } _ => { h(); }"), None);
        assert_eq!(of("1 => { /* so */ return x; } _ => {}"), None);
    }
}
