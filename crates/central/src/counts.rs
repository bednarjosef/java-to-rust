//! Loops that count by hand become loops that count: `int i = 0; while (i < n) { ..; i++; }` is a
//! `for`, and so is a loop that counts with a variable of the function, `for (i = 0; ..; i++)`, if
//! nothing reads afterwards how far it got. Each such loop has a number of its own then.

use crate::fill::stays;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, assigns, rename};
use hashbrown::HashMap;
use std::collections::BTreeSet;

pub fn counts(p: &mut Closed) {
    for m in p.methods.values_mut() {
        if let Some(body) = &mut m.body {
            let mut names = crate::tidy::names(&m.params, body);
            list(body, &mut names, true);
        }
    }
}

/// `whole`: the statements are all that there is of a function, and nothing comes after them.
fn list(body: &mut Vec<Stmt>, names: &mut BTreeSet<String>, whole: bool) {
    let mut at = 0;
    while at < body.len() {
        at = stepped(body, at, whole, names);
        if let Some(turn) = turn(body, at, whole) {
            at = take_out(body, at, turn, names);
        }
        at += 1;
    }
    let mut at = 0;
    while at < body.len() {
        // A variable that only the loops had.
        let gone = matches!(&body[at].kind, StmtKind::Let { name, init: None, .. }
            if !body[at + 1..].iter().any(|s| mentions(s, name)));
        if gone {
            body.remove(at);
        } else {
            at += 1;
        }
    }
    for s in body {
        own_bodies(s, &mut |b| list(b, names, false));
        inner_bodies(s, &mut |b| list(b, names, false));
    }
}

/// `while (n-- > 0)`: the step comes out of the test. The loop gets a number of its own if nothing
/// asks for the last one, and otherwise takes the step first. Says where the loop is now.
fn stepped(body: &mut Vec<Stmt>, at: usize, whole: bool, names: &mut BTreeSet<String>) -> usize {
    let line = body[at].line;
    let StmtKind::Loop { label, cond: Some(cond), update, body: turns, after: false } = &body[at].kind else {
        return at;
    };
    let ExprKind::Binary { op, l, r } = &cond.kind else { return at };
    let ExprKind::Update { target, op: by, value, at: ty, post } = &l.kind else { return at };
    let ExprKind::Local(name) = &target.kind else { return at };
    let down = *by == BinOp::Sub;
    if !matches!(by, BinOp::Add | BinOp::Sub)
        || !matches!(value.kind, ExprKind::Int(1))
        || !update.is_empty()
        || target.ty != Type::I32
        || *ty != Type::I32
        || r.ty != Type::I32
        || !pure(r)
        || names_it(r, name)
        || !stays(r, turns)
    {
        return at;
    }
    let local = |name: &str| Expr { kind: ExprKind::Local(name.to_string()), ..(**target).clone() };
    let int = |n: i64| Expr { kind: ExprKind::Int(n), ..(**value).clone() };
    let binary = |op: BinOp, l: Expr, r: Expr, ty: Type| Expr {
        ty,
        kind: ExprKind::Binary { op, l: Box::new(l), r: Box::new(r) },
        ..cond.clone()
    };
    let step = |name: &str| Expr {
        kind: ExprKind::Update {
            target: Box::new(local(name)),
            op: *by,
            value: value.clone(),
            at: ty.clone(),
            post: false,
        },
        ..(**l).clone()
    };
    let bound = if let ExprKind::Int(n) = r.kind { Some(n) } else { None };
    // Where the last turn is.
    let last = match (post, op, down) {
        (true, BinOp::Gt, true) | (true, BinOp::Lt, false) => Some((**r).clone()),
        (false, BinOp::Ge, true) | (false, BinOp::Le, false) => Some((**r).clone()),
        (false, BinOp::Gt, true) => bound.map(|n| int(n + 1)),
        (false, BinOp::Lt, false) => bound.map(|n| int(n - 1)),
        _ => None,
    };
    let here = body[..at].iter().any(|s| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name));
    let after = body[at + 1..].iter().find(|s| mentions(s, name));
    let asked = after.is_some_and(|s| {
        !matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if matches!(&target.kind, ExprKind::Local(n) if n == name) && !names_it(value, name))
    });
    let used = turns.iter().any(|s| mentions(s, name));
    if let Some(last) = last
        && (here || whole)
        && !asked
        && !assigns(turns, name)
    {
        // `int i = n;` right before it is a part of the loop.
        let begins = body[..at].iter().rposition(|s| mentions(s, name)).filter(|i| {
            after.is_none()
                && matches!(&body[*i].kind, StmtKind::Let { init: Some(e), .. }
                    if pure(e) && stays(e, &body[*i + 1..=at]))
        });
        let start = match begins.map(|i| &body[i].kind) {
            Some(StmtKind::Let { init: Some(e), .. }) => e.clone(),
            _ => local(name),
        };
        let base = name.split('#').next().unwrap_or(name);
        let mut free = (2..).map(|n| format!("{base}#{n}"));
        let new = if begins.is_some() {
            name.clone()
        } else if names.contains("i") {
            free.find(|n| !names.contains(n)).expect("there is one")
        } else {
            "i".to_string()
        };
        names.insert(new.clone());
        let mut turns = turns.clone();
        rename(&mut turns, &HashMap::from([(name.clone(), ExprKind::Local(new.clone()))]));
        let (first, cond, by) = if !used && down && matches!(last.kind, ExprKind::Int(0)) {
            // Nothing in it reads the number: it can as well count up.
            let up = Expr {
                kind: ExprKind::Update {
                    target: Box::new(local(&new)),
                    op: BinOp::Add,
                    value: value.clone(),
                    at: ty.clone(),
                    post: false,
                },
                ..(**l).clone()
            };
            (int(0), binary(BinOp::Lt, local(&new), start, Type::Bool), up)
        } else {
            let op = if down { BinOp::Ge } else { BinOp::Le };
            let first = binary(*by, start, int(1), Type::I32);
            (first, binary(op, local(&new), last, Type::Bool), step(&new))
        };
        let update = vec![Stmt { line, kind: StmtKind::Expr(by) }];
        let label = label.clone();
        let inner = StmtKind::Loop { label, cond: Some(cond), update, body: turns, after: false };
        let start = StmtKind::Let { name: new, ty: Type::I32, init: Some(first) };
        body[at].kind = StmtKind::Block(vec![Stmt { line, kind: start }, Stmt { line, kind: inner }]);
        if let Some(i) = begins {
            body.remove(i);
            return at - 1;
        }
        return at;
    }
    if !post || asked && breaks(turns, label.as_deref(), false) || asked && !(here || whole) {
        return at;
    }
    let (test, step) = (binary(*op, local(name), (**r).clone(), Type::Bool), step(name));
    let StmtKind::Loop { cond, body: turns, .. } = &mut body[at].kind else { unreachable!() };
    *cond = Some(test);
    turns.insert(0, Stmt { line, kind: StmtKind::Expr(step.clone()) });
    if asked {
        body.insert(at + 1, Stmt { line, kind: StmtKind::Expr(step) });
    }
    at
}

