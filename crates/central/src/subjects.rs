//! The names that tests give: `x instanceof T t && ..` tests an object and gives it a name. Rust has
//! no name in the middle of a condition, so that it goes before it, or what it names is read where it
//! is.

use crate::ir::*;
use crate::simplify::{ends, make, pure, size, take, uses};
use crate::specialize::{Closed, assigns};
use hashbrown::{HashMap, HashSet};

/// Fields by their class and name.
type Fields = HashSet<(String, String)>;

/// The fields that an object gets when it is made, and never again.
pub fn fixed(p: &Closed) -> Fields {
    let mut out: Fields = HashSet::new();
    for (c, class) in &p.classes {
        out.extend(class.fields.iter().map(|f| (c.clone(), f.name.clone())));
    }
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { obj, class, name } = &target.kind
                    && !(m.kind == MethodKind::Ctor && matches!(obj.kind, ExprKind::This))
                {
                    out.remove(&(class.clone(), name.clone()));
                }
            },
            &mut |_| {},
        );
    }
    out
}

/// `if (level() instanceof Server s && ..)` tests an object that has no name before it has its
/// class: the name moves to the object, and the test is one of a local like any other.
pub fn subjects(body: &mut Vec<Stmt>, fixed: &Fields) {
    let assigned = |body: &[Stmt], n: &str| {
        let mut times = 0;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                    times += usize::from(matches!(&target.kind, ExprKind::Local(x) if x == n));
                }
            },
            &mut |_| {},
        );
        times
    };
    let mut again = Vec::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: None, .. } = &s.kind {
            again.push(name.clone());
        }
    });
    again.retain(|n| assigned(body, n) > 1);
    subjects_in(body, &again);
    replaced(body, &again, fixed);
}

