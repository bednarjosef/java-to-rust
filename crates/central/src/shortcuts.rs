//! A test whether two names stand for the same object, before one that asks whether the objects are
//! equal: `a == b || a != null && a.equals(b)`, which every table with its own rows has. An object
//! equals itself, so that the second test alone says it, and Rust has no use for the first.

use crate::fill::same;
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::simplify::make;
use crate::specialize::Closed;

/// The program without such tests, if it has any.
pub fn improve(p: &Closed, facts: &Facts) -> Option<Closed> {
    let mut refusing = crate::simplify::refusing_null(p);
    refusing.retain(|c| looks(p, &(c.clone(), "equals/1".to_string()), 0));
    let known = Known { p, facts, refusing };
    let mut out: Option<Closed> = None;
    for (k, m) in &p.methods {
        let mut any = false;
        let found = std::cell::Cell::new(false);
        crate::ir::walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| any |= known.shorter(e).is_some(),
            &mut |s| found.set(found.get() || by_hand(s).is_some()),
        );
        if any || found.get() {
            let out = out.get_or_insert_with(|| p.clone());
            let body = out.methods.get_mut(k).and_then(|m| m.body.as_mut()).expect("it was walked");
            statements(body);
            rewrite_stmts(body, &mut |e| {
                if let Some(kind) = known.shorter(e) {
                    e.kind = kind;
                }
            });
        }
    }
    let mut out = out?;
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// `if (x == null) { if (y != null) return false; } else if (!x.equals(y)) return false;`, as some
/// editors write it, asks once.
fn statements(body: &mut [Stmt]) {
    for s in body {
        if let Some(kind) = by_hand(s) {
            s.kind = kind;
        }
        own_bodies(s, &mut |b| statements(b));
        inner_bodies(s, &mut |b| statements(b));
    }
}

fn by_hand(s: &Stmt) -> Option<StmtKind> {
    let StmtKind::If { c, t, e } = &s.kind else { return None };
    let x = missing(c, true)?;
    let [Stmt { kind: StmtKind::If { c: other, t: first, e: none }, .. }] = &t[..] else { return None };
    let y = missing(other, false)?;
    let [Stmt { kind: StmtKind::If { c: asks, t: second, e: no }, .. }] = &e[..] else { return None };
    let ExprKind::Unary { op: UnOp::Not, e: asks } = &asks.kind else { return None };
    let (of, with) = equal(asks)?;
    let gives = |body: &[Stmt]| match body {
        [Stmt { kind: StmtKind::Return(Some(Expr { kind: ExprKind::Bool(b), .. })), .. }] => Some(*b),
        _ => None,
    };
    let fits = none.is_empty()
        && no.is_empty()
        && gives(first).is_some()
        && gives(first) == gives(second)
        && pure(x)
        && pure(y)
        && same(x, of)
        && same(y, with);
    fits.then(|| {
        let equal = make(Type::Bool, s.line, ExprKind::Op("equals".into(), vec![x.clone(), y.clone()]));
        let c = make(Type::Bool, s.line, ExprKind::Unary { op: UnOp::Not, e: Box::new(equal) });
        StmtKind::If { c, t: first.clone(), e: Vec::new() }
    })
}

struct Known<'a> {
    p: &'a Closed,
    facts: &'a Facts,
    /// The classes whose `equals` says that nothing is equal to `null`, and does nothing else.
    refusing: std::collections::BTreeSet<String>,
}

impl Known<'_> {
    fn shorter(&self, e: &Expr) -> Option<ExprKind> {
        shorter(e, self.facts).or_else(|| self.maybe(e))
    }

    /// `x.equals(y)` where `x` is there asks what `Objects.equals(x, y)` does.
    fn maybe(&self, e: &Expr) -> Option<ExprKind> {
        let ExprKind::Call { method, recv: Some(recv), args, direct: false, .. } = &e.kind else {
            return None;
        };
        let Type::Class(c, _) = &recv.ty else { return None };
        let fits = method == "equals/1"
            && !matches!(recv.kind, ExprKind::This)
            && (matches!(&args[0].ty, Type::Class(other, _) if other == c)
                || matches!(args[0].kind, ExprKind::Null))
            && !self.facts.null(self.facts.of(recv))
            && self.p.targets(c, method).iter().all(|(_, owner)| self.refusing.contains(owner))
            && self.all_have(c);
        fits.then(|| ExprKind::Op("equals".into(), vec![(**recv).clone(), args[0].clone()]))
    }
}

