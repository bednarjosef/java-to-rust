//! Tests for whether something is there, where it always is, or never. `tags = tags != null ? tags
//! : none()` in a constructor says nothing where each caller has tags; without it, the constructor
//! is no more than its fields, and what it would call is not needed either.

use crate::infer::{Facts, Shape, mentions_once, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// The program without such tests, and with what constructors make of single arguments made where
/// they are called; or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut out = p.clone();
    let mut found = false;
    for m in out.methods.values_mut() {
        let body = m.body.get_or_insert_default();
        let nothing = nothing(body, &p.needed);
        if !nothing.is_empty() {
            forget(body, &nothing);
            found = true;
        }
        rewrite_stmts(body, &mut |e| {
            if matches!(&e.kind, ExprKind::Local(n) if nothing.contains(n)) {
                e.kind = ExprKind::Null;
                return;
            }
            let ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } = &e.kind else { return };
            let of = match (&l.kind, &r.kind) {
                (ExprKind::Null, _) => r,
                (_, ExprKind::Null) => l,
                _ => return,
            };
            // What has no kind at all is only ever given nothing.
            let empty =
                |e: &Expr| e.id != 0 && pure(e) && f.null(f.of(e)) && *f.shape(f.of(e)) == Shape::Unknown;
            let never = matches!(of.kind, ExprKind::Null) || empty(of);
            if never || of.id != 0 && pure(of) && (!f.null(f.of(of)) || f.there.contains(&of.id)) {
                e.kind = ExprKind::Bool((*op == BinOp::Ne) != never);
                found = true;
            }
        });
    }
    if found {
        crate::simplify::simplify(&mut out);
    }
    let moved = by_callers(&mut out);
    (found || moved).then(|| {
        crate::simplify::simplify(&mut out);
        out
    })
}

/// The locals that never have anything, and that nothing asks for more than whether they do, or
/// hands on.
fn nothing(body: &[Stmt], needed: &HashSet<ExprId>) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut other = HashSet::new();
    // How often each is given something, and how often a statement gives it nothing.
    let (mut given, mut emptied): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    // How often each is named, and how often where it does not matter what it is.
    let (mut read, mut handed): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    walk(
        body,
        &mut |e| {
            let local = |e: &Expr| if let ExprKind::Local(n) = &e.kind { Some(n.clone()) } else { None };
            read.extend(local(e));
            let mut hand = |e: &Expr| handed.extend(local(e).filter(|_| !needed.contains(&e.id)));
            match &e.kind {
                ExprKind::Assign { target, value } => {
                    given.extend(local(target));
                    hand(target);
                    if matches!(target.kind, ExprKind::Field { .. }) {
                        hand(value);
                    }
                }
                ExprKind::New { args, .. } => args.iter().for_each(hand),
                ExprKind::Call { args, .. } => args.iter().for_each(hand),
                ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r }
                    if matches!(l.kind, ExprKind::Null) || matches!(r.kind, ExprKind::Null) =>
                {
                    hand(l);
                    hand(r);
                }
                _ => {}
            }
        },
        &mut |s| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. }
                if matches!(e.kind, ExprKind::Null) && out.insert(name.clone()) => {}
            StmtKind::Let { name, .. } => _ = other.insert(name.clone()),
            StmtKind::Expr(e) => emptied.extend(gone(e).cloned()),
            _ => {}
        },
    );
    let times = |all: &[String], n: &String| all.iter().filter(|m| *m == n).count();
    out.retain(|n| {
        !other.contains(n) && times(&given, n) == times(&emptied, n) && times(&read, n) == times(&handed, n)
    });
    out
}

/// The local that `x = null` empties.
fn gone(e: &Expr) -> Option<&String> {
    match &e.kind {
        ExprKind::Assign { target, value } if matches!(value.kind, ExprKind::Null) => match &target.kind {
            ExprKind::Local(n) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

/// Takes the locals out that never have anything.
fn forget(body: &mut Vec<Stmt>, nothing: &HashSet<String>) {
    body.retain(|s| match &s.kind {
        StmtKind::Let { name, .. } => !nothing.contains(name),
        StmtKind::Expr(e) => !gone(e).is_some_and(|n| nothing.contains(n)),
        _ => true,
    });
    for s in body {
        own_bodies(s, &mut |b| forget(b, nothing));
        inner_bodies(s, &mut |b| forget(b, nothing));
    }
}

/// Takes `tags = copy(tags)` out of constructors: their callers give them the copy.
fn by_callers(p: &mut Closed) -> bool {
    let mut open: HashSet<MethodKey> = HashSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                open.insert((c.clone(), ctor.clone()));
            }
        });
    }
    let mut moved: HashMap<MethodKey, Vec<(usize, String, Expr)>> = HashMap::new();
    for (k, m) in &mut p.methods {
        if m.kind != MethodKind::Ctor || open.contains(k) || !p.classes[&k.0].constants.is_empty() {
            continue;
        }
        let Some(body) = &mut m.body else { continue };
        let mut i = 0;
        while i < body.len() {
            let Some(at) = made(&m.params, &body[i], &body[..i]) else {
                i += 1;
                continue;
            };
            let s = body.remove(i);
            let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = s.kind else {
                unreachable!("it gives a parameter a value")
            };
            moved.entry(k.clone()).or_default().push((at, m.params[at].name.clone(), *value));
        }
    }
    if moved.is_empty() {
        return false;
    }
    let mut give = |e: &mut Expr| {
        let Type::Class(class, _) = &e.ty else { return };
        let ExprKind::New { ctor, args } = &mut e.kind else { return };
        for (at, param, value) in moved.get(&(class.clone(), ctor.clone())).into_iter().flatten() {
            let mut value = value.clone();
            rewrite(&mut value, &mut |x| {
                x.id = 0;
                if matches!(&x.kind, ExprKind::Local(n) if n == param) {
                    *x = args[*at].clone();
                }
            });
            args[*at] = value;
        }
    };
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut give);
    }
    for init in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut give);
    }
    true
}

/// The parameter that the statement gives a copy of itself, before anything has read it.
fn made(params: &[Param], s: &Stmt, before: &[Stmt]) -> Option<usize> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    let (ExprKind::Local(n), ExprKind::Op(name, args)) = (&target.kind, &value.kind) else { return None };
    let copies = [".frozen_copy", ".copy", ".view"].iter().any(|end| name.ends_with(end));
    let [of] = &args[..] else { return None };
    if !copies || !matches!(&unneeded(of).kind, ExprKind::Local(m) if m == n) || !mentions_once(of, n) {
        return None;
    }
    let mut read = false;
    walk(before, &mut |e| read |= matches!(&e.kind, ExprKind::Local(m) if m == n), &mut |_| {});
    if read { None } else { params.iter().position(|p| p.name == *n) }
}

/// What is asked to be there.
pub fn unneeded(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(name, args) if name == "needed" => unneeded(&args[0]),
        _ => e,
    }
}
