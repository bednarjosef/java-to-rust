//! A name for what a comparison found is one for an `Ordering`, not for a number:
//!
//! ```text
//! match key.cmp(&node.key) {
//!     Ordering::Less => node = node.left,
//!     Ordering::Greater => node = node.right,
//!     Ordering::Equal => return node.value,
//! }
//! ```

use super::body::{Known, Tail};

use super::orders;
use super::tries::arm;
use super::{Gen, snake};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashMap;
use std::collections::BTreeSet;

/// One of the tests of a sign: which of `Less`, `Equal` and `Greater` it holds for.
type Holds = [bool; 3];

impl Gen<'_> {
    /// `let c = compare(a, b);`, where all that follows only looks whether `c` is less than, more
    /// than or the same as zero.
    pub fn sign(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> Option<(String, usize)> {
        let StmtKind::Let { name, init: Some(init), .. } = &s.kind else { return None };
        let compares =
            crate::early::compares(init) || called(self.p, init).is_some_and(|k| self.f.orders.contains(&k));
        if !compares || self.assigned(name) {
            return None;
        }
        let (mut all, mut tests) = (0, 0);
        walk(
            rest,
            &mut |e| {
                all += usize::from(matches!(&e.kind, ExprKind::Local(n) if n == name));
                tests += usize::from(test(e, name).is_some());
            },
            &mut |_| {},
        );
        if all != tests || tests == 0 {
            return None;
        }
        let mut arms: Vec<(Holds, &[Stmt])> = Vec::new();
        let (mut other, mut used): (&[Stmt], usize) = (&rest[..1], 1);
        while let [Stmt { kind: StmtKind::If { c, t, e }, .. }] = other
            && let Some(holds) = test(c, name)
        {
            arms.push((holds, t));
            other = e;
            // What follows a test that leaves is for the other orders.
            if e.is_empty() && super::body::diverges(t) && arms.len() < tests && used < rest.len() {
                other = &rest[used..=used];
                used += 1;
            }
        }
        if arms.len() == tests {
            let tail = if rest.len() == used { tail } else { &Tail::None };
            return Some((self.by_order(init, &arms, other, tail), used));
        }
        let code = self.ordering(init);
        let rust = self.free_name(&snake(name.split('#').next().unwrap_or(name)));
        self.names_used.insert(rust.clone());
        self.signs.insert(name.clone(), rust.clone());
        Some((format!("let {rust} = {};", code.0), 0))
    }

    /// The `match` for tests of a sign one after the other.
    fn by_order(&mut self, init: &Expr, arms: &[(Holds, &[Stmt])], other: &[Stmt], tail: &Tail) -> String {
        let subject = self.ordering(init).0;
        let mut code = format!("match {subject} {{\n");
        let mut left = [true; 3];
        for (holds, body) in arms.iter().copied().chain([([true; 3], other)]) {
            let here: Vec<&str> = ["Less", "Equal", "Greater"]
                .iter()
                .enumerate()
                .filter(|(i, _)| holds[*i] && std::mem::take(&mut left[*i]))
                .map(|(_, name)| *name)
                .collect();
            if here.is_empty() {
                continue;
            }
            let pattern: Vec<String> = here.iter().map(|n| format!("Ordering::{n}")).collect();
            let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
            let body = self.block(body, tail);
            self.leave(known);
            code.push_str(&arm(&pattern.join(" | "), &body));
        }
        code + "}"
    }

    /// The test `l op r` of what a comparison found, where that has a name.
    pub fn sign_test(&mut self, op: BinOp, l: &Expr, r: &Expr) -> Option<String> {
        if !matches!(r.kind, ExprKind::Int(0)) {
            return None;
        }
        let ask = asks_sign(op)?;
        let order = match &l.kind {
            ExprKind::Local(n) => self.signs.get(n)?.clone(),
            _ if called(self.p, l).is_some_and(|k| self.f.orders.contains(&k)) => {
                let order = self.ordering(l);
                super::expr::tight(&order.0, order.1, super::ATOM)
            }
            _ => return None,
        };
        Some(format!("{order}.{ask}()"))
    }
}