fn subjects_in(body: &mut Vec<Stmt>, again: &[String]) {
    let mut out: Vec<Stmt> = Vec::with_capacity(body.len());
    let mut left: Vec<Stmt> = std::mem::take(body);
    left.reverse();
    while let Some(mut s) = left.pop() {
        match &mut s.kind {
            // `while (!(x instanceof T t))`: the name is for what comes after.
            StmtKind::Loop { cond: Some(c), after: false, .. }
                if named(c, again).is_some_and(|(n, of)| uses(&left, &n) && pure(&of)) =>
            {
                let (name, from) = named(c, again).expect("tested");
                let Some(at) = declared(&out, &name) else {
                    out.push(s);
                    continue;
                };
                let StmtKind::Let { ty, .. } = out.remove(at).kind else { continue };
                first_test(c, &mut |of| *of = from.clone());
                let line = s.line;
                let init = Some(make(ty, line, ExprKind::Cast(Box::new(from.clone()))));
                let kind = StmtKind::Let { name, ty: from.ty, init };
                left.push(Stmt { line, kind });
            }
            StmtKind::Loop { cond: Some(c), body, after: false, .. }
                if named_later(c, again).is_some_and(|(n, _)| !uses(&left, &n)) =>
            {
                // The object is another one each time around.
                let line = s.line;
                let (name, _) = named_later(c, again).expect("tested");
                let ty = out.iter().rev().find_map(|s| match &s.kind {
                    StmtKind::Let { name: n, ty, init: None } if *n == name => Some(ty.clone()),
                    _ => None,
                });
                if let Some(ty) = ty {
                    out.retain(
                        |s| !matches!(&s.kind, StmtKind::Let { name: n, init: None, .. } if *n == name),
                    );
                    // What is asked before it stays where it is.
                    let mut first = Vec::new();
                    parts(take(c), &mut first);
                    let at = first.iter().position(|c| named(c, again).is_some_and(|(n, _)| n == name));
                    let then = all(first.split_off(at.unwrap_or(0))).expect("it has the name");
                    let not = ExprKind::Unary { op: UnOp::Not, e: Box::new(then) };
                    let kind = StmtKind::If {
                        c: make(Type::Bool, line, not),
                        t: vec![Stmt { line, kind: StmtKind::Break(None) }],
                        e: Vec::new(),
                    };
                    body.insert(0, Stmt { line, kind });
                    body.insert(0, Stmt { line, kind: StmtKind::Let { name, ty, init: None } });
                    if let StmtKind::Loop { cond, .. } = &mut s.kind {
                        *cond = all(first);
                    }
                }
            }
            StmtKind::If { c, t, e } => {
                name_others(c, &mut out, again);
                turn(c, again);
                // What has to be there after it.
                if e.is_empty() && t.last().is_some_and(ends) && part(c, &tests_there) {
                    apart(c);
                }
                let split = match &mut c.kind {
                    ExprKind::Logic { and, l, r }
                        if named(l, again).is_none() && named(r, again).is_some() =>
                    {
                        let small = t.len() == 1 && ends(&t[0]) && size(t) < 4;
                        (e.is_empty() && (*and || small)).then(|| (*and, take(l), take(r)))
                    }
                    _ => None,
                };
                if let Some((and, first, second)) = split {
                    let names: Vec<String> = named(&second, again).into_iter().map(|n| n.0).collect();
                    let (lets, rest): (Vec<Stmt>, Vec<Stmt>) = out.into_iter().partition(
                        |s| matches!(&s.kind, StmtKind::Let { name, init: None, .. } if names.contains(name)),
                    );
                    out = rest;
                    let line = s.line;
                    let t = std::mem::take(t);
                    let then = |c, t| Stmt { line, kind: StmtKind::If { c, t, e: Vec::new() } };
                    if and {
                        let mut inside = lets;
                        inside.push(then(second, t));
                        left.push(then(first, inside));
                    } else {
                        left.push(then(second, t.clone()));
                        left.extend(lets);
                        left.push(then(first, t));
                    }
                    continue;
                }
                name_first(c, &mut out, again);
            }
            StmtKind::Return(Some(e)) | StmtKind::Let { init: Some(e), .. } | StmtKind::Expr(e) => {
                name_first(e, &mut out, again);
                name_others(e, &mut out, again);
            }
            _ => {}
        }
        match &mut s.kind {
            StmtKind::If { t, e, .. } => {
                subjects_in(t, again);
                subjects_in(e, again);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => subjects_in(body, again),
            StmtKind::Try { body, catches, last, .. } => {
                subjects_in(body, again);
                catches.iter_mut().for_each(|c| subjects_in(&mut c.body, again));
                subjects_in(last, again);
            }
            _ => {}
        }
        inner_bodies(&mut s, &mut |body| subjects_in(body, again));
        out.push(s);
    }
    *body = out;
}

/// The parts that all have to hold, in order.
fn parts(c: Expr, out: &mut Vec<Expr>) {
    match c.kind {
        ExprKind::Logic { and: true, l, r } => {
            parts(*l, out);
            parts(*r, out);
        }
        _ => out.push(c),
    }
}

/// The condition that all of them hold.
fn all(parts: Vec<Expr>) -> Option<Expr> {
    parts.into_iter().reduce(|l, r| {
        let line = l.line;
        make(Type::Bool, line, ExprKind::Logic { and: true, l: Box::new(l), r: Box::new(r) })
    })
}

/// The first name that a condition gives, where all before it holds.
fn named_later(c: &Expr, again: &[String]) -> Option<(String, Expr)> {
    named(c, again).or_else(|| match &c.kind {
        ExprKind::Logic { and: true, l, r } => named_later(l, again).or_else(|| named_later(r, again)),
        _ => None,
    })
}

/// Whether it holds for a part of the condition.
fn part(c: &Expr, is: &dyn Fn(&Expr) -> bool) -> bool {
    match &c.kind {
        ExprKind::Logic { l, r, .. } => part(l, is) || part(r, is),
        ExprKind::Unary { op: UnOp::Not, e } => part(e, is),
        _ => is(c),
    }
}

/// `!a || !b` for `!(a && b)`. Whether it did.
fn apart(c: &mut Expr) -> bool {
    let line = c.line;
    let ExprKind::Unary { op: UnOp::Not, e } = &mut c.kind else { return false };
    let ExprKind::Logic { and, l, r } = &mut e.kind else { return false };
    let not = |e: &mut Expr| {
        let kind = match &mut e.kind {
            ExprKind::Binary { op: BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                ExprKind::Binary { op: BinOp::Eq, l: Box::new(take(l)), r: Box::new(take(r)) }
            }
            _ => ExprKind::Unary { op: UnOp::Not, e: Box::new(take(e)) },
        };
        let mut e = make(Type::Bool, line, kind);
        apart(&mut e);
        Box::new(e)
    };
    let (l, r) = (not(l), not(r));
    c.kind = ExprKind::Logic { and: !*and, l, r };
    true
}

/// Whether the condition is a test for whether something is there.
fn tests_there(c: &Expr) -> bool {
    matches!(&c.kind, ExprKind::Binary { op: BinOp::Ne, r, .. } if matches!(r.kind, ExprKind::Null))
}

/// `a && (b && c)` for `a && b && c`, where `b` gives a name. Whether it did.
fn turn(c: &mut Expr, again: &[String]) -> bool {
    let line = c.line;
    if matches!(&c.kind, ExprKind::Unary { op: UnOp::Not, e } if named(e, again).is_none())
        && part(c, &|e| named(e, again).is_some())
        && apart(c)
    {
        if let ExprKind::Logic { l, .. } = &mut c.kind {
            turn(l, again);
        }
        turn(c, again);
        return true;
    }
    let ExprKind::Logic { and, l, r } = &mut c.kind else { return false };
    let ExprKind::Logic { and: before, r: second, .. } = &l.kind else { return false };
    if before != and || named(l, again).is_some() {
        return false;
    }
    if named(second, again).is_none() && !turn(l, again) {
        return false;
    }
    let ExprKind::Logic { l: first, r: second, .. } = &mut l.kind else { return false };
    let (and, first) = (*and, take(first));
    let rest = ExprKind::Logic { and, l: Box::new(take(second)), r: Box::new(take(r)) };
    let rest = make(Type::Bool, line, rest);
    c.kind = ExprKind::Logic { and, l: Box::new(first), r: Box::new(rest) };
    true
}

/// Moves the name that the first test of `c` gives to a statement before it, if `out` declares it.
fn name_first(c: &mut Expr, out: &mut Vec<Stmt>, again: &[String]) {
    if let Some((name, from)) = named(c, again)
        && let Some(at) = declared(out, &name)
    {
        out.remove(at);
        let local = make(from.ty.clone(), from.line, ExprKind::Local(name.clone()));
        first_test(c, &mut |of| *of = local.clone());
        let kind = StmtKind::Let { name, ty: from.ty.clone(), init: Some(from) };
        out.push(Stmt { line: c.line, kind });
    }
}

fn declared(body: &[Stmt], name: &str) -> Option<usize> {
    body.iter().rposition(|s| matches!(&s.kind, StmtKind::Let { name: n, init: None, .. } if n == name))
}

/// The local that the first test of a condition names, and the object it gets.
fn named(c: &Expr, again: &[String]) -> Option<(String, Expr)> {
    let mut at = c;
    loop {
        match &at.kind {
            ExprKind::Logic { l, .. } => at = l,
            ExprKind::Unary { op: UnOp::Not, e } => at = e,
            ExprKind::Cond { c, .. } => at = c,
            ExprKind::Is { e, .. } => {
                let ExprKind::Assign { target, value } = &e.kind else { return None };
                let ExprKind::Local(n) = &target.kind else { return None };
                // One that changes later stays of its own type.
                let same = !again.contains(n) || matches!(value.ty, Type::Class(..));
                return same.then(|| (n.clone(), (**value).clone()));
            }
            _ => return None,
        }
    }
}

fn first_test(c: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
    match &mut c.kind {
        ExprKind::Logic { l, .. } => first_test(l, f),
        ExprKind::Cond { c, .. } => first_test(c, f),
        ExprKind::Unary { op: UnOp::Not, e } => first_test(e, f),
        ExprKind::Is { e, .. } => f(e),
        _ => {}
    }
}

/// What a condition does before it gives the name, with the first of it at the end.
fn before<'e>(c: &'e Expr, name: &str, out: &mut Vec<&'e Expr>) -> bool {
    if given(c).is_some_and(|(n, _)| n == name) {
        return true;
    }
    let mut after = |first: &'e Expr, then: &[&'e Expr]| {
        before(first, name, out)
            || then.iter().any(|e| before(e, name, out)) && {
                out.push(first);
                true
            }
    };
    match &c.kind {
        ExprKind::Logic { l, r, .. } => after(l, &[r]),
        ExprKind::Cond { c, t, e } => after(c, &[t, e]),
        ExprKind::Unary { op: UnOp::Not, e } => before(e, name, out),
        _ => false,
    }
}

