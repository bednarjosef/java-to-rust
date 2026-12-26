//! What is looked up only after a test of whether it is there: `if let Some(name) = all.get("name")`
//! has both in one, for `if all.contains_key("name")` with `all["name"]` in what it guards, and so has
//! `let Some(name) = all.get("name") else { return };` for a test that leaves without it.

use super::edits::{At, Edits, at};
use super::outright::leaves;
use super::shorter::is_steady;
use super::syntax::{arguments, times};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, ExprIf, ExprMethodCall, Stmt};

/// The program with such tests as they are asked in Rust.
pub fn looked(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut look = Look { text, edits: Edits::new(text), changed: false };
    look.visit_file(&file);
    look.changed.then(|| look.edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    text: &'t str,
    edits: Edits<'t>,
    changed: bool,
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_block(&mut self, b: &'a Block) {
        for (n, s) in b.stmts.iter().enumerate() {
            if let Stmt::Expr(Expr::If(i), _) = s {
                self.guarded(i, matches!(s, Stmt::Expr(_, Some(_))), &b.stmts[n + 1..]);
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_if(&mut self, i: &'a ExprIf) {
        self.asked(i);
        visit::visit_expr_if(self, i);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        // `!x.is_some()`
        if let Expr::Unary(u) = e
            && matches!(u.op, syn::UnOp::Not(_))
            && let Expr::MethodCall(m) = &*u.expr
            && m.method == "is_some"
        {
            self.edits.put(at(&u.op), "");
            self.edits.put(at(&m.method), "is_none");
            self.changed = true;
        }
        visit::visit_expr(self, e);
    }
}

impl Look<'_> {
    fn asked(&mut self, i: &ExprIf) -> Option<()> {
        let mut all = Vec::new();
        conjuncts(&i.cond, &mut all);
        for (n, test) in all.iter().enumerate() {
            let Some((of, key)) = lookup(test) else { continue };
            let mut uses =
                Uses { text: self.text, of: &self.text[at(of)], key: &self.text[at(key)], found: Vec::new() };
            all[n + 1..].iter().for_each(|e| uses.visit_expr(e));
            uses.visit_block(&i.then_branch);
            let uses = uses.found;
            if uses.is_empty() {
                continue;
            }
            let name = free(key, |name| {
                times(i.cond.to_token_stream(), name) + times(i.then_branch.to_token_stream(), name)
            })?;
            self.edits
                .instead(at(*test), format!("let Some({name}) = {}.get({})", self.text(of), self.text(key)));
            for (part, whole) in uses {
                self.edits.instead(part, if whole { format!("*{name}") } else { name.clone() });
            }
            self.changed = true;
            return Some(());
        }
        None
    }

    /// `if !all.contains_key(&k) { return; }`, and what comes after it needs `all[&k]`.
    fn guarded(&mut self, i: &ExprIf, ends: bool, after: &[Stmt]) -> Option<()> {
        let (of, key) = match &*i.cond {
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => lookup(&u.expr)?,
            Expr::MethodCall(m) if m.method == "is_none" => looks(&m.receiver)?,
            _ => return None,
        };
        if i.else_branch.is_some() || !leaves(&i.then_branch) {
            return None;
        }
        let mut uses =
            Uses { text: self.text, of: &self.text[at(of)], key: &self.text[at(key)], found: Vec::new() };
        after.iter().for_each(|s| uses.visit_stmt(s));
        let uses = uses.found;
        if uses.is_empty() {
            return None;
        }
        let name = free(key, |name| after.iter().map(|s| times(s.to_token_stream(), name)).sum())?;
        // What is only copied is copied at once.
        let copied = uses.iter().all(|(_, whole)| *whole);
        let bound = if copied { format!("&{name}") } else { name.clone() };
        let then = at(&i.then_branch);
        let head = format!("let Some({bound}) = {}.get({}) else ", self.text(of), self.text(key));
        self.edits.put(at(i).start..then.start, head);
        if !ends {
            self.edits.put(then.end..then.end, ";");
        }
        for (part, whole) in uses {
            self.edits.instead(part, if whole && !copied { format!("*{name}") } else { name.clone() });
        }
        self.changed = true;
        Some(())
    }

    fn text(&self, e: &Expr) -> &str {
        &self.text[at(e)]
    }
}

/// A name for what is there under the key, which `times` finds nowhere else.
fn free(key: &Expr, times: impl Fn(&syn::Ident) -> usize) -> Option<String> {
    let named = match key {
        Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) => Some(super::snake(&s.value())),
        _ => None,
    };
    let free = |name: &String| syn::parse_str::<syn::Ident>(name).is_ok_and(|name| times(&name) == 0);
    named.into_iter().chain(["value".into(), "found".into()]).find(free)
}

/// The parts of a condition that all have to hold.
fn conjuncts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
            conjuncts(&b.left, out);
            conjuncts(&b.right, out);
        }
        e => out.push(e),
    }
}

