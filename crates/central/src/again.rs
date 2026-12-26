//! Variables that get another value and are something else from then on: `text = text.trim();` is
//! `let text = text.trim();`. What the first value was asks nothing of the second then: it can be a
//! loan where the other is a text of its own, or a list that others change where the other is a copy.
//! `if (name == null) name = "none";` gives it such a value too, one that is always there.

use crate::infer::pure;
use crate::ir::*;
use crate::tidy::{not, opposite};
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
    going_along(params, body, &shared);
}

/// `while ((node = node.next) != null) { .. }` goes from each to the one after it, and nothing looks at
/// the variable once there is none. What comes next has a name of its own then, and the variable always
/// has a value: `while let Some(next) = node.next { node = next; .. }`.
fn going_along(params: &[Param], body: &mut [Stmt], shared: &HashSet<String>) {
    for at in 0..body.len() {
        let (before, rest) = body.split_at_mut(at);
        let (s, rest) = rest.split_first_mut().expect("one is there");
        let own = |name: &String| {
            let declares = |s: &Stmt| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name);
            (params.iter().any(|p| p.name == *name) || before.iter().any(declares))
                && !shared.contains(name)
                && !rest.iter().any(|s| reads(s, name))
        };
        if let Some((name, ty, step, cond)) = goes_along(s).filter(|(name, ..)| own(name)) {
            let line = s.line;
            let next = format!("{}#of.{}", what_comes(&step, &name), name.replace('#', "."));
            let StmtKind::Loop { cond: test, body, .. } = &mut s.kind else { unreachable!("a loop") };
            *test = None;
            let missing = |name: &str| {
                let none = Expr { ty: Type::Null, kind: ExprKind::Null, ..local(name, &ty, line) };
                let (l, r) = (Box::new(local(name, &ty, line)), Box::new(none));
                let kind = ExprKind::Binary { op: BinOp::Eq, l, r };
                Expr { id: 0, ty: Type::Bool, line, kind }
            };
            let leaves = |c: Expr| {
                let t = vec![Stmt { line, kind: StmtKind::Break(None) }];
                Stmt { line, kind: StmtKind::If { c, t, e: Vec::new() } }
            };
            let target = Box::new(local(&name, &ty, line));
            let assign = ExprKind::Assign { target, value: Box::new(local(&next, &ty, line)) };
            let mut start = vec![
                Stmt { line, kind: StmtKind::Let { name: next.clone(), ty: ty.clone(), init: Some(step) } },
                leaves(missing(&next)),
                Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: ty.clone(), line, kind: assign }) },
            ];
            start.extend(cond.map(|c| leaves(not(&c))));
            body.splice(..0, start);
        }
        own_bodies(s, &mut |b| going_along(&[], b, shared));
        inner_bodies(s, &mut |b| going_along(&[], b, shared));
    }
}

/// The variable of such a loop, its type, how it gets its next value, and what else the loop tests.
fn goes_along(s: &Stmt) -> Option<(String, Type, Expr, Option<Expr>)> {
    let StmtKind::Loop { cond: Some(cond), after: false, .. } = &s.kind else { return None };
    let (test, others) = first_test(cond);
    let ExprKind::Binary { op: BinOp::Ne, l, r } = &test.kind else { return None };
    let ExprKind::Assign { target, value } = &l.kind else { return None };
    let name = named(target).filter(|_| matches!(r.kind, ExprKind::Null) && value.ty == target.ty)?;
    let mut along = false;
    walk_expr(value, &mut |e| along |= named(e) == Some(name), &mut |_| {});
    along.then(|| (name.clone(), target.ty.clone(), (**value).clone(), others))
}

/// The first of several tests that all have to hold, and what is left of them.
fn first_test(e: &Expr) -> (&Expr, Option<Expr>) {
    let ExprKind::Logic { and: true, l, r } = &e.kind else { return (e, None) };
    let (first, others) = first_test(l);
    let whole = |l: Expr| {
        let kind = ExprKind::Logic { and: true, l: Box::new(l), r: r.clone() };
        Expr { kind, ..e.clone() }
    };
    (first, Some(others.map_or_else(|| (**r).clone(), whole)))
}

/// What the next one is called: as the field or the method that has it.
fn what_comes(step: &Expr, name: &str) -> String {
    let word = match &step.kind {
        ExprKind::Field { name, .. } => name.as_str(),
        ExprKind::Call { method, .. } => {
            let method = method.split('/').next().unwrap_or(method);
            method.strip_prefix("get").filter(|m| !m.is_empty()).unwrap_or(method)
        }
        _ => "next",
    };
    let old = name.split('#').next().unwrap_or(name);
    let word = word[..1].to_lowercase() + &word[1..];
    let fits = word != old && word.chars().all(char::is_alphanumeric);
    if fits {
        word
    } else if old == "next" {
        "following".into()
    } else {
        "next".into()
    }
}

