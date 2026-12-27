//! What a function makes for itself is its own, `let mut game = Game { .. };`, and only lent to those that
//! it calls: `let game = &mut Game { .. };` is how it was written while every function got it as a loan.

use crate::generate::edits::{Edits, at};
use crate::generate::syntax::{all_functions, arguments, bare, is_name, parsed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, FnArg, Pat, Stmt, Type};

/// The methods of the library that change what they are called on.
const CHANGING: [&str; 22] = [
    "append",
    "as_mut",
    "clear",
    "dedup",
    "drain",
    "entry",
    "extend",
    "fill",
    "get_mut",
    "insert",
    "iter_mut",
    "last_mut",
    "pop",
    "pop_front",
    "push",
    "push_back",
    "push_front",
    "push_str",
    "remove",
    "retain",
    "swap",
    "take",
];

/// The program with such values owned by who makes them, but for those in the `refused` functions, and
/// which functions have some.
pub fn owned(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let mut taken: HashMap<String, Vec<Vec<Lent>>> = HashMap::new();
    for (_, _, sig, _) in all_functions(&file) {
        let all = sig.inputs.iter().map(|input| match input {
            FnArg::Receiver(r) if r.reference.is_none() => Lent::No,
            FnArg::Receiver(r) if r.mutability.is_some() => Lent::ToChange,
            FnArg::Receiver(_) => Lent::ToLook,
            FnArg::Typed(t) => match &*t.ty {
                Type::Reference(r) if r.mutability.is_some() => Lent::ToChange,
                Type::Reference(_) => Lent::ToLook,
                _ => Lent::No,
            },
        });
        taken.entry(sig.ident.to_string()).or_default().push(all.collect());
    }
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        let function = format!("{of}::{}", sig.ident);
        if refused.contains(&function) {
            continue;
        }
        for (i, s) in block.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            let Pat::Ident(name) = &l.pat else { continue };
            let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none()) else { continue };
            let Expr::Reference(r) = &*init.expr else { continue };
            if r.mutability.is_none() || name.mutability.is_some() || !is_made(&r.expr) {
                continue;
            }
            let name = name.ident.to_string();
            let mut uses =
                Uses { name: &name, taken: &taken, edits: Edits::new(text), changed: false, lost: false };
            block.stmts[i + 1..].iter().for_each(|s| uses.visit_stmt(s));
            if uses.lost || !uses.changed {
                continue;
            }
            edits.append(uses.edits);
            edits.put(at(&l.pat), format!("mut {name}"));
            edits.put(at(&init.expr).start..at(&r.expr).start, "");
            changed.insert(function.clone());
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// How a function takes what it is given.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lent {
    No,
    ToLook,
    ToChange,
}

/// Whether it is an object that is made there.
fn is_made(e: &Expr) -> bool {
    match e {
        Expr::Struct(_) => true,
        Expr::Call(c) => matches!(&*c.func, Expr::Path(p) if p.path.segments.len() == 2),
        _ => false,
    }
}

struct Uses<'s, 't> {
    name: &'s str,
    /// How the functions of each name take what they are given.
    taken: &'s HashMap<String, Vec<Vec<Lent>>>,
    edits: Edits<'t>,
    changed: bool,
    lost: bool,
}

impl Uses<'_, '_> {
    /// How a function, or each of several of this name with `all` parameters, takes the one at `n`.
    fn takes(&self, function: &str, n: usize, all: usize) -> Lent {
        let Some(known) = self.taken.get(function) else { return Lent::No };
        let mut ways = known.iter().filter(|f| f.len() == all).map(|f| f[n]);
        let first = ways.next().unwrap_or(Lent::No);
        if ways.all(|w| w == first) { first } else { Lent::No }
    }

