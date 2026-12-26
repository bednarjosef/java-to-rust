//! `if (this == other) return true;` in an `equals` whose other tests find an object equal to itself
//! as well: Rust has no use for it, and nothing has to know the object from a copy for its sake.

use crate::fill::same;
use crate::infer::pure;
use crate::ir::*;
use crate::simplify::{Of, expr, stmts};
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

/// Drops an `equals` and a `hashCode` that only say what every object does without them: that it is
/// equal to itself alone.
pub fn own(p: &mut Program) {
    let supers: HashMap<String, Vec<String>> = p
        .classes
        .iter()
        .map(|c| {
            let above = c
                .supers
                .iter()
                .filter_map(|t| if let Type::Class(n, _) = t { Some(n.clone()) } else { None });
            (c.name.clone(), above.collect())
        })
        .collect();
    let plain = |m: &Method| {
        let Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) = m.body.as_deref() else { return false };
        let this = |e: &Expr| matches!(e.kind, ExprKind::This);
        match (&e.kind, &m.params[..]) {
            (ExprKind::Binary { op: BinOp::Eq, l, r }, [other]) if m.name == EQUALS => {
                let given = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if *n == other.name);
                this(l) && given(r) || given(l) && this(r)
            }
            (ExprKind::Op(op, args), []) if m.name == HASH => op == "identity" && this(&args[0]),
            _ => false,
        }
    };
    let mut gone: HashSet<MethodKey> = HashSet::new();
    let mut says: HashSet<MethodKey> = HashSet::new();
    for c in &p.classes {
        for m in c.methods.iter().filter(|m| m.name == EQUALS || m.name == HASH) {
            let key = (c.name.clone(), m.name.clone());
            if plain(m) {
                gone.insert(key)
            } else {
                says.insert(key)
            };
        }
    }
    // It takes back what a class above says.
    gone.retain(|(class, name)| {
        let (mut above, mut at) = (vec![class], 0);
        while let Some(c) = above.get(at) {
            if says.contains(&(c.to_string(), name.clone())) {
                return false;
            }
            above.extend(supers.get(*c).into_iter().flatten());
            at += 1;
        }
        true
    });
    if gone.is_empty() {
        return;
    }
    for c in &mut p.classes {
        let name = c.name.clone();
        c.methods.retain(|m| !gone.contains(&(name.clone(), m.name.clone())));
        let codes = c.methods.iter_mut().filter_map(|m| m.body.as_mut());
        let mut ask = |e: &mut Expr| {
            let ExprKind::Call { class, method, recv, args, .. } = &mut e.kind else { return };
            if !gone.contains(&(class.clone(), method.clone())) {
                return;
            }
            let Some(of) = recv.take() else { return };
            let op = if method == EQUALS { "equals" } else { "hash" };
            let args = std::iter::once(*of).chain(std::mem::take(args)).collect();
            e.kind = ExprKind::Op(op.into(), args);
        };
        codes.for_each(|b| rewrite_stmts(b, &mut ask));
        c.fields.iter_mut().filter_map(|f| f.init.as_mut()).for_each(|e| rewrite(e, &mut ask));
    }
}

const EQUALS: &str = "equals/1";
const HASH: &str = "hashCode/0";

/// How many methods `equals` can ask in turn.
const DEPTH: u32 = 4;

/// Whether the method, an `equals`, finds an object equal to itself without asking whether it is it.
pub fn finds_itself(p: &Closed, k: &MethodKey, depth: u32) -> bool {
    let Some(Method { body: Some(body), params, .. }) = p.methods.get(k) else { return false };
    let [param] = &params[..] else { return false };
    let mut body = body.clone();
    let mut names: HashSet<String> = [param.name.clone()].into();
    walk(&body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
            && let ExprKind::Local(n) = &whole(e).kind
            && names.contains(n)
        {
            names.insert(name.clone());
        }
    });
    rewrite_stmts(&mut body, &mut |e| {
        // This is what must not be needed.
        if itself(e) {
            return;
        }
        match &mut e.kind {
            ExprKind::Local(n) if names.contains(n) => e.kind = ExprKind::This,
            ExprKind::Cast(of) if matches!(of.kind, ExprKind::This) => e.kind = ExprKind::This,
            ExprKind::Logic { and: false, l, r } if itself(l) => {
                let r = r.kind.clone();
                e.kind = r;
            }
            _ => {
                if let Some(known) = known(p, k, e, depth) {
                    e.kind = known;
                }
            }
        }
        expr(p, &BTreeSet::new(), Of::Equals, e);
    });
    stmts(&mut body);
    let Some((last, first)) = body.split_last() else { return false };
    matches!(&last.kind, StmtKind::Return(Some(Expr { kind: ExprKind::Bool(true), .. })))
        && first.iter().all(|s| nothing(s) || asks_itself(s))
}

/// What is found about two values that are the same one.
fn known(p: &Closed, k: &MethodKey, e: &Expr, depth: u32) -> Option<ExprKind> {
    let alike = |a: &Expr, b: &Expr| pure(a) && pure(b) && same(whole(a), whole(b));
    match &e.kind {
        ExprKind::Binary { op, l, r } if alike(l, r) => match op {
            BinOp::Eq | BinOp::Le | BinOp::Ge => Some(ExprKind::Bool(true)),
            BinOp::Ne | BinOp::Lt | BinOp::Gt => Some(ExprKind::Bool(false)),
            _ => None,
        },
        ExprKind::Op(name, args) => match (name.as_str(), &args[..]) {
            ("equals" | "array.equals", [a, b]) if alike(a, b) => Some(ExprKind::Bool(true)),
            ("compare", [a, b]) if alike(a, b) => Some(ExprKind::Int(0)),
            _ => None,
        },
        ExprKind::Is { e: of, class: Type::Class(c, _) } if matches!(of.kind, ExprKind::This) => {
            p.extends(&k.0, c).then_some(ExprKind::Bool(true))
        }
        ExprKind::Call { class, recv: Some(of), method, args, direct, .. }
            if method == "equals/1" && depth < DEPTH && alike(of, &args[0]) =>
        {
            let finds = |owner: String| finds_itself(p, &(owner, method.clone()), depth + 1);
            let all = match direct {
                true => p.implementation(class, method).is_some_and(finds),
                false => p.targets(class, method).into_iter().all(|(_, owner)| finds(owner)),
            };
            all.then_some(ExprKind::Bool(true))
        }
        _ => None,
    }
}

/// The value without casts.
fn whole(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(of) => whole(of),
        _ => e,
    }
}

/// Whether nothing comes of the statement but names.
fn nothing(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Let { init, .. } => init.as_ref().is_none_or(pure),
        StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } | StmtKind::Block(body) => {
            body.iter().all(nothing)
        }
        _ => false,
    }
}

/// `this == other`
fn itself(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Binary { op: BinOp::Eq, l, r }
        if matches!((&l.kind, &r.kind), (ExprKind::This, ExprKind::This)))
}

/// `if (this == other) return true;`
fn asks_itself(s: &Stmt) -> bool {
    let StmtKind::If { c, t, e } = &s.kind else { return false };
    let yes = matches!(
        &t[..],
        [Stmt { kind: StmtKind::Return(Some(Expr { kind: ExprKind::Bool(true), .. })), .. }]
    );
    itself(c) && yes && e.is_empty()
}
