//! Variables that get another value and are something else from then on: `text = text.trim();` is
//! `let text = text.trim();`. What the first value was asks nothing of the second then: it can be a
//! loan where the other is a text of its own, or a list that others change where the other is a copy.

use crate::infer::pure;
use crate::ir::*;
use crate::tidy::not;
use hashbrown::HashSet;
use std::collections::BTreeSet;

/// Gives such values variables of their own. `params`: the names that the list of statements
/// starts with.
pub fn again(params: &[Param], body: &mut Vec<Stmt>) {
    let mut shared = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(body, &mut |e| _ = named(e).is_some_and(|n| shared.insert(n.clone())), &mut |_| {});
            }
        },
        &mut |_| {},
    );
    in_list(params.iter().map(|p| (p.name.clone(), p.ty.clone())).collect(), body, &shared);
    reading(body, &shared);
}

/// `while ((line = next()) != null) { .. }` gives the variable a value in each round, and nothing
/// but the round looks at it: the variable is the round's own.
fn reading(body: &mut Vec<Stmt>, shared: &HashSet<String>) {
    let mut at = 0;
    while at < body.len() {
        if let Some((declared, name)) = round(body, at)
            && !shared.contains(&name)
        {
            let StmtKind::Let { ty, .. } = body.remove(declared).kind else { unreachable!("a declaration") };
            at -= 1;
            let line = body[at].line;
            let StmtKind::Loop { cond, body, .. } = &mut body[at].kind else { unreachable!("a loop") };
            let mut test = cond.take().expect("a test");
            let step = std::mem::replace(first(&mut test).expect("a step"), local(&name, &ty, line));
            let ExprKind::Assign { value, .. } = step.kind else { unreachable!("a step") };
            let mut start = vec![Stmt { line, kind: StmtKind::Let { name, ty, init: Some(*value) } }];
            let mut tests = vec![test];
            while let Some(test) = tests.pop() {
                if let ExprKind::Logic { and: true, l, r } = test.kind {
                    tests.extend([*r, *l]);
                    continue;
                }
                let end = Stmt { line, kind: StmtKind::Break(None) };
                start.push(Stmt { line, kind: StmtKind::If { c: not(&test), t: vec![end], e: Vec::new() } });
            }
            body.splice(..0, start);
        }
        own_bodies(&mut body[at], &mut |b| reading(b, shared));
        inner_bodies(&mut body[at], &mut |b| reading(b, shared));
        at += 1;
    }
}

fn local(name: &str, ty: &Type, line: u32) -> Expr {
    Expr { id: 0, ty: ty.clone(), line, kind: ExprKind::Local(name.to_string()) }
}

/// The declaration of the variable that the test of the loop at `at` gives a value before it does
/// anything else, if only the loop uses it.
fn round(body: &mut [Stmt], at: usize) -> Option<(usize, String)> {
    let StmtKind::Loop { cond: Some(cond), update, after: false, .. } = &mut body[at].kind else {
        return None;
    };
    let ExprKind::Assign { target, value } = &first(cond)?.kind else { return None };
    let name = named(target)?.clone();
    // `while (x.next instanceof Item next)` asks what the value is before the variable has it.
    let mut again = value.ty != target.ty;
    walk_expr(value, &mut |e| again |= named(e) == Some(&name), &mut |_| {});
    if again || update.iter().any(|s| reads(s, &name)) {
        return None;
    }
    let declares = |s: &Stmt| matches!(&s.kind, StmtKind::Let { name: n, init, .. } if *n == name && init.as_ref().is_none_or(pure));
    let declared = body[..at].iter().position(declares)?;
    let mut others = body[declared + 1..].iter().enumerate().filter(|(i, _)| declared + 1 + i != at);
    (!others.any(|(_, s)| reads(s, &name))).then_some((declared, name))
}

/// The step that working out the expression begins with.
fn first(e: &mut Expr) -> Option<&mut Expr> {
    if matches!(&e.kind, ExprKind::Assign { target, .. } if named(target).is_some()) {
        return Some(e);
    }
    match &mut e.kind {
        ExprKind::Logic { l, .. } | ExprKind::Binary { l, .. } => first(l),
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) | ExprKind::Is { e, .. } => first(e),
        ExprKind::Op(_, args) => first(args.first_mut()?),
        ExprKind::Call { recv: Some(recv), .. } => first(recv),
        _ => None,
    }
}

fn named(e: &Expr) -> Option<&String> {
    if let ExprKind::Local(n) = &e.kind { Some(n) } else { None }
}

/// `own`: the variables that are there where the list starts, and only for as long as it goes on.
fn in_list(mut own: Vec<(String, Type)>, body: &mut [Stmt], shared: &HashSet<String>) {
    for i in 0..body.len() {
        own_bodies(&mut body[i], &mut |b| in_list(Vec::new(), b, shared));
        inner_bodies(&mut body[i], &mut |b| in_list(Vec::new(), b, shared));
        if let StmtKind::Let { name, ty, init: Some(_) } = &body[i].kind {
            own.push((name.clone(), ty.clone()));
            continue;
        }
        let Some((name, value)) = given(&body[i]) else { continue };
        let Some(at) = own.iter().position(|(n, _)| n == name && !shared.contains(n)) else { continue };
        // `name = name + "!"` puts more behind what is there.
        let mut more = match &value.kind {
            ExprKind::Binary { l, .. } => named(l) == Some(name),
            ExprKind::Concat(parts) => parts.first().and_then(named) == Some(name),
            _ => false,
        };
        // `x = x++ + x++`
        let mut changes = |e: &Expr| match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                more |= named(target) == Some(name);
            }
            _ => {}
        };
        walk_expr(value, &mut changes, &mut |_| {});
        if more || !body[i + 1..].iter().any(|s| reads(s, name)) {
            continue;
        }
        let (old, ty) = own[at].clone();
        let new = after(&old);
        let mut value = value.clone();
        // The value is of the variable's type, as it was put there.
        if value.ty == Type::Null {
            value.ty = ty.clone();
        }
        body[i].kind = StmtKind::Let { name: new.clone(), ty: ty.clone(), init: Some(value) };
        rewrite_stmts_in(&mut body[i + 1..], &old, &new);
        own[at] = (new, ty);
    }
}

/// `name = value;`
fn given(s: &Stmt) -> Option<(&String, &Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    Some((named(target)?, value))
}

fn reads(s: &Stmt, name: &str) -> bool {
    crate::still::mentions(std::slice::from_ref(s), name)
}

fn rewrite_stmts_in(body: &mut [Stmt], old: &str, new: &str) {
    for s in body {
        rewrite_stmt(s, &mut |e| {
            if let ExprKind::Local(n) = &mut e.kind
                && n == old
            {
                *n = new.to_string();
            }
        });
    }
}

/// What the variable is called from then on, in Core: Rust has the same name for both.
fn after(name: &str) -> String {
    if name.contains('#') { format!("{name}'") } else { format!("{name}#'") }
}

/// A name as [`after`] gives it that is not among those.
pub fn free_after(name: &str, taken: &BTreeSet<String>) -> String {
    let first = after(name);
    let mut others = (2..).map(|k| format!("{first}{k}"));
    if taken.contains(&first) { others.find(|n| !taken.contains(n)).expect("one is free") } else { first }
}

/// The variable whose name one takes over.
pub fn before(name: &str) -> Option<&str> {
    let before = name.trim_end_matches(|c: char| c.is_ascii_digit()).strip_suffix('\'')?;
    Some(before.strip_suffix('#').unwrap_or(before))
}
