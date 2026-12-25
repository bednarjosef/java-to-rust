//! How a function ends: `if c { return a; } return b;` is `if c { a } else { b }`, and where `a` or
//! `b` is `true` or `false`, one test. Only short answers go together: a test that keeps the rest of
//! the function from running stays in front of it.

use crate::ir::*;
use crate::tidy::opposite;

/// The number of expressions that an answer may have to go beside another one.
const SHORT: usize = 24;
/// The same for all of a test that becomes one.
const TEST: usize = 28;

pub fn endings(body: &mut Vec<Stmt>, ret: &Type) {
    unnamed(body);
    while let [.., first, last] = &mut body[..]
        && let StmtKind::If { c, t, e } = &mut first.kind
        && answers(std::slice::from_ref(last))
        && !finds(c)
    {
        if let (Type::Bool, [Stmt { kind: StmtKind::Return(Some(a)), .. }], []) = (ret, &t[..], &e[..])
            && let StmtKind::Return(Some(b)) = &mut last.kind
            && let Some(kind) = test(c, a, b)
        {
            let all = Expr { id: 0, ty: Type::Bool, line: c.line, kind };
            if size(&all) > TEST {
                return;
            }
            *b = all;
            let at = body.len() - 2;
            body.remove(at);
            continue;
        }
        if !answers(t) || !open(e) {
            return;
        }
        let last = body.pop().expect("there are two");
        let Some(Stmt { kind: StmtKind::If { e, .. }, .. }) = body.last_mut() else { unreachable!() };
        close(e, last);
    }
}

/// `let x = f(); return x;` returns `f()`.
fn unnamed(body: &mut Vec<Stmt>) {
    if let [.., Stmt { kind: StmtKind::Let { name, ty, init: Some(init) }, .. }, last] = &mut body[..]
        && let StmtKind::Return(Some(e)) = &mut last.kind
        && matches!(&e.kind, ExprKind::Local(n) if n == name)
        && *ty == init.ty
        && e.ty == init.ty
    {
        std::mem::swap(e, init);
        body.remove(body.len() - 2);
    }
    if let Some(last) = body.last_mut() {
        inner_bodies(last, &mut |b| unnamed(b));
        own_bodies(last, &mut |b| unnamed(b));
    }
}

/// Whether all that the statements do is to give one of a few short answers.
fn answers(body: &[Stmt]) -> bool {
    match body {
        [Stmt { kind: StmtKind::Return(Some(e)), .. }] => size(e) <= SHORT && !blocks(e),
        [Stmt { kind: StmtKind::If { c, t, e }, .. }] => !finds(c) && answers(t) && answers(e),
        _ => false,
    }
}

/// Whether what follows an `if` can be its last branch.
fn open(e: &[Stmt]) -> bool {
    match e {
        [] => true,
        [Stmt { kind: StmtKind::If { c, t, e }, .. }] => !finds(c) && answers(t) && open(e),
        _ => false,
    }
}

fn close(e: &mut Vec<Stmt>, last: Stmt) {
    match &mut e[..] {
        [Stmt { kind: StmtKind::If { e, .. }, .. }] => close(e, last),
        _ => e.push(last),
    }
}

/// The one test for `if c { return a; } return b;`, where one of the two is known.
fn test(c: &Expr, a: &Expr, b: &Expr) -> Option<ExprKind> {
    let logic =
        |and: bool, l: Expr, r: &Expr| ExprKind::Logic { and, l: Box::new(l), r: Box::new(r.clone()) };
    Some(match (&a.kind, &b.kind) {
        (ExprKind::Bool(a), ExprKind::Bool(b)) if a == b => return None,
        (ExprKind::Bool(true), ExprKind::Bool(_)) => c.kind.clone(),
        (ExprKind::Bool(false), ExprKind::Bool(_)) => opposite(c).kind,
        (ExprKind::Bool(true), _) => logic(false, c.clone(), b),
        (ExprKind::Bool(false), _) => logic(true, opposite(c), b),
        (_, ExprKind::Bool(false)) => logic(true, c.clone(), a),
        (_, ExprKind::Bool(true)) => logic(false, opposite(c), a),
        _ => return None,
    })
}

/// Whether a test finds something that the rest can then use: whether a value is there, or of
/// which class it is.
fn finds(c: &Expr) -> bool {
    let mut found = false;
    let here = &mut |e: &Expr| {
        found |= matches!(e.kind, ExprKind::Null | ExprKind::Is { .. } | ExprKind::Assign { .. })
    };
    walk_expr(c, here, &mut |_| {});
    found
}

fn blocks(e: &Expr) -> bool {
    let mut found = false;
    let here = &mut |e: &Expr| found |= matches!(e.kind, ExprKind::Lambda { .. } | ExprKind::Match { .. });
    walk_expr(e, here, &mut |_| {});
    found
}

fn size(e: &Expr) -> usize {
    let mut n = 0;
    walk_expr(e, &mut |_| n += 1, &mut |_| {});
    n
}