    fn argument(&mut self, e: &Expr, takes: Lent) {
        if !is_name(bare(e), self.name) {
            return;
        }
        match takes {
            Lent::No => self.lost = true,
            Lent::ToLook => self.edits.put(at(e).start..at(e).start, "&"),
            Lent::ToChange => {
                self.changed = true;
                self.edits.put(at(e).start..at(e).start, "&mut ");
            }
        }
    }

    /// Whether the place is in the object.
    fn within(&self, e: &Expr) -> bool {
        match e {
            Expr::Field(f) => self.within(&f.base),
            Expr::Index(i) => self.within(&i.expr),
            Expr::Paren(p) => self.within(&p.expr),
            Expr::Unary(u) => self.within(&u.expr),
            _ => is_name(e, self.name),
        }
    }
}

impl<'a> Visit<'a> for Uses<'_, '_> {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.lost |= p.ident == self.name;
        visit::visit_pat_ident(self, p);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        self.lost |=
            c.capture.is_some() && crate::generate::syntax::asks(&c.to_token_stream().to_string(), self.name);
        visit::visit_expr_closure(self, c);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        // Wherever it may stand has been looked at before this.
        self.lost |= is_name(e, self.name);
        visit::visit_expr(self, e);
    }

    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        if !is_name(&f.base, self.name) {
            visit::visit_expr_field(self, f);
        }
    }

    fn visit_expr_unary(&mut self, u: &'a syn::ExprUnary) {
        if matches!(u.op, syn::UnOp::Deref(_)) && is_name(&u.expr, self.name) {
            self.edits.put(at(&u.op), "");
        } else {
            visit::visit_expr_unary(self, u);
        }
    }

    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        self.changed |= self.within(&a.left);
        visit::visit_expr_assign(self, a);
    }

    fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
        self.changed |= crate::generate::syntax::is_assignment(&b.op) && self.within(&b.left);
        visit::visit_expr_binary(self, b);
    }

    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        self.changed |= r.mutability.is_some() && self.within(&r.expr);
        visit::visit_expr_reference(self, r);
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        let name = match &*c.func {
            Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        for (i, a) in c.args.iter().enumerate() {
            let takes = name.as_ref().map_or(Lent::No, |f| self.takes(f, i, c.args.len()));
            self.argument(a, takes);
            if !is_name(bare(a), self.name) {
                self.visit_expr(a);
            }
        }
        self.visit_expr(&c.func);
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        let (method, all) = (m.method.to_string(), m.args.len() + 1);
        if self.within(&m.receiver) {
            self.changed |=
                CHANGING.contains(&method.as_str()) || self.takes(&method, 0, all) == Lent::ToChange;
        }
        if !is_name(&m.receiver, self.name) {
            self.visit_expr(&m.receiver);
        }
        for (i, a) in m.args.iter().enumerate() {
            self.argument(a, self.takes(&method, i + 1, all));
            if !is_name(bare(a), self.name) {
                self.visit_expr(a);
            }
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.lost |= crate::generate::syntax::asks(&m.tokens.to_string(), self.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_function_makes_is_its_own() {
        let text = "fn add(to: &mut Bank, n: i32) {\n    to.sum += n;\n}\n\nfn sum(of: &Bank) -> i32 {\n    of.sum\n}\n\n\
                    fn main() {\n    let bank = &mut Bank { sum: 0 };\n    add(bank, 3);\n    println!(\"{}\", sum(bank) + bank.sum);\n}\n";
        let new = text
            .replace("let bank = &mut Bank", "let mut bank = Bank")
            .replace("add(bank", "add(&mut bank")
            .replace("sum(bank)", "sum(&bank)");
        assert_eq!(owned(text, &HashSet::new()).map(|(new, _)| new), Some(new));
    }

    #[test]
    fn who_takes_a_loan_elsewhere_keeps_it() {
        let text = "fn main() {\n    let bank = &mut Bank { sum: 0 };\n    let kept = Some(bank);\n    kept.unwrap().sum = 3;\n}\n";
        assert_eq!(owned(text, &HashSet::new()), None);
    }
}
