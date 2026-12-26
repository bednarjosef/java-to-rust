//! `int j = i - 1; while (j >= 0 && a[j] > x) { a[j + 1] = a[j]; j--; } a[j + 1] = x;` moves things
//! up by one until `j` is -1. Counted from one further, nothing is below 0, and the place that is
//! free has a name of its own: `let mut j = i; while j > 0 && a[j - 1] > x { a[j] = a[j - 1]; .. }`.

use crate::early::uses;
use crate::ir::*;

pub fn shifted(body: &mut [Stmt]) {
    for at in 0..body.len() {
        let (before, after) = body.split_at_mut(at + 1);
        if let StmtKind::Let { name, init: Some(init), .. } = &mut before[at].kind
            && let ExprKind::Binary { op: BinOp::Sub, l, r } = &mut init.kind
            && matches!(r.kind, ExprKind::Int(1))
            && init.ty == Type::I32
            && fits(after, name)
        {
            let start = (**l).clone();
            *init = start;
            let name = name.clone();
            for s in &mut *after {
                rewrite_stmt(s, &mut |e| shift(e, &name));
            }
            for s in after {
                rewrite_stmt(s, &mut |e| {
                    if is(e, NEXT) {
                        e.kind = ExprKind::Local(name.clone());
                    }
                });
            }
        }
        own_bodies(&mut body[at], &mut |b| shifted(b));
        inner_bodies(&mut body[at], &mut |b| shifted(b));
    }
}

fn is(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// Whether all that the statements do with the variable is to compare it, to find elements by it or
/// by the next number, and to count it down, and a loop stops for something else than where it is.
fn fits(body: &[Stmt], name: &str) -> bool {
    let (mut known, mut counted, mut next, mut ends) = (0, 0, 0, false);
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Binary { op, l, r } if is(l, name) => {
                let one = matches!(r.kind, ExprKind::Int(1));
                next += usize::from(*op == BinOp::Add && one);
                known += usize::from(*op == BinOp::Add && one || compares(*op) && !mentions(r, name));
            }
            ExprKind::Index { index, .. } => known += usize::from(is(index, name)),
            _ => {}
        },
        &mut |s| {
            // As a statement: nothing asks for the value.
            if let StmtKind::Expr(Expr {
                kind: ExprKind::Update { target, op: BinOp::Sub, value, .. }, ..
            }) = &s.kind
                && is(target, name)
                && matches!(value.kind, ExprKind::Int(1))
            {
                counted += 1;
            }
            if let StmtKind::Loop { cond: Some(c), body, after: false, .. } = &s.kind
                && mentions(c, name)
            {
                let stops = |s: &Stmt| {
                    matches!(&s.kind, StmtKind::If { t, .. }
                        if matches!(t[..], [Stmt { kind: StmtKind::Break(None), .. }]))
                };
                ends |=
                    matches!(c.kind, ExprKind::Logic { and: true, .. }) || body.first().is_some_and(stops);
            }
        },
    );
    ends && next > 0 && known + counted == uses(body, name)
}

fn mentions(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= is(e, name), &mut |_| {});
    found
}

fn compares(op: BinOp) -> bool {
    matches!(op, BinOp::Ge | BinOp::Lt)
}

/// The variable where it is one further already.
const NEXT: &str = "(next)";

/// The expression with the variable one further.
fn shift(e: &mut Expr, name: &str) {
    match &mut e.kind {
        ExprKind::Binary { op: BinOp::Add, l, .. } if is(l, name) => {
            e.kind = ExprKind::Local(NEXT.to_string());
        }
        // `j >= 0` is `j + 1 > 0`.
        ExprKind::Binary { op, l, .. } if is(l, name) && compares(*op) => {
            *op = if *op == BinOp::Ge { BinOp::Gt } else { BinOp::Le };
        }
        ExprKind::Index { index, .. } if is(index, name) => {
            let line = index.line;
            let one = Expr { id: 0, ty: Type::I32, line, kind: ExprKind::Int(1) };
            let kind = ExprKind::Binary { op: BinOp::Sub, l: index.clone(), r: Box::new(one) };
            **index = Expr { id: 0, ty: Type::I32, line, kind };
        }
        _ => {}
    }
}
