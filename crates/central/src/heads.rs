//! What a loop asks for before it begins and again at its end, it asks for at its head:
//! `int c = in.read(); while (c >= 0) { ..; c = in.read(); }` is `while ((c = in.read()) >= 0) { .. }`.
//! Where the last one is still asked for after the loop, all stays as it is.

use crate::infer::pure;
use crate::ir::*;

pub fn improve(p: &mut Program) {
    for m in p.classes.iter_mut().flat_map(|c| &mut c.methods) {
        if let Some(body) = &mut m.body {
            list(body);
        }
    }
}

fn list(body: &mut [Stmt]) {
    for s in body.iter_mut() {
        own_bodies(s, &mut |b| list(b));
        inner_bodies(s, &mut |b| list(b));
    }
    for at in 1..body.len() {
        let mut first = at - 1;
        // What only gives something its first value may stand between them.
        while first > 0 && matches!(&body[first].kind, StmtKind::Let { init: Some(e), .. } if written(e)) {
            first -= 1;
        }
        if let StmtKind::Let { name, .. } = &body[first].kind
            && body[at + 1..].iter().all(|s| !mentions(s, name))
        {
            let (before, after) = body.split_at_mut(first + 1);
            join(&mut before[first], &mut after[at - first - 1]);
        }
    }
}

fn mentions(s: &Stmt, name: &str) -> bool {
    let mut found = false;
    walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// `first` gives a variable what the loop gives it at the end of each turn, and the loop's test looks at
/// it first: then the test does it.
fn join(first: &mut Stmt, turns: &mut Stmt) {
    let StmtKind::Loop { label, cond: Some(cond), update, body, after: false } = &mut turns.kind else {
        return;
    };
    let StmtKind::Let { name, init, .. } = &mut first.kind else { return };
    let Some(value) = init else { return };
    let last = if update.is_empty() { body.last() } else { update.first().filter(|_| update.len() == 1) };
    let again = last.is_some_and(|s| {
        let StmtKind::Expr(e) = &s.kind else { return false };
        assigned(e).is_some_and(|(n, v)| n == *name && like(v, value))
    });
    if !again || pure(value) || update.is_empty() && continues(body, label.as_deref(), true) {
        return;
    }
    let looked = seen_first(cond).filter(|e| matches!(&e.kind, ExprKind::Local(n) if n == name));
    let Some(looked) = looked else { return };
    let Some(value) = init.take() else { return };
    if update.is_empty() {
        body.pop();
    } else {
        update.clear();
    }
    let target = ExprKind::Local(name.clone());
    let target = Expr { id: 0, ty: looked.ty.clone(), line: looked.line, kind: target };
    looked.kind = ExprKind::Assign { target: Box::new(target), value: Box::new(value) };
}

/// `c = in.read()`, for a local.
fn assigned(e: &Expr) -> Option<(&str, &Expr)> {
    let ExprKind::Assign { target, value } = &e.kind else { return None };
    let ExprKind::Local(name) = &target.kind else { return None };
    Some((name, value))
}

/// What of the test is worked out first.
fn seen_first(e: &mut Expr) -> Option<&mut Expr> {
    if matches!(e.kind, ExprKind::Local(_)) {
        return Some(e);
    }
    match &mut e.kind {
        ExprKind::Binary { l, .. } | ExprKind::Logic { l, .. } => seen_first(l),
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) => seen_first(e),
        ExprKind::Op(_, args) => seen_first(args.first_mut()?),
        _ => None,
    }
}

/// Whether the value is written out: nobody sees when it is worked out.
fn written(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Char(_) => true,
        ExprKind::Str(_) | ExprKind::Null => true,
        ExprKind::Op(name, args) => {
            args.is_empty() && (name.ends_with(".new") || name.contains(".new_")) && !name.starts_with("rand")
        }
        ExprKind::Cast(e) => written(e),
        _ => false,
    }
}

/// Whether something in the loop's body goes on with its next turn.
fn continues(body: &[Stmt], label: Option<&str>, own: bool) -> bool {
    body.iter().any(|s| match &s.kind {
        StmtKind::Continue(None) => own,
        StmtKind::Continue(Some(to)) => Some(to.as_str()) == label,
        kind => {
            let own = own && !matches!(kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
            let mut found = false;
            let mut inner = |s: &Stmt| found |= continues(std::slice::from_ref(s), label, own);
            stmt_children(s, &mut |_| {}, &mut inner);
            found
        }
    })
}

/// Whether both say the same.
fn like(a: &Expr, b: &Expr) -> bool {
    let all = |a: &[Expr], b: &[Expr]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| like(a, b));
    match (&a.kind, &b.kind) {
        (
            ExprKind::Call { class: c, method: m, recv: r, args: a, direct: x, .. },
            ExprKind::Call { class: d, method: n, recv: s, args: b, direct: y, .. },
        ) => {
            let on = match (r, s) {
                (None, None) => true,
                (Some(r), Some(s)) => like(r, s),
                _ => false,
            };
            c == d && m == n && x == y && on && all(a, b)
        }
        (ExprKind::Op(m, a), ExprKind::Op(n, b)) => m == n && all(a, b),
        (ExprKind::Cast(x), ExprKind::Cast(y)) => a.ty == b.ty && like(x, y),
        (ExprKind::Str(x), ExprKind::Str(y)) => x == y,
        (ExprKind::Field { obj: x, name: m, class: c }, ExprKind::Field { obj: y, name: n, class: d }) => {
            m == n && c == d && like(x, y)
        }
        _ => crate::fill::same(a, b),
    }
}