impl Known<'_> {
    /// Whether each class that has to do with this one has an `equals` of its own.
    fn all_have(&self, class: &str) -> bool {
        let p = self.p;
        let mut near = vec![class.to_string()];
        let mut at = 0;
        while at < near.len() {
            let one = near[at].clone();
            let more = p.classes.keys().filter(|c| p.extends(c, &one) || p.extends(&one, c));
            let more: Vec<String> = more.filter(|c| !near.contains(c)).cloned().collect();
            near.extend(more);
            at += 1;
        }
        near.iter().filter(|c| p.created.contains(*c)).all(|c| p.implementation(c, "equals/1").is_some())
    }
}

/// Whether the method only looks at things.
fn looks(p: &Closed, k: &(String, String), depth: u32) -> bool {
    let Some(body) = p.methods.get(k).and_then(|m| m.body.as_deref()) else { return false };
    let fine = std::cell::Cell::new(depth < 4);
    walk(
        body,
        &mut |e| {
            let ok = match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    matches!(target.kind, ExprKind::Local(_))
                }
                ExprKind::Op(name, _) => {
                    !["out.", "err.", "in.", "sys.", "random", "thread"].iter().any(|s| name.starts_with(s))
                }
                ExprKind::Call { recv: Some(recv), method, .. } => {
                    let Type::Class(c, _) = &recv.ty else { return fine.set(false) };
                    depth < 4
                        && p.targets(c, method).into_iter().all(|(_, owner)| {
                            owner == k.0 && *method == k.1 || looks(p, &(owner, method.clone()), depth + 1)
                        })
                }
                ExprKind::Call { .. } | ExprKind::New { .. } => false,
                _ => true,
            };
            fine.set(fine.get() && ok);
        },
        &mut |s| {
            if matches!(s.kind, StmtKind::Throw(_) | StmtKind::Try { .. }) {
                fine.set(false);
            }
        },
    );
    fine.get()
}

/// `x == y || equal(x, y)` as `equal(x, y)`, and `x != y && !equal(x, y)` as `!equal(x, y)`.
fn shorter(e: &Expr, facts: &Facts) -> Option<ExprKind> {
    let ExprKind::Logic { and, l, r } = &e.kind else { return either(e) };
    if let Some(both) = both(e) {
        return Some(both);
    }
    // `more || x == y || equal(x, y)`
    if let ExprKind::Logic { and: before, l: more, r: first } = &l.kind
        && before == and
        && let Some(both) = one(*and, first, r, facts)
    {
        let both = Box::new(make(Type::Bool, e.line, both));
        return Some(ExprKind::Logic { and: *and, l: more.clone(), r: both });
    }
    one(*and, l, r, facts)
}

/// `x != null ? x.equals(y) : y == null`
fn either(e: &Expr) -> Option<ExprKind> {
    let ExprKind::Cond { c, t, e } = &e.kind else { return None };
    let (x, asks, other) = match missing(c, true) {
        Some(x) => (x, e, t),
        None => (missing(c, false)?, t, e),
    };
    let (of, with) = equal(asks)?;
    let y = missing(other, true)?;
    let fits = pure(x) && pure(y) && same(x, of) && same(y, with);
    fits.then(|| ExprKind::Op("equals".into(), vec![x.clone(), y.clone()]))
}

/// `x == null && y == null || x != null && x.equals(y)`
fn both(e: &Expr) -> Option<ExprKind> {
    let ExprKind::Logic { and: false, l, r } = &e.kind else { return None };
    let ExprKind::Logic { and: true, l: x, r: y } = &l.kind else { return None };
    let (x, y) = (missing(x, true)?, missing(y, true)?);
    let (guards, asks) = guarded(r, false);
    let (of, with) = equal(asks)?;
    let fits = pure(x)
        && pure(y)
        && (same(x, of) && same(y, with) || same(x, with) && same(y, of))
        && guards.iter().any(|g| same(g, of))
        && guards.iter().all(|g| same(g, of) || same(g, with))
        && !guards.is_empty();
    fits.then(|| ExprKind::Op("equals".into(), vec![x.clone(), y.clone()]))
}