/// Whether the object can be named before what is done `first`, with the first of it at the end: nothing
/// there changes what it is, and it can be asked for.
fn stays(of: &Expr, first: &[&Expr]) -> bool {
    match &of.kind {
        ExprKind::Local(n) => !first.iter().any(|e| assigns(&[alone(e)], n)),
        ExprKind::This => true,
        ExprKind::Cast(e) => stays(e, first),
        ExprKind::Field { obj, .. } => {
            let there = matches!(obj.kind, ExprKind::This) || first.last().is_some_and(|c| opened(c, obj));
            there && stays(obj, first) && first.iter().all(|e| changes_nothing(e))
        }
        _ => false,
    }
}

/// Whether the expression leaves all objects as they are.
fn changes_nothing(e: &Expr) -> bool {
    let mut calm = true;
    walk_expr(
        e,
        &mut |e| {
            calm &= match &e.kind {
                ExprKind::Call { .. } | ExprKind::New { .. } | ExprKind::Lambda { .. } => false,
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    matches!(target.kind, ExprKind::Local(_))
                }
                ExprKind::Op(op, _) => !op.starts_with("fn."),
                _ => true,
            }
        },
        &mut |_| {},
    );
    calm
}

/// Whether the first thing that a condition does needs the object to be there.
fn opened(c: &Expr, object: &Expr) -> bool {
    let ExprKind::Local(name) = &object.kind else { return false };
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    match &c.kind {
        ExprKind::Logic { l: e, .. }
        | ExprKind::Cond { c: e, .. }
        | ExprKind::Unary { e, .. }
        | ExprKind::Cast(e)
        | ExprKind::Is { e, .. }
        | ExprKind::Binary { l: e, .. } => opened(e, object),
        ExprKind::Field { obj, .. } => is(obj) || opened(obj, object),
        ExprKind::Call { recv: Some(r), .. } => is(r) || opened(r, object),
        _ => false,
    }
}

