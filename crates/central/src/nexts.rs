//! Iterators of the program that say by what they give that nothing is left. Java asks for the next one
//! in two steps, `while (it.hasNext()) { use(it.next()); }`, and an iterator that is asked for one too
//! many fails. Rust does it in one: `next` gives nothing at the end, and `while let Some(x) = it.next()`
//! goes on as long as there is something.
//!
//! What `hasNext` would say is then asked in `next` itself. This is only done where an iterator never has
//! a missing value among its own, and where most of what asks it for the next one has asked whether there
//! is one right before. What has not asked has to fail at the end: a reader that gives the same last token
//! again and again there is no such iterator.

use crate::dissolve::{Numbers, Targets, each_list, groups};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, declared};
use crate::tidy::{alike, opposite};
use hashbrown::{HashMap, HashSet};
use std::cell::Cell;

const NEXT: &str = "next/0";
const MORE: &str = "hasNext/0";
const MISSING: &str = "java.util.NoSuchElementException";

/// Whether it is one of the two questions, of a class that answers both.
pub fn asks(p: &Closed, k: &MethodKey) -> bool {
    let other = match k.1.as_str() {
        NEXT => MORE,
        MORE => NEXT,
        _ => return false,
    };
    !p.asked && p.implementation(&k.0, other).is_some()
}

/// Makes one question of the two; says whether there were any iterators for which that is right.
pub fn improve(p: &mut Closed) -> bool {
    p.asked = true;
    let targets = Targets::new(p);
    let mut found: Vec<Vec<MethodKey>> = Vec::new();
    for group in groups(p, &targets) {
        let fits = |k: &MethodKey| {
            let m = &p.methods[k];
            k.1 == NEXT
                && m.kind == MethodKind::Instance
                && m.body.is_some()
                && m.params.is_empty()
                && !m.ret.is_prim()
                && m.ret != Type::Void
                && p.implementation(&k.0, MORE)
                    .is_some_and(|c| p.methods[&(c, MORE.into())].ret == Type::Bool)
        };
        if group.iter().all(fits) {
            found.push(group.into_iter().collect());
        }
    }
    if found.is_empty() {
        return false;
    }
    // Which group each call for the next one is of, and which of the calls come right after the question.
    let of: HashMap<&MethodKey, usize> =
        found.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |k| (k, i))).collect();
    let next = |e: &Expr| -> Option<usize> {
        let ExprKind::Call { method, recv: Some(_), direct: false, .. } = &e.kind else { return None };
        (method == NEXT).then(|| targets.all(e).first().and_then(|k| of.get(k)).copied()).flatten()
    };
    let mut all: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut calls: HashMap<ExprId, usize> = HashMap::new();
    let mut kept: HashSet<usize> = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| {
        if let Some(i) = next(e) {
            all.entry(i).or_default().0 += 1;
            calls.insert(e.id, i);
        } else if let ExprKind::Call { method, .. } = &e.kind
            && method == NEXT
        {
            // One that a class above has.
            kept.extend(targets.all(e).iter().filter_map(|k| of.get(k)));
        }
    });
    let (mut right_after, mut dropped) = (HashSet::new(), HashSet::new());
    for m in p.methods.values() {
        let mut look = |list: &[Stmt]| {
            for e in list.iter().filter_map(asked) {
                if let Some(i) = calls.get(&e.id) {
                    all.get_mut(i).expect("counted above").1 += 1;
                    right_after.insert(e.id);
                }
            }
        };
        lists(m.body.as_deref().unwrap_or_default(), &mut look);
        // One whose value nobody has fails all the same.
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Expr(e) = &s.kind {
                dropped.extend(calls.contains_key(&e.id).then_some(e.id));
            }
        });
    }
    kept.extend(dropped.difference(&right_after).map(|e| calls[e]));
    let facts = crate::infer::infer(p);
    let caught = catches(p);
    let good: HashSet<usize> = (0..found.len())
        .filter(|i| {
            let (calls, after) = all.get(i).copied().unwrap_or_default();
            let given = |k: &MethodKey| facts.returns.get(k).is_some_and(|t| !facts.null(*t));
            !kept.contains(i)
                && after * 2 > calls
                && (after == calls || !caught && found[*i].iter().all(|k| fails_at_end(p, k)))
                && found[*i].iter().all(given)
        })
        .collect();
    if good.is_empty() {
        return false;
    }
    calls.retain(|_, i| good.contains(i));
    let bodies: Vec<(MethodKey, Vec<Stmt>)> = found
        .iter()
        .enumerate()
        .filter(|(i, _)| good.contains(i))
        .flat_map(|(_, g)| g)
        .map(|k| (k.clone(), next_or_nothing(p, k)))
        .collect();
    let mut numbers = Numbers::take(p);
    for (k, mut body) in bodies {
        rewrite_stmts(&mut body, &mut |e| {
            if e.id == 0 {
                e.id = numbers.id();
            }
        });
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    let mut unasked: Vec<ExprId> = Vec::new();
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let mut open: HashSet<ExprId> = HashSet::new();
        walk(body, &mut |e| open.extend(calls.contains_key(&e.id).then_some(e.id)), &mut |_| {});
        if open.is_empty() {
            continue;
        }
        let names = after_what(body, &m.params);
        let mut act = |list: &mut Vec<Stmt>| {
            for s in std::mem::take(list) {
                in_one(s, &mut open, &names, &mut numbers, list);
            }
        };
        every_list(body, &mut act);
        unasked.extend(open);
    }
    numbers.give_back(p);
    p.needed.extend(unasked);
    true
}

