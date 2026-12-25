//! What is copied out of its place only to be used once is used there: `*stack.last().unwrap()` for
//! `stack.last().copied().unwrap()`, and `counts[&key]` for `counts.get(&key).copied().unwrap()`.

use super::edits::{Edits, at};
use super::syntax::arguments;
use syn::visit::{self, Visit};
use syn::{Expr, ExprMethodCall, Stmt};

pub fn lookups(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut look = Look { edits: Edits::new(text), found: false };
    look.visit_file(&file);
    look.found.then(|| look.edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// How what is around the value uses it.
#[derive(PartialEq)]
enum Use {
    /// It takes the value.
    Value,
    /// A loan of it will do: `&value`, `value.field`, or nothing uses it.
    Loan,
    /// A method that may not be the same for a loan.
    Method,
}

impl Look<'_> {
    fn look(&mut self, e: &Expr, by: Use) {
        let Some((unwrap, copied)) = copied(e) else { return };
        let place = at(&copied.receiver);
        match looked_up(&copied.receiver) {
            Some(get) => {
                self.edits.put(at(&get.receiver).end..get.paren_token.span.open().byte_range().end, "[");
                self.edits.put(get.paren_token.span.close().byte_range().start..at(unwrap).end, "]");
            }
            None if by == Use::Method => return,
            None => {
                if by == Use::Value {
                    self.edits.put(place.start..place.start, "*");
                }
                self.edits.put(place.end..at(copied).end, "");
            }
        }
        self.found = true;
    }
}

impl<'ast> Visit<'ast> for Look<'_> {
    fn visit_stmt(&mut self, s: &'ast Stmt) {
        match s {
            Stmt::Expr(e, Some(_)) if copied(e).is_some() => {
                self.look(e, Use::Loan);
                visit::visit_expr(self, e);
            }
            _ => visit::visit_stmt(self, s),
        }
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        // What is shown looks the same as its loan does.
        let shown = ["print", "println", "eprint", "eprintln", "format", "write", "writeln", "panic"];
        let shown = shown.iter().any(|name| m.path.is_ident(name));
        for e in arguments(m).into_iter().flatten() {
            if shown && copied(e).is_some() {
                self.look(e, Use::Loan);
                visit::visit_expr(self, e);
            } else {
                self.visit_expr(e);
            }
        }
    }

    fn visit_expr(&mut self, e: &'ast Expr) {
        let (inner, by) = match e {
            Expr::MethodCall(m) => (&m.receiver, Use::Method),
            Expr::Field(f) => (&f.base, Use::Loan),
            Expr::Index(i) => (&i.expr, Use::Loan),
            Expr::Reference(r) if r.mutability.is_none() => {
                if let Some((_, copied)) = copied(&r.expr)
                    && looked_up(&copied.receiver).is_none()
                {
                    self.edits.put(at(e).start..at(&r.expr).start, "");
                }
                (&r.expr, Use::Loan)
            }
            _ => {
                self.look(e, Use::Value);
                return visit::visit_expr(self, e);
            }
        };
        if copied(inner).is_some() {
            self.look(inner, by);
            // The value itself is seen to; what is in it is not.
            visit::visit_expr(self, inner);
            if let Expr::MethodCall(m) = e {
                m.args.iter().for_each(|a| self.visit_expr(a));
            } else if let Expr::Index(i) = e {
                self.visit_expr(&i.index);
            }
        } else {
            self.look(e, Use::Value);
            visit::visit_expr(self, e);
        }
    }
}

/// `x.copied().unwrap()`, and the `x.copied()` in it.
fn copied(e: &Expr) -> Option<(&ExprMethodCall, &ExprMethodCall)> {
    let Expr::MethodCall(unwrap) = e else { return None };
    let Expr::MethodCall(copied) = &*unwrap.receiver else { return None };
    (unwrap.method == "unwrap" && copied.method == "copied").then_some((unwrap, copied))
}

/// `list.get(key)`, for which `list[key]` will do.
fn looked_up(e: &Expr) -> Option<&ExprMethodCall> {
    let Expr::MethodCall(get) = e else { return None };
    (get.method == "get" && get.args.len() == 1).then_some(get)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn becomes(old: &str, new: &str) {
        let of = |code: &str| format!("fn run() {{\n{code}\n}}\n");
        assert_eq!(lookups(&of(old)).expect("it is found"), of(new));
    }

    #[test]
    fn what_is_copied_is_used_in_its_place() {
        becomes("if n < s.last().copied().unwrap() { s.pop(); }", "if n < *s.last().unwrap() { s.pop(); }");
        becomes("m.get(&(i - 1)).copied().unwrap() + 1", "m[&(i - 1)] + 1");
        becomes("m.get(&a.get(i).copied().unwrap()).copied().unwrap().abs()", "m[&a[i]].abs()");
        becomes("s.last().copied().unwrap();", "s.last().unwrap();");
        becomes("f(&s.first().copied().unwrap())", "f(s.first().unwrap())");
        becomes("println!(\"{}\", s.pop().copied().unwrap())", "println!(\"{}\", s.pop().unwrap())");
        becomes("s.first().copied().unwrap().x", "s.first().unwrap().x");
        assert!(lookups("fn run() {\ns.first().copied().unwrap().max(1)\n}\n").is_none());
    }
}