/// The expression as a statement.
fn alone(e: &Expr) -> Stmt {
    Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }
}

/// Moves the other names that `c` gives to statements before it, where that says the same.
fn name_others(c: &mut Expr, out: &mut Vec<Stmt>, again: &[String]) {
    let mut found: Vec<(String, Expr)> = Vec::new();
    walk_expr(
        c,
        &mut |e| {
            if let Some((name, of)) = given(e)
                && !again.contains(name)
            {
                let mut first = Vec::new();
                if before(c, name, &mut first) && stays(of, &first) {
                    found.push((name.clone(), of.clone()));
                }
            }
        },
        &mut |_| {},
    );
    for (name, of) in found {
        let Some(at) = declared(out, &name) else { continue };
        out.remove(at);
        rewrite(c, &mut |e| {
            let named = given(e).is_some_and(|(n, _)| *n == name);
            if named && let ExprKind::Is { e: tested, .. } = &mut e.kind {
                **tested = make(of.ty.clone(), of.line, ExprKind::Local(name.clone()));
            }
        });
        let kind = StmtKind::Let { name, ty: of.ty.clone(), init: Some(of) };
        out.push(Stmt { line: c.line, kind });
    }
}

/// The name that a test gives, and the object that gets it.
fn given(e: &Expr) -> Option<(&String, &Expr)> {
    let ExprKind::Is { e: of, .. } = &e.kind else { return None };
    let ExprKind::Assign { target, value } = &of.kind else { return None };
    let ExprKind::Local(name) = &target.kind else { return None };
    Some((name, value))
}

/// Reads an object that a test names where it is, if it is always the same one there.
fn replaced(body: &mut Vec<Stmt>, again: &[String], fixed: &Fields) {
    let steady = |body: &[Stmt], mut e: &Expr| loop {
        e = match &e.kind {
            ExprKind::Field { obj, class, name } if fixed.contains(&(class.clone(), name.clone())) => obj,
            ExprKind::Cast(e) => e,
            ExprKind::This => return true,
            ExprKind::Local(n) => return !assigns(body, n),
            _ => return false,
        };
    };
    let mut found: HashMap<String, Expr> = HashMap::new();
    walk(
        body,
        &mut |e| {
            if let Some((name, of)) = given(e)
                && !again.contains(name)
                && steady(body, of)
            {
                found.insert(name.clone(), of.clone());
            }
        },
        &mut |_| {},
    );
    if found.is_empty() {
        return;
    }
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Is { e: of, .. } = &mut e.kind
            && let ExprKind::Assign { target, value } = &mut of.kind
            && matches!(&target.kind, ExprKind::Cast(_))
        {
            **of = take(value);
        } else if let ExprKind::Local(n) = &e.kind
            && let Some(of) = found.get(n)
        {
            e.kind = ExprKind::Cast(Box::new(of.clone()));
        }
    });
    without(body, &found);
}

/// The code without the names.
fn without(body: &mut Vec<Stmt>, names: &HashMap<String, Expr>) {
    body.retain(|s| !matches!(&s.kind, StmtKind::Let { name, init: None, .. } if names.contains_key(name)));
    for s in body {
        own_bodies(s, &mut |b| without(b, names));
        inner_bodies(s, &mut |b| without(b, names));
    }
}