/// Whether something in the body ends the loop. `inside`: a loop of its own is around it.
pub fn breaks(body: &[Stmt], label: Option<&str>, inside: bool) -> bool {
    let mut found = false;
    let mut inner = Vec::new();
    for s in body {
        match &s.kind {
            StmtKind::Break(None) => found |= !inside,
            StmtKind::Break(Some(to)) => found |= Some(to.as_str()) == label,
            StmtKind::If { t, e, .. } => inner.extend([(t, inside), (e, inside)]),
            StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => inner.push((body, true)),
            StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => inner.push((b, inside)),
            StmtKind::Try { body, catches, last, .. } => {
                inner.extend(catches.iter().map(|c| (&c.body, inside)));
                inner.extend([(body, inside), (last, inside)]);
            }
            StmtKind::Expr(_) | StmtKind::Let { .. } | StmtKind::Return(_) | StmtKind::Continue(_) => {}
            _ => found = true,
        }
    }
    found || inner.into_iter().any(|(b, inside)| breaks(b, label, inside))
}

/// A loop that counts, and what comes with it.
struct Turn {
    name: String,
    ty: Type,
    /// The statement before the loop that says where it begins, if that is not a part of the loop.
    start: Option<usize>,
    /// The step is the last statement of the body.
    by_hand: bool,
    /// The variable has other uses before or after.
    again: bool,
}