/// What is tested for being there before the last test, `x != null && y != null && x.equals(y)`, and
/// that one; `not`: `x == null || y == null || !x.equals(y)`.
fn guarded(e: &Expr, not: bool) -> (Vec<&Expr>, &Expr) {
    if let ExprKind::Logic { and, l, r } = &e.kind
        && *and != not
    {
        let mut all = Vec::new();
        let mut at = &**l;
        while let ExprKind::Logic { and, l, r } = &at.kind
            && *and != not
            && let Some(g) = missing(r, not)
        {
            all.push(g);
            at = l;
        }
        if let Some(g) = missing(at, not) {
            all.push(g);
            return (all, r);
        }
    }
    (Vec::new(), e)
}

fn one(and: bool, first: &Expr, then: &Expr, facts: &Facts) -> Option<ExprKind> {
    let (x, y) = identical(first, and)?;
    let (guards, asks) = guarded(then, and);
    let asks = match &asks.kind {
        ExprKind::Unary { op: UnOp::Not, e } if and => &**e,
        _ if and => return None,
        _ => asks,
    };
    let (of, with) = equal(asks)?;
    let named = [named(x)?, named(y)?];
    let of_both = |a: &Expr, b: &Expr| same(named[0], a) && same(named[1], b);
    if !(of_both(of, with) || of_both(with, of)) || !guards.iter().all(|g| same(g, of) || same(g, with)) {
        return None;
    }
    let there = guards.iter().any(|g| same(g, of));
    if !guards.is_empty() && !there {
        return None;
    }
    let line = then.line;
    let bool = |kind| make(Type::Bool, line, kind);
    let not = |e: Expr| if and { ExprKind::Unary { op: UnOp::Not, e: Box::new(e) } } else { e.kind };
    if there {
        return Some(not(bool(ExprKind::Op("equals".into(), vec![x.clone(), y.clone()]))));
    }
    if !pure(x) || !pure(y) {
        return None;
    }
    if !facts.null(facts.of(of)) {
        return Some(then.kind.clone());
    }
    // Both can be missing, which the test for the same object finds.
    let none = |e: &Expr| {
        let null = Box::new(make(Type::Null, line, ExprKind::Null));
        let op = if and { BinOp::Ne } else { BinOp::Eq };
        Box::new(bool(ExprKind::Binary { op, l: Box::new(e.clone()), r: null }))
    };
    let neither = bool(ExprKind::Logic { and: !and, l: none(x), r: none(y) });
    Some(ExprKind::Logic { and, l: Box::new(neither), r: Box::new(then.clone()) })
}

/// The two that `x == y` asks of whether they are one object; `not`: that `x != y` does.
fn identical(e: &Expr, not: bool) -> Option<(&Expr, &Expr)> {
    let op = if not { BinOp::Ne } else { BinOp::Eq };
    match &e.kind {
        ExprKind::Binary { op: o, l, r } if *o == op && object(&l.ty) && object(&r.ty) => Some((l, r)),
        // Texts are compared by what they say in the first place.
        ExprKind::Op(name, args) if !not && name == "equals" => Some((&args[0], &args[1])),
        ExprKind::Unary { op: UnOp::Not, e } if not => match &e.kind {
            ExprKind::Op(name, args) if name == "equals" => Some((&args[0], &args[1])),
            _ => None,
        },
        _ => None,
    }
}

fn object(t: &Type) -> bool {
    !t.is_prim() && *t != Type::Null
}

/// What `e != null` tests, or, for `is`, `e == null`.
fn missing(e: &Expr, is: bool) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Binary { op, l, r }
            if *op == if is { BinOp::Eq } else { BinOp::Ne } && matches!(r.kind, ExprKind::Null) =>
        {
            Some(l)
        }
        _ => None,
    }
}

/// The two that are asked whether they are equal.
fn equal(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "equals" => Some((&args[0], &args[1])),
        ExprKind::Call { method, recv: Some(recv), args, .. } if method == "equals/1" => {
            Some((recv, &args[0]))
        }
        _ => None,
    }
}

/// The name that an operand goes by afterwards: `k` for `k = e.key`.
fn named(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Assign { target, .. } if matches!(target.kind, ExprKind::Local(_)) => Some(target),
        _ => pure(e).then_some(e),
    }
}