/// The question about an `Ordering` that a number is asked by comparing it with 0.
pub fn asks_sign(op: BinOp) -> Option<&'static str> {
    Some(match op {
        BinOp::Lt => "is_lt",
        BinOp::Le => "is_le",
        BinOp::Gt => "is_gt",
        BinOp::Ge => "is_ge",
        BinOp::Eq => "is_eq",
        BinOp::Ne => "is_ne",
        _ => return None,
    })
}

/// The method that a call can only mean.
pub fn called(p: &Closed, e: &Expr) -> Option<MethodKey> {
    let ExprKind::Call { class, method, direct, .. } = &e.kind else { return None };
    let owner = match p.targets(class, method).as_slice() {
        _ if *direct => p.implementation(class, method)?,
        [(_, owner)] => owner.clone(),
        _ => return None,
    };
    Some((owner, method.clone()))
}

/// The methods that say how two things compare, by a number of which mostly its sign is asked: they give
/// an `Ordering`.
pub fn orderly(p: &Closed) -> BTreeSet<MethodKey> {
    let mut out: BTreeSet<MethodKey> = BTreeSet::new();
    for (k, m) in &p.methods {
        let alone = m.kind == MethodKind::Static
            || m.kind == MethodKind::Instance
                && !p.classes.keys().any(|c| {
                    *c != k.0
                        && (p.extends(c, &k.0) || p.extends(&k.0, c))
                        && (p.declared.contains(&(c.clone(), k.1.clone()))
                            || p.methods.contains_key(&(c.clone(), k.1.clone())))
                });
        if alone && m.ret == Type::I32 && k.1 != "hashCode/0" && *k != p.entry {
            out.insert(k.clone());
        }
    }
    loop {
        let before = out.len();
        let some: Vec<MethodKey> = out
            .iter()
            .filter(|k| !gives_order(p, &out, p.methods[*k].body.as_deref().unwrap_or_default()))
            .cloned()
            .collect();
        some.iter().for_each(|k| _ = out.remove(k));
        if out.is_empty() {
            return out;
        }
        let mut uses: HashMap<MethodKey, i32> = HashMap::new();
        for (k, m) in &p.methods {
            let mut asked = BTreeSet::new();
            let mut all: Vec<(ExprId, MethodKey)> = Vec::new();
            let body = m.body.as_deref().unwrap_or_default();
            let order = k.1 == "compareTo/1" || out.contains(k);
            signs_asked(body, order, &mut asked);
            walk(
                body,
                &mut |e| {
                    if let Some(k) = called(p, e).filter(|k| out.contains(k)) {
                        all.push((e.id, k));
                    }
                },
                &mut |_| {},
            );
            for (id, k) in all {
                *uses.entry(k).or_default() += if asked.contains(&id) { 1 } else { -1 };
            }
        }
        // What sorts the objects asks for their natural order without a call.
        out.retain(|k| uses.get(k).map_or(k.1 == "compareTo/1", |n| *n > 0));
        for s in p.statics.iter().filter_map(|s| s.init.as_ref()) {
            walk_expr(s, &mut |e| _ = called(p, e).map(|k| out.remove(&k)), &mut |_| {});
        }
        if out.len() == before {
            return out;
        }
    }
}

