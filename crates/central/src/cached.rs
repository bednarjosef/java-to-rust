//! What a program makes when it is asked for first. With threads, the languages with classes test
//! twice whether it is there, and look at it by way of a variable. Said once, it is
//! `if cached == null { cached = load(); }`, and what the place holds after that is there.

use crate::dissolve::each_list;
use crate::generate::same_value;
use crate::infer::pure;
use crate::ir::*;

pub fn cached(body: &mut Vec<Stmt>) {
    each_list(body, &mut |list| {
        for i in 0..list.len() {
            once(&mut list[i..]);
        }
        for i in 0..list.len().saturating_sub(1) {
            by_place(list, i);
        }
    });
}

/// `if a { if a { .. } .. }`, also where a variable gets what it already has in between.
fn once(list: &mut [Stmt]) {
    let known = match list {
        [Stmt { kind: StmtKind::Let { name, init: Some(e), .. }, .. }, _, ..] if is_place(e) => {
            Some((name.clone(), e.clone()))
        }
        _ => None,
    };
    let at = usize::from(known.is_some());
    let Some(Stmt { kind: StmtKind::If { c, t, .. }, .. }) = list.get_mut(at) else { return };
    if !pure(c) {
        return;
    }
    // What counts is a block of its own: its first statement is the counter.
    if let [Stmt { kind: StmtKind::Block(inner), .. }] = &mut t[..]
        && !matches!(inner.last(), Some(Stmt { kind: StmtKind::Loop { .. }, .. }))
    {
        *t = std::mem::take(inner);
    }
    if let Some((name, place)) = known
        && asks(c, &name)
        && let Some(Stmt { kind: StmtKind::Expr(e), .. }) = t.first()
        && let ExprKind::Assign { target, value } = &e.kind
        && matches!(&target.kind, ExprKind::Local(n) if *n == name)
        && same_value(value, &place)
    {
        t.remove(0);
    }
    while let Some(Stmt { kind: StmtKind::If { c: again, t: inner, .. }, .. }) = t.first_mut()
        && same_test(c, again)
    {
        let inner = std::mem::take(inner);
        t.splice(..1, inner);
    }
}

/// `let c = S; if c == null { c = V; S = c; } ..` as `if S == null { S = V; } let c = S; ..`.
fn by_place(list: &mut [Stmt], i: usize) {
    let [first, second, rest @ ..] = &mut list[i..] else { return };
    let StmtKind::Let { name, init: Some(place), .. } = &first.kind else { return };
    let StmtKind::If { c, t, e } = &mut second.kind else { return };
    let ExprKind::Binary { op: BinOp::Eq, l, r } = &mut c.kind else { return };
    let (l, r) = if matches!(l.kind, ExprKind::Null) { (r, l) } else { (l, r) };
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    if !is_place(place) || !e.is_empty() || !is(l) || !matches!(r.kind, ExprKind::Null) {
        return;
    }
    let [before @ .., gets, gives] = &mut t[..] else { return };
    let (StmtKind::Expr(gets), StmtKind::Expr(gives)) = (&mut gets.kind, &mut gives.kind) else { return };
    let ExprKind::Assign { target: mine, value: made } = &mut gets.kind else { return };
    let ExprKind::Assign { target, value } = &mut gives.kind else { return };
    let named = |body: &[Stmt]| {
        let mut found = false;
        walk(body, &mut |e| found |= is(e), &mut |_| {});
        found
    };
    let made_so = Stmt { line: made.line, kind: StmtKind::Expr((**made).clone()) };
    if !is(mine)
        || !is(value)
        || !same_value(target, place)
        || named(before)
        || named(&[made_so])
        || crate::specialize::assigns(rest, name)
    {
        return;
    }
    **value = (**made).clone();
    **l = place.clone();
    let at = t.len() - 2;
    t.remove(at);
    list.swap(i, i + 1);
}

/// A place that is not the method's own.
fn is_place(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Static { .. } | ExprKind::Field { .. }) && pure(e)
}

/// Whether the test begins with whether the variable has anything.
fn asks(c: &Expr, name: &str) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    matches!(&c.kind, ExprKind::Binary { op: BinOp::Eq, l, r }
        if is(l) && matches!(r.kind, ExprKind::Null) || is(r) && matches!(l.kind, ExprKind::Null))
}

/// Whether two tests that change nothing are the same.
pub fn same_test(a: &Expr, b: &Expr) -> bool {
    let null = |e: &Expr| matches!(e.kind, ExprKind::Null);
    match (&a.kind, &b.kind) {
        (ExprKind::Unary { op: UnOp::Not, e: a }, ExprKind::Unary { op: UnOp::Not, e: b }) => same_test(a, b),
        (ExprKind::Binary { op: o, l: a, r: x }, ExprKind::Binary { op: p, l: b, r: y })
            if null(x) && null(y) =>
        {
            o == p && same_value(a, b)
        }
        _ => same_value(a, b),
    }
}