/// Whether something would go on after an iterator has failed that was asked for one too many.
fn catches(p: &Closed) -> bool {
    let mut found = false;
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches, .. } = &s.kind {
                let mut of = catches.iter().flat_map(|c| &c.classes);
                found |= of.any(|c| p.extends(MISSING, c));
            }
        });
    }
    found
}

/// Calls `f` on each list of statements.
pub fn lists(body: &[Stmt], f: &mut dyn FnMut(&[Stmt])) {
    f(body);
    for s in body {
        let mut inner: Vec<&[Stmt]> = Vec::new();
        match &s.kind {
            StmtKind::If { t, e, .. } => inner.extend([&t[..], &e[..]]),
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => inner.push(body),
            StmtKind::Try { body, catches, last, .. } => {
                inner.push(body);
                inner.extend(catches.iter().map(|c| &c.body[..]));
                inner.push(last);
            }
            _ => {}
        }
        inner.into_iter().for_each(|b| lists(b, f));
        let mut found: Vec<&[Stmt]> = Vec::new();
        let mut exprs = Vec::new();
        stmt_children(s, &mut |e| exprs.push(e), &mut |_| {});
        for e in exprs {
            walk_own(e, &mut found);
        }
        found.into_iter().for_each(|b| lists(b, f));
    }
}

/// The lists of statements in an expression, but for those in others of them.
fn walk_own<'a>(e: &'a Expr, out: &mut Vec<&'a [Stmt]>) {
    match &e.kind {
        ExprKind::Lambda { body, .. } => out.push(body),
        ExprKind::Match { subject, arms } => {
            walk_own(subject, out);
            out.extend(arms.iter().map(|a| &a.body[..]));
        }
        _ => {
            let mut inner = Vec::new();
            children(e, &mut |x| inner.push(x), &mut |_| {});
            inner.into_iter().for_each(|x| walk_own(x, out));
        }
    }
}

fn every_list(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    each_list(body, f);
    rewrite_stmts(body, &mut |e| match &mut e.kind {
        ExprKind::Lambda { body, .. } => each_list(body, f),
        ExprKind::Match { arms, .. } => arms.iter_mut().for_each(|a| each_list(&mut a.body, f)),
        _ => {}
    });
}

/// The iterator of which the condition asks whether it has more.
fn more(c: &Expr) -> Option<&Expr> {
    match &c.kind {
        ExprKind::Call { method, recv: Some(r), .. } if method == MORE => {
            matches!(r.kind, ExprKind::Local(_) | ExprKind::This | ExprKind::Field { .. }).then_some(&**r)
        }
        _ => None,
    }
}

fn is_next(e: &Expr, of: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Call { method, recv: Some(r), .. } if method == NEXT && plain(r) == plain(of) && alike(bare(r), bare(of)))
}

/// Without the test that there is something.
fn bare(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(op, args) if op == "needed" || op == "non_null" => bare(&args[0]),
        _ => e,
    }
}

fn plain(e: &Expr) -> bool {
    matches!(bare(e).kind, ExprKind::Local(_) | ExprKind::This | ExprKind::Field { .. })
}

/// The call for the next one that comes first after the statement has asked whether there is one.
fn asked(s: &Stmt) -> Option<&Expr> {
    let (c, body) = match &s.kind {
        StmtKind::Loop { cond: Some(c), body, after: false, .. } => (c, body),
        StmtKind::If { c, t, .. } => (c, t),
        _ => return None,
    };
    let of = more(c)?;
    let first = match &body.first()?.kind {
        StmtKind::Let { init: Some(e), .. } | StmtKind::Expr(e) | StmtKind::Return(Some(e)) => e,
        StmtKind::If { c, .. } => c,
        StmtKind::Each { over, .. } => over,
        _ => return None,
    };
    first_of(first, of).ok()?
}

