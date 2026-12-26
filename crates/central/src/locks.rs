//! Objects that a program makes only to lock them. One thread needs no lock, and nothing is left of it
//! where the object is there for sure: in a field that starts with a new object and never gets anything
//! but another one.

use crate::dissolve::{constructs, drop_stmts, each_expr};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// A field of an object, or a static.
#[derive(PartialEq, Eq, Hash)]
struct Place {
    class: String,
    name: String,
    is_static: bool,
}

/// Takes away such locks; says whether there were any.
pub fn without(p: &mut Closed) -> bool {
    let mut locked: HashSet<Place> = HashSet::new();
    each_expr(p, &mut |e| locked.extend(lock(e)));
    if locked.is_empty() {
        return false;
    }
    for s in p.statics.iter().filter(|s| !s.init.as_ref().is_some_and(made)) {
        locked.retain(|at| !at.is_static || at.class != s.class || at.name != s.name);
    }
    each_expr(p, &mut |e| {
        if let ExprKind::Assign { target, value } = &e.kind
            && !made(value)
            && let Some(at) = place(target)
        {
            locked.remove(&at);
        }
    });
    let gives = |s: &Stmt, at: &Place| match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) => {
            is_own(target) && place(target).as_ref() == Some(at)
        }
        _ => constructs(s).is_some_and(|(class, _)| class == at.class),
    };
    for ((class, _), m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let body = m.body.as_deref().unwrap_or_default();
        locked.retain(|at| at.is_static || at.class != *class || body.iter().any(|s| gives(s, at)));
    }
    if locked.is_empty() {
        return false;
    }
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        drop_stmts(body, &|s| match &s.kind {
            StmtKind::Expr(e) => lock(e).filter(|at| locked.contains(at)).map(|_| None),
            _ => None,
        });
    }
    true
}

fn made(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::New { .. } | ExprKind::NewArray(_))
}

/// What the expression locks.
fn lock(e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "lock" => {
            place(&args[0]).filter(|at| at.is_static || is_own(&args[0]))
        }
        _ => None,
    }
}

/// Whether it is a field of the object whose method reads it.
fn is_own(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This))
}

fn place(e: &Expr) -> Option<Place> {
    let (class, name, is_static) = match &e.kind {
        ExprKind::Field { class, name, .. } => (class, name, false),
        ExprKind::Static { class, name } => (class, name, true),
        _ => return None,
    };
    Some(Place { class: class.clone(), name: name.clone(), is_static })
}
