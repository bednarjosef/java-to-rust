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

use super::tries::arm;
use super::{Gen, snake};
use crate::ir::*;

/// One of the tests of a sign: which of `Less`, `Equal` and `Greater` it holds for.
type Holds = [bool; 3];

impl Gen<'_> {
    /// `let c = compare(a, b);`, where all that follows only looks whether `c` is less than, more
    /// than or the same as zero.
    pub fn sign(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> Option<(String, usize)> {
        let StmtKind::Let { name, init: Some(init), .. } = &s.kind else { return None };
        if !crate::early::compares(init) || self.assigned(name) {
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
    pub fn sign_test(&self, op: BinOp, l: &Expr, r: &Expr) -> Option<String> {
        let (ExprKind::Local(n), ExprKind::Int(0)) = (&l.kind, &r.kind) else { return None };
        let rust = self.signs.get(n)?;
        let ask = match op {
            BinOp::Lt => "is_lt",
            BinOp::Le => "is_le",
            BinOp::Gt => "is_gt",
            BinOp::Ge => "is_ge",
            BinOp::Eq => "is_eq",
            BinOp::Ne => "is_ne",
            _ => return None,
        };
        Some(format!("{rust}.{ask}()"))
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