fn turn(body: &[Stmt], at: usize, whole: bool) -> Option<Turn> {
    let (inner, start) = match &body[at].kind {
        StmtKind::Loop { .. } => (&body[at], None),
        StmtKind::Block(b) => match &b[..] {
            [Stmt { kind: StmtKind::Expr(first), .. }, inner] => (inner, Some(first)),
            _ => return None,
        },
        _ => return None,
    };
    let StmtKind::Loop { cond: Some(cond), update, body: turns, after: false, label } = &inner.kind else {
        return None;
    };
    let ExprKind::Binary { op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Ne, l, r } = &cond.kind
    else {
        return None;
    };
    let by_hand = update.is_empty();
    let (step, rest) = match &update[..] {
        [] => turns.split_last()?,
        [step] => (step, &turns[..]),
        _ => return None,
    };
    let StmtKind::Expr(Expr {
        kind: ExprKind::Update { target, op: BinOp::Add | BinOp::Sub, value, .. },
        ..
    }) = &step.kind
    else {
        return None;
    };
    let ExprKind::Local(name) = &target.kind else { return None };
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let bound = if is_it(l) {
        r
    } else if is_it(r) {
        l
    } else {
        return None;
    };
    if names_it(bound, name)
        || !matches!(value.kind, ExprKind::Int(_))
        || target.ty != Type::I32
        || assigns(rest, name)
        || by_hand && goes_on(rest, label.as_deref(), false)
    {
        return None;
    }
    let from = |e: &Expr| pure(e) && !names_it(e, name);
    let (start, outer) = match start {
        // `for (i = 0; ..; i++)`
        Some(Expr { kind: ExprKind::Assign { target, value }, .. }) if is_it(target) && from(value) => {
            (None, at)
        }
        Some(_) => return None,
        None if !by_hand => return None,
        None => {
            let before = body[..at].iter().rposition(|s| mentions(s, name))?;
            let init = match &body[before].kind {
                StmtKind::Let { name: n, init: Some(e), .. } if n == name => e,
                StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if is_it(target) => {
                    value
                }
                _ => return None,
            };
            if !from(init) || !stays(init, &body[before + 1..at]) {
                return None;
            }
            (Some(before), before + 1)
        }
    };
    let here = body[..outer].iter().any(|s| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name));
    let after = body[at + 1..].iter().find(|s| mentions(s, name));
    // Nothing may ask how far the loop got.
    match after {
        None if !here && !whole => return None,
        None => {}
        Some(s) => match &s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if is_it(target) && !names_it(value, name) => {}
            StmtKind::Block(b) => match b.first().map(|s| &s.kind) {
                Some(StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }))
                    if is_it(target) && !names_it(value, name) => {}
                _ => return None,
            },
            _ => return None,
        },
    }
    let own = start.is_some_and(|i| matches!(body[i].kind, StmtKind::Let { .. }));
    let again = after.is_some() || !own;
    Some(Turn { name: name.clone(), ty: target.ty.clone(), start, by_hand, again })
}

/// Gives the loop its own number, and says where it is now.
fn take_out(body: &mut Vec<Stmt>, at: usize, turn: Turn, names: &mut BTreeSet<String>) -> usize {
    let mut now = at;
    let line = body[at].line;
    let (from, mut inner) = match (turn.start, std::mem::replace(&mut body[at].kind, StmtKind::Fields)) {
        (Some(start), inner) => {
            let kept = &mut body[start].kind;
            let from = match std::mem::replace(kept, StmtKind::Fields) {
                StmtKind::Let { name, ty, init } => {
                    if turn.again {
                        *kept = StmtKind::Let { name, ty, init: None };
                    }
                    init
                }
                StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => Some(*value),
                _ => None,
            };
            if matches!(kept, StmtKind::Fields) {
                body.remove(start);
                now -= 1;
            }
            (from, inner)
        }
        (None, StmtKind::Block(mut b)) => {
            let inner = b.pop().expect("the loop").kind;
            let from = match b.pop().map(|s| s.kind) {
                Some(StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. })) => Some(*value),
                _ => None,
            };
            (from, inner)
        }
        _ => unreachable!("a loop alone has a start before it"),
    };
    if turn.by_hand
        && let StmtKind::Loop { update, body, .. } = &mut inner
    {
        update.extend(body.pop());
    }
    let start = StmtKind::Let { name: turn.name.clone(), ty: turn.ty, init: from };
    let mut block = vec![Stmt { line, kind: start }, Stmt { line, kind: inner }];
    if turn.again {
        let base = turn.name.split('#').next().unwrap_or(&turn.name);
        let new = (2..).map(|n| format!("{base}#{n}")).find(|n| !names.contains(n)).expect("there is one");
        names.insert(new.clone());
        rename(&mut block, &HashMap::from([(turn.name, ExprKind::Local(new))]));
    }
    body[now].kind = StmtKind::Block(block);
    now
}

fn names_it(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

fn mentions(s: &Stmt, name: &str) -> bool {
    let mut found = false;
    let declares = std::cell::Cell::new(false);
    walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |s| {
        if matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name) {
            declares.set(true);
        }
    });
    found || declares.get()
}

/// Whether something in the body goes on with the next turn before its end. `inside`: a loop of its
/// own is around it.
fn goes_on(body: &[Stmt], label: Option<&str>, inside: bool) -> bool {
    body.iter().any(|s| match &s.kind {
        StmtKind::Continue(None) => !inside,
        StmtKind::Continue(Some(to)) => Some(to.as_str()) == label,
        StmtKind::If { t, e, .. } => goes_on(t, label, inside) || goes_on(e, label, inside),
        StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => goes_on(body, label, true),
        StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => goes_on(b, label, inside),
        StmtKind::Try { body, catches, last, .. } => {
            goes_on(body, label, inside)
                || catches.iter().any(|c| goes_on(&c.body, label, inside))
                || goes_on(last, label, inside)
        }
        _ => false,
    })
}