/// Whether all that the body returns is how two things compare.
fn gives_order(p: &Closed, orders: &BTreeSet<MethodKey>, body: &[Stmt]) -> bool {
    /// Whether it is, and whether more than a literal says so.
    fn says(p: &Closed, orders: &BTreeSet<MethodKey>, e: &Expr) -> Option<bool> {
        let both = |a: &Expr, b: &Expr| Some(says(p, orders, a)? | says(p, orders, b)?);
        match &e.kind {
            ExprKind::Int(-1..=1) => Some(false),
            ExprKind::Op(name, _) if name == "compare" => Some(true),
            ExprKind::Op(name, args) if name == orders::THEN => both(&args[0], &args[1]),
            ExprKind::Op(name, args) if name == "call" => {
                matches!(&args[0].kind, ExprKind::Op(by, _) if by.starts_with("cmp.")).then_some(true)
            }
            ExprKind::Call { method, .. } => {
                (method == "compareTo/1" || called(p, e).is_some_and(|k| orders.contains(&k))).then_some(true)
            }
            ExprKind::Unary { op: UnOp::Neg, e } => says(p, orders, e),
            ExprKind::Cond { t, e, .. } => both(t, e),
            _ => None,
        }
    }
    if let Some(e) = orders::compared(body) {
        return says(p, orders, &e) == Some(true);
    }
    let (mut all, mut some) = (true, false);
    for e in returns(body) {
        match says(p, orders, e) {
            Some(more) => some |= more,
            None => all = false,
        }
    }
    all && some
}

/// What the method itself returns, and not a function in it.
fn returns(body: &[Stmt]) -> Vec<&Expr> {
    let mut out = Vec::new();
    let mut stmts: Vec<&Stmt> = body.iter().collect();
    let mut exprs: Vec<&Expr> = Vec::new();
    loop {
        if let Some(s) = stmts.pop() {
            if let StmtKind::Return(Some(e)) = &s.kind {
                out.push(e);
            }
            stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        } else if let Some(e) = exprs.pop() {
            if !matches!(e.kind, ExprKind::Lambda { .. }) {
                children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
            }
        } else {
            return out;
        }
    }
}

/// The calls of which only the sign of what they give is asked.
fn signs_asked(body: &[Stmt], order: bool, out: &mut BTreeSet<ExprId>) {
    fn of(e: &Expr, out: &mut BTreeSet<ExprId>) {
        match &e.kind {
            ExprKind::Call { .. } => _ = out.insert(e.id),
            ExprKind::Op(name, args) if name == orders::THEN => args.iter().for_each(|a| of(a, out)),
            ExprKind::Unary { op: UnOp::Neg, e } => of(e, out),
            ExprKind::Cond { t, e, .. } => {
                of(t, out);
                of(e, out);
            }
            _ => {}
        }
    }
    if order {
        returns(body).into_iter().for_each(|e| of(e, out));
    }
    let mut lets: Vec<(&str, ExprId)> = Vec::new();
    let mut tests: Vec<&str> = Vec::new();
    let mut looks: Vec<&str> = Vec::new();
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Binary { op, l, r }
                if matches!(r.kind, ExprKind::Int(0))
                    && matches!(
                        op,
                        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne
                    ) =>
            {
                match &l.kind {
                    ExprKind::Local(n) => tests.push(n),
                    ExprKind::Call { .. } => _ = out.insert(l.id),
                    _ => {}
                }
            }
            ExprKind::Lambda { body, .. } => returns(body).into_iter().for_each(|e| of(e, out)),
            ExprKind::Local(n) => looks.push(n),
            _ => {}
        },
        &mut |s| {
            if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
                && matches!(e.kind, ExprKind::Call { .. })
            {
                lets.push((name, e.id));
            }
        },
    );
    for (name, id) in lets {
        let count = |list: &[&str]| list.iter().filter(|n| **n == name).count();
        if count(&tests) == count(&looks) {
            out.insert(id);
        }
    }
}

/// Which orders the test `name < 0`, or another like it, holds for.
fn test(e: &Expr, name: &str) -> Option<Holds> {
    let ExprKind::Binary { op, l, r } = &e.kind else { return None };
    if !matches!(&l.kind, ExprKind::Local(n) if n == name) || !matches!(r.kind, ExprKind::Int(0)) {
        return None;
    }
    Some(match op {
        BinOp::Lt => [true, false, false],
        BinOp::Le => [true, true, false],
        BinOp::Gt => [false, false, true],
        BinOp::Ge => [false, true, true],
        BinOp::Eq => [false, true, false],
        BinOp::Ne => [true, false, true],
        _ => return None,
    })
}