/// `all.get(key).is_some()` or `all.contains_key(key)`: where it looks, and for what.
fn lookup(e: &Expr) -> Option<(&Expr, &Expr)> {
    let one = |m: &'_ ExprMethodCall, name: &str| m.method == name && m.args.len() == 1;
    let Expr::MethodCall(m) = e else { return None };
    let get = match &*m.receiver {
        Expr::MethodCall(get) if m.method == "is_some" && one(get, "get") => get,
        _ if one(m, "contains_key") => m,
        _ => return None,
    };
    place(get)
}

/// `all.get(key)`: where it looks, and for what.
fn looks(e: &Expr) -> Option<(&Expr, &Expr)> {
    match e {
        Expr::MethodCall(get) if get.method == "get" && get.args.len() == 1 => place(get),
        _ => None,
    }
}

fn place(get: &ExprMethodCall) -> Option<(&Expr, &Expr)> {
    let key = get.args.first()?;
    let fixed = match key {
        Expr::Reference(r) => is_steady(&r.expr),
        Expr::Lit(_) => true,
        key => is_steady(key),
    };
    (fixed && is_steady(&get.receiver)).then_some((&*get.receiver, key))
}

/// Where the same thing is looked up again, and whether the value itself is wanted there.
struct Uses<'t> {
    text: &'t str,
    of: &'t str,
    key: &'t str,
    found: Vec<(At, bool)>,
}

impl Uses<'_> {
    fn is(&self, e: &Expr) -> bool {
        matches!(e, Expr::Index(i)
            if self.text[at(&i.expr)] == *self.of && self.text[at(&i.index)] == *self.key)
    }
}

impl<'a> Visit<'a> for Uses<'_> {
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Reference(r) if r.mutability.is_none() && self.is(&r.expr) => {
                self.found.push((at(e), false));
            }
            Expr::MethodCall(m) if self.is(&m.receiver) => {
                self.found.push((at(&m.receiver), false));
                m.args.iter().for_each(|a| self.visit_expr(a));
            }
            Expr::Field(f) if self.is(&f.base) => self.found.push((at(&f.base), false)),
            Expr::Index(i) if self.is(&i.expr) => {
                self.found.push((at(&i.expr), false));
                self.visit_expr(&i.index);
            }
            e if self.is(e) => self.found.push((at(e), true)),
            _ => visit::visit_expr(self, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(code: &str) -> Option<String> {
        let new = looked(&format!("fn f() {{\n{code}\n}}\n"))?;
        Some(new.strip_prefix("fn f() {\n")?.strip_suffix("\n}\n")?.to_string())
    }

    #[test]
    fn a_test_and_a_lookup_are_one() {
        assert_eq!(
            of("if row.get(\"HitSpeed\").is_some() { text(&row[\"HitSpeed\"]) } else { 0 }").unwrap(),
            "if let Some(hit_speed) = row.get(\"HitSpeed\") { text(hit_speed) } else { 0 }"
        );
        assert_eq!(
            of("if a && self.all.contains_key(&k) && self.all[&k] > 1 { n += self.all[&k]; }").unwrap(),
            "if a && let Some(value) = self.all.get(&k) && *value > 1 { n += *value; }"
        );
        assert_eq!(of("if !a.get(1).is_some() { b(); }").unwrap(), "if a.get(1).is_none() { b(); }");
        assert_eq!(of("if all.contains_key(&k) { n += 1; }"), None);
        assert_eq!(
            of("if !all.contains_key(&k) { return 0; }\nn += all[&k];\nn * all[&k]").unwrap(),
            "let Some(&value) = all.get(&k) else { return 0; };\nn += value;\nn * value"
        );
        assert_eq!(
            of("if all.get(&k).is_none() { continue; }\nshow(&all[&k])").unwrap(),
            "let Some(value) = all.get(&k) else { continue; };\nshow(value)"
        );
    }
}
