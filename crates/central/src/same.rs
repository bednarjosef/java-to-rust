//! What a function gives that is the same each time: `load()` that ends with `return true`. Whoever
//! calls it knows that by itself, so that the function need not give anything.

use crate::dissolve::{Targets, each_expr, each_list, groups, is_const, is_fixed, same_const};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// Puts what the functions always give where the statements that call them take it, if all of their
/// calls stand where a statement can go before that.
pub fn same(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let mut known: HashMap<MethodKey, Expr> = HashMap::new();
    for g in groups(p, &targets) {
        if let Some(value) = always(p, &g) {
            known.extend(g.into_iter().map(|k| (k, value.clone())));
        }
    }
    if known.is_empty() {
        return false;
    }
    // The calls, and those that a statement begins with.
    let mut calls: HashMap<ExprId, bool> = HashMap::new();
    let given = |e: &Expr| targets.all(e).iter().any(|k| known.contains_key(k));
    each_expr(p, &mut |e| {
        if given(e) {
            calls.insert(e.id, false);
        }
    });
    let mut taken = false;
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Expr(e) = &s.kind {
                calls.entry(e.id).and_modify(|c| *c = true);
            }
            if let Some(e) = first(s) {
                calls.entry(e.id).and_modify(|c| (*c, taken) = (true, true));
            }
        });
    }
    if !taken {
        return false;
    }
    let mut open: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| {
        if calls.get(&e.id) == Some(&false) {
            open.extend(targets.of(e));
        }
    });
    let value = |e: &Expr| {
        let to = targets.of(e);
        let value = to.iter().find_map(|k| known.get(k));
        value.filter(|_| !to.iter().any(|k| open.contains(k))).cloned()
    };
    let mut any = false;
    let mut apart = |list: &mut Vec<Stmt>| {
        let mut out = Vec::with_capacity(list.len());
        for mut s in std::mem::take(list) {
            if let Some(e) = first_mut(&mut s)
                && let Some(value) = value(e)
            {
                let line = e.line;
                let call = std::mem::replace(e, Expr { id: 0, line, ..value });
                out.push(Stmt { line, kind: StmtKind::Expr(call) });
                any = true;
            }
            out.push(s);
        }
        *list = out;
    };
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| match &mut e.kind {
            ExprKind::Lambda { body, .. } => each_list(body, &mut apart),
            ExprKind::Match { arms, .. } => arms.iter_mut().for_each(|a| each_list(&mut a.body, &mut apart)),
            _ => {}
        });
        each_list(body, &mut apart);
    }
    any
}

/// The one value that all of the methods give, which calls cannot tell apart.
fn always(p: &Closed, group: &std::collections::BTreeSet<MethodKey>) -> Option<Expr> {
    let mut value: Option<&Expr> = None;
    for k in group {
        let m = &p.methods[k];
        let body = m.body.as_deref()?;
        if m.kind == MethodKind::Ctor || m.ret == Type::Void || is_fixed(p, k) {
            return None;
        }
        let (mut same, mut functions) = (true, false);
        walk(body, &mut |e| functions |= matches!(e.kind, ExprKind::Lambda { .. }), &mut |s| {
            if let StmtKind::Return(e) = &s.kind {
                same &= e.as_ref().is_some_and(|e| is_const(e) && value.is_none_or(|v| same_const(v, e)));
                value = value.or(e.as_ref());
            }
        });
        if !same || functions {
            return None;
        }
    }
    value.cloned()
}

/// What a statement works out before anything else.
fn first(s: &Stmt) -> Option<&Expr> {
    match &s.kind {
        StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => Some(e),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            matches!(target.kind, ExprKind::Local(_) | ExprKind::Static { .. }).then_some(value)
        }
        StmtKind::If { c, .. } => match &c.kind {
            ExprKind::Unary { op: UnOp::Not, e } => Some(e),
            _ => Some(c),
        },
        _ => None,
    }
}

fn first_mut(s: &mut Stmt) -> Option<&mut Expr> {
    match &mut s.kind {
        StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => Some(e),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            matches!(target.kind, ExprKind::Local(_) | ExprKind::Static { .. }).then_some(value)
        }
        StmtKind::If { c, .. } => {
            if !matches!(c.kind, ExprKind::Unary { op: UnOp::Not, .. }) {
                return Some(c);
            }
            let ExprKind::Unary { e, .. } = &mut c.kind else { unreachable!() };
            Some(e)
        }
        _ => None,
    }
}
