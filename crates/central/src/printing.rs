//! Whether a program can print many lines, by how its loops nest. Each line that is written by
//! itself costs a call of the system, which is most of the time of a program that prints much;
//! one that prints a few needs no more than Rust's own `println!`.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::HashMap;

/// So many lines are many.
const MANY: u64 = 1000;

/// How many elements a collection is taken to have.
const SOME: u64 = 100;

/// Whether the program can print many lines.
pub fn much(p: &Closed) -> bool {
    let mut runs: HashMap<MethodKey, u64> = HashMap::from([(p.entry.clone(), 1)]);
    let mut work = vec![p.entry.clone()];
    while let Some(k) = work.pop() {
        let Some(m) = p.methods.get(&k) else { continue };
        let mut look = Look { p, method: &k, prints: false, calls: Vec::new() };
        look.stmts(m.body.as_deref().unwrap_or_default(), runs[&k]);
        if look.prints {
            return true;
        }
        for (to, times) in look.calls {
            let known = runs.entry(to.clone()).or_insert(0);
            if times > *known {
                *known = times;
                work.push(to);
            }
        }
    }
    false
}

struct Look<'a> {
    p: &'a Closed,
    method: &'a MethodKey,
    /// Something here prints many lines.
    prints: bool,
    /// What is called, and how often.
    calls: Vec<(MethodKey, u64)>,
}

impl Look<'_> {
    fn stmts(&mut self, body: &[Stmt], times: u64) {
        for s in body {
            self.stmt(s, times);
        }
    }

    fn stmt(&mut self, s: &Stmt, times: u64) {
        let inner = match &s.kind {
            StmtKind::Loop { cond, .. } => times * self.rounds(cond.as_ref()),
            StmtKind::Each { over, .. } => {
                self.expr(over, times);
                times * items(over)
            }
            _ => times,
        }
        .min(MANY);
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        for e in exprs {
            self.expr(e, if matches!(s.kind, StmtKind::Each { .. }) { times } else { inner });
        }
        for s in stmts {
            self.stmt(s, inner);
        }
    }

    fn expr(&mut self, e: &Expr, times: u64) {
        let mut inner = times;
        match &e.kind {
            ExprKind::Op(name, _) => {
                self.prints |= name.starts_with("out.") && times >= MANY;
                // What a function given to the library does, it does for each element.
                inner = (times * SOME).min(MANY);
            }
            ExprKind::Call { class, method, direct, .. } => {
                let owners = if *direct {
                    vec![class.clone()]
                } else {
                    self.p.targets(class, method).into_iter().map(|(_, o)| o).collect()
                };
                for o in owners {
                    let to = (o, method.clone());
                    // A method that calls itself does so again and again.
                    let times = if to == *self.method { (times * 10).min(MANY) } else { times };
                    self.calls.push((to, times));
                }
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty {
                    self.calls.push(((c.clone(), ctor.clone()), times));
                }
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        for x in exprs {
            let lambda = matches!(x.kind, ExprKind::Lambda { .. });
            self.expr(x, if lambda { inner } else { times });
        }
        for s in stmts {
            self.stmt(s, times);
        }
    }

    /// How often a loop with the condition runs: as often as its bound says, if that is a number.
    fn rounds(&self, cond: Option<&Expr>) -> u64 {
        let Some(cond) = cond else { return MANY };
        // `while (it.hasNext())`: as a loop over a collection.
        let ExprKind::Binary { l, r, .. } = &cond.kind else {
            return if matches!(cond.kind, ExprKind::Bool(_)) { MANY } else { SOME };
        };
        let number = |e: &Expr| match &e.kind {
            ExprKind::Int(n) => Some(n.unsigned_abs()),
            ExprKind::Static { class, name } => {
                let s = self.p.statics.iter().find(|s| s.class == *class && s.name == *name && s.is_final)?;
                match s.init.as_ref()?.kind {
                    ExprKind::Int(n) => Some(n.unsigned_abs()),
                    _ => None,
                }
            }
            _ => None,
        };
        // Counting down to a number says nothing of where it began.
        match number(r).or_else(|| number(l)) {
            Some(n) if n > 1 => n.min(MANY),
            _ => MANY,
        }
    }
}

/// How many elements a loop walks, as far as that can be seen.
fn items(over: &Expr) -> u64 {
    match &over.kind {
        ExprKind::Items(items) => items.len() as u64,
        ExprKind::Op(name, _) if name == "enum.values" => 10,
        _ => SOME,
    }
}