/// The call in the expression, if nothing that has an effect comes before it; or an error if something does.
fn first_of<'a>(e: &'a Expr, of: &Expr) -> Result<Option<&'a Expr>, ()> {
    if is_next(e, of) {
        return Ok(Some(e));
    }
    let mut inner: Vec<&Expr> = Vec::new();
    match &e.kind {
        ExprKind::Lambda { .. } => return Err(()),
        ExprKind::Match { subject: c, .. } | ExprKind::Cond { c, .. } | ExprKind::Logic { l: c, .. } => {
            inner.push(c);
            let found = first_of(c, of)?;
            return if found.is_some() { Ok(found) } else { Err(()) };
        }
        _ => children(e, &mut |x| inner.push(x), &mut |_| {}),
    }
    for x in inner {
        if let Some(found) = first_of(x, of)? {
            return Ok(Some(found));
        }
        if !pure(x) {
            return Err(());
        }
    }
    Ok(None)
}

/// Puts the statement into the list, with one question where it had two.
fn in_one(
    mut s: Stmt,
    open: &mut HashSet<ExprId>,
    names: &HashMap<String, String>,
    numbers: &mut Numbers,
    out: &mut Vec<Stmt>,
) {
    let line = s.line;
    let Some(call) = asked(&s).filter(|e| open.contains(&e.id)).cloned() else {
        out.push(s);
        return;
    };
    open.remove(&call.id);
    let mut expr = |ty: Type, kind| Expr { id: numbers.id(), ty, line, kind };
    let (local, empty) = (expr(call.ty.clone(), ExprKind::Null), expr(Type::Null, ExprKind::Null));
    let test = expr(Type::Bool, ExprKind::Null);
    let (StmtKind::Loop { body, .. } | StmtKind::If { t: body, .. }) = &s.kind else { unreachable!() };
    // The one that goes to a local as it is has its name already.
    let taken = match &body[0].kind {
        StmtKind::Let { name, ty, init: Some(e) } if e.id == call.id && *ty == call.ty => Some(name.clone()),
        _ => None,
    };
    let name = match (&taken, &body[0].kind) {
        (Some(name), _) if matches!(s.kind, StmtKind::Loop { .. }) => name.clone(),
        (_, StmtKind::Let { name, .. }) => numbers.name(name),
        _ => {
            let of = more(cond_of(&s))
                .and_then(|of| if let ExprKind::Local(n) = &of.kind { names.get(n) } else { None });
            numbers.name(of.map_or("next", String::as_str))
        }
    };
    let local = Expr { kind: ExprKind::Local(name.clone()), ..local };
    let ask = |op| Expr {
        kind: ExprKind::Binary { op, l: Box::new(local.clone()), r: Box::new(empty.clone()) },
        ..test.clone()
    };
    let give = |body: &mut Vec<Stmt>| {
        let first = &mut body[0..1];
        let given = Expr { id: call.id, ..local.clone() };
        let mut first = first[0].clone();
        rewrite_stmt(&mut first, &mut |e| {
            if e.id == call.id {
                *e = given.clone();
            }
        });
        body[0] = first;
    };
    let stmt = |kind| Stmt { line, kind };
    let init = StmtKind::Let { name: name.clone(), ty: call.ty.clone(), init: Some(call.clone()) };
    match &mut s.kind {
        StmtKind::Loop { cond, body, .. } => {
            *cond = None;
            match taken {
                Some(_) => _ = body.remove(0),
                None => give(body),
            }
            let leaves =
                StmtKind::If { c: ask(BinOp::Eq), t: vec![stmt(StmtKind::Break(None))], e: Vec::new() };
            body.splice(0..0, [stmt(init), stmt(leaves)]);
        }
        StmtKind::If { c, t, .. } => {
            *c = ask(BinOp::Ne);
            give(t);
            out.push(stmt(init));
        }
        _ => unreachable!("asked is none of another"),
    }
    out.push(s);
}

fn cond_of(s: &Stmt) -> &Expr {
    match &s.kind {
        StmtKind::Loop { cond: Some(c), .. } | StmtKind::If { c, .. } => c,
        _ => unreachable!("asked is none of another"),
    }
}