/// `while ((line = next()) != null) { .. }` gives the variable a value in each round, and nothing
/// but the round looks at it: the variable is the round's own.
fn reading(body: &mut Vec<Stmt>, shared: &HashSet<String>) {
    let mut at = 0;
    while at < body.len() {
        steps_apart(&mut body[at]);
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

/// `while (e != null && (e = e.next) != null) { .. }` takes its step in the body, after the test that
/// comes before it, and `do { .. } while ((e = e.next) != null);` at the end of it.
fn steps_apart(s: &mut Stmt) {
    let line = s.line;
    let StmtKind::Loop { cond: Some(cond), body, after, .. } = &mut s.kind else { return };
    if *after {
        let mut goes_on = false;
        walk(body, &mut |_| {}, &mut |s| goes_on |= matches!(s.kind, StmtKind::Continue(_)));
        if !goes_on && let Some(step) = stepped(cond) {
            body.push(Stmt { line, kind: StmtKind::Expr(step) });
        }
        return;
    }
    let ExprKind::Logic { and: true, l, r } = &mut cond.kind else { return };
    let Some(ExprKind::Assign { target, .. }) = first(r).map(|e| &e.kind) else { return };
    let mut tested = false;
    walk_expr(l, &mut |e| tested |= named(e) == named(target), &mut |_| {});
    if tested && let Some(step) = stepped(r) {
        let end = Stmt { line, kind: StmtKind::Break(None) };
        let test = StmtKind::If { c: not(r), t: vec![end], e: Vec::new() };
        body.splice(..0, [Stmt { line, kind: StmtKind::Expr(step) }, Stmt { line, kind: test }]);
        *cond = (**l).clone();
    }
}

/// Takes the step out that working out the test begins with: the variable has the value there.
fn stepped(test: &mut Expr) -> Option<Expr> {
    let step = first(test)?;
    let ExprKind::Assign { target, value } = &step.kind else { return None };
    if value.ty != target.ty {
        return None;
    }
    let after = (**target).clone();
    Some(std::mem::replace(step, after))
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
fn in_list(mut own: Vec<(String, Type)>, body: &mut Vec<Stmt>, shared: &HashSet<String>) {
    let mut next = 0;
    while next < body.len() {
        let i = next;
        next += 1;
        own_bodies(&mut body[i], &mut |b| in_list(Vec::new(), b, shared));
        inner_bodies(&mut body[i], &mut |b| in_list(Vec::new(), b, shared));
        if let StmtKind::Let { name, ty, init: Some(_) } = &body[i].kind {
            own.push((name.clone(), ty.clone()));
            continue;
        }
        if let Some((name, test)) = filled(&body[i])
            && let Some(at) = own.iter().position(|(n, _)| *n == name && !shared.contains(n))
            && body[i + 1..].iter().any(|s| reads(s, &name))
        {
            let (old, ty) = own[at].clone();
            let new = after(&old);
            let line = body[i].line;
            rewrite_stmts_in(&mut body[i + 1..], &old, &new);
            let StmtKind::If { t: mut other, .. } =
                std::mem::replace(&mut body[i].kind, StmtKind::Break(None))
            else {
                unreachable!("a test")
            };
            let is_there = local(&old, &ty, line);
            if let [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }), .. }] =
                &mut other[..]
            {
                let value = std::mem::replace(&mut **value, local(&old, &ty, line));
                let either = ExprKind::Cond { c: Box::new(test), t: Box::new(is_there), e: Box::new(value) };
                let init = Some(Expr { id: 0, ty: ty.clone(), line, kind: either });
                body[i].kind = StmtKind::Let { name: new.clone(), ty: ty.clone(), init };
            } else {
                // The new value has a name of its own there, and is what the statements end with.
                let made = after(&new);
                rewrite_stmts_in(&mut other, &old, &made);
                let gives = |value: Expr| {
                    let target = Box::new(local(&new, &ty, value.line));
                    let kind = ExprKind::Assign { target, value: Box::new(value) };
                    Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: ty.clone(), line, kind }) }
                };
                let at = other.iter().position(|s| given(s).is_some_and(|(to, _)| *to == made));
                let at = at.expect("one has the value");
                let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &other[at].kind
                else {
                    unreachable!("an assignment")
                };
                let value = (**value).clone();
                if at + 1 == other.len() {
                    other[at] = gives(value);
                } else {
                    let init = Some(value);
                    other[at].kind = StmtKind::Let { name: made.clone(), ty: ty.clone(), init };
                    other.push(gives(local(&made, &ty, line)));
                }
                body[i].kind = StmtKind::Let { name: new.clone(), ty: ty.clone(), init: None };
                let t = vec![gives(is_there)];
                body.insert(i + 1, Stmt { line, kind: StmtKind::If { c: test, t, e: other } });
                next += 1;
            }
            own[at] = (new, ty);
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

/// The variable that the statement gives a value if it has none, which nothing there asks for before,
/// and the test for that it has one: `if (list == null) { list = make(); all.add(list); }`.
fn filled(s: &Stmt) -> Option<(String, Expr)> {
    let StmtKind::If { c, t, e } = &s.kind else { return None };
    let mut first = c;
    while let ExprKind::Logic { and: false, l, .. } = &first.kind {
        first = l;
    }
    let ExprKind::Binary { op: BinOp::Eq, l, r } = &first.kind else { return None };
    let name = named(l).filter(|_| matches!(r.kind, ExprKind::Null))?;
    let at = t.iter().position(|s| reads(s, name))?;
    let (to, value) = given(&t[at])?;
    let itself = Stmt { line: s.line, kind: StmtKind::Expr(value.clone()) };
    let leaves = matches!(
        t.last()?.kind,
        StmtKind::Return(_) | StmtKind::Throw(_) | StmtKind::Break(_) | StmtKind::Continue(_)
    );
    // One value that can be missing still does for the other.
    let known = t.len() == 1 && !matches!(value.kind, ExprKind::Null) || there(value);
    let fits = e.is_empty() && to == name && known && !reads(&itself, name) && !leaves;
    fits.then(|| (name.clone(), opposite(c)))
}

/// Whether the value is one that cannot be missing: it is written there, or made.
fn there(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::New { .. } | ExprKind::NewArray(_) | ExprKind::Concat(_) => true,
        ExprKind::Cast(e) => e.ty.is_prim() || there(e),
        ExprKind::Op(op, _) => {
            let makes = [".new", ".copy"].iter().any(|part| op.contains(part));
            makes || op.starts_with("str.") || [".of", ".from", ".sized"].iter().any(|end| op.ends_with(end))
        }
        k => crate::simplify::there(k),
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