/// What each of the iterators in locals gives, called after what it goes over: a `number` of `numbers`.
fn after_what(body: &[Stmt], params: &[Param]) -> HashMap<String, String> {
    let taken = declared(body);
    let taken: HashSet<&str> = taken
        .iter()
        .chain(params.iter().map(|q| &q.name))
        .map(|n| n.split('#').next().unwrap_or(n))
        .collect();
    let mut out = HashMap::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
            && let ExprKind::Call { recv: Some(r), .. } = &bare(e).kind
            && let ExprKind::Local(of) | ExprKind::Field { name: of, .. } = &bare(r).kind
        {
            let of = of.split('#').next().unwrap_or(of);
            let one = crate::unions::singular(of);
            if one != of && !taken.contains(&one[..]) {
                out.insert(name.clone(), one);
            }
        }
    });
    out
}

/// Whether asking for one too many fails, as far as the method shows: it tests for that, or goes for the
/// next one in any case.
fn fails_at_end(p: &Closed, k: &MethodKey) -> bool {
    let body = p.methods[k].body.as_deref().unwrap_or_default();
    let chooses = Cell::new(false);
    walk(
        body,
        &mut |e| {
            let kinds = matches!(
                e.kind,
                ExprKind::Cond { .. } | ExprKind::Match { .. } | ExprKind::Binary { op: BinOp::Rem, .. }
            );
            chooses.set(chooses.get() || kinds);
        },
        &mut |s| {
            let plain = matches!(s.kind, StmtKind::Let { .. } | StmtKind::Expr(_) | StmtKind::Return(_));
            chooses.set(chooses.get() || !plain);
        },
    );
    !chooses.get() || refuses(body, &none_left(p, k))
}

/// Whether the method begins with failing if nothing is left.
fn refuses(body: &[Stmt], none: &[Expr; 2]) -> bool {
    matches!(body.first().map(|s| &s.kind), Some(StmtKind::If { c, t, e })
        if e.is_empty()
            && matches!(&t[..], [Stmt { kind: StmtKind::Throw(t), .. }]
                if matches!(&t.ty, Type::Class(c, _) if c == MISSING))
            && none.iter().any(|n| like(c, n)))
}

/// That nothing is left: as `hasNext` works it out, if that is one expression, and as a call of it.
fn none_left(p: &Closed, k: &MethodKey) -> [Expr; 2] {
    let line = p.methods[k].line;
    let this = Expr { id: 0, ty: Type::Class(k.0.clone(), Vec::new()), line, kind: ExprKind::This };
    let answer = |own: bool| -> Expr {
        let owner = p.implementation(&k.0, MORE).expect("asked by `improve`");
        // Where all objects that the method is of answer in the same way, with one expression.
        let same = p.targets(&k.0, MORE).iter().all(|(_, o)| *o == owner);
        let value = match p.methods[&(owner.clone(), MORE.into())].body.as_deref() {
            Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) if same && owner == k.0 && own => {
                Some(e.clone())
            }
            _ => None,
        };
        let mut value = value.unwrap_or_else(|| Expr {
            id: 0,
            ty: Type::Bool,
            line,
            kind: ExprKind::Call {
                class: k.0.clone(),
                on: Some(this.ty.clone()),
                method: MORE.into(),
                recv: Some(Box::new(this.clone())),
                args: Vec::new(),
                direct: false,
                targs: Vec::new(),
            },
        });
        rewrite(&mut value, &mut |e| e.id = 0);
        value
    };
    [opposite(&answer(true)), opposite(&answer(false))]
}

/// What the method does with the question before it, and nothing to give if the answer is no.
fn next_or_nothing(p: &Closed, k: &MethodKey) -> Vec<Stmt> {
    let m = &p.methods[k];
    let mut body = m.body.clone().expect("asked by `improve`");
    let line = m.line;
    let none = none_left(p, k);
    if refuses(&body, &none) {
        body.remove(0);
    }
    let [whole, _] = none;
    let null = Expr { id: 0, ty: Type::Null, line, kind: ExprKind::Null };
    let nothing = vec![Stmt { line, kind: StmtKind::Return(Some(null)) }];
    body.insert(0, Stmt { line, kind: StmtKind::If { c: whole, t: nothing, e: Vec::new() } });
    body
}

/// Whether the two are the same question.
fn like(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Unary { op: UnOp::Not, e: a }, ExprKind::Unary { op: UnOp::Not, e: b }) => like(a, b),
        (
            ExprKind::Call { method: a, recv: Some(x), args, .. },
            ExprKind::Call { method: b, recv: Some(y), .. },
        ) => a == b && args.is_empty() && alike(x, y),
        _ => alike(a, b),
    }
}
