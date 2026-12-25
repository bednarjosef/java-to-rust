//! Small sets that are written out once and only asked whether they have something are lists:
//! `const KEYWORDS: [&str; 4]`, and `KEYWORDS.contains(&word)`. Looking through a few values is
//! quicker than hashing one, and nothing has to be made when the program starts.

use crate::ir::{Expr, ExprKind, Type, rewrite, rewrite_stmts, walk, walk_expr};
use crate::specialize::Closed;
use std::collections::HashMap;

/// How many values such a list has at most.
const FEW: usize = 24;

type Name = (String, String);

/// Whether a list answers the same as a set.
fn asks(op: &str) -> bool {
    matches!(op, "has" | "len" | "is_empty")
}

/// The values of a set that is written out.
fn values(e: &Expr) -> Option<&Vec<Expr>> {
    let ExprKind::Op(op, args) = &e.kind else { return None };
    match (op.as_str(), &args[..]) {
        ("set.of" | "set.with" | "set.enum_of", _) => Some(args),
        ("set.copy_hash" | "set.frozen_copy", [from]) => match &from.kind {
            ExprKind::Op(op, items) if matches!(op.as_str(), "list.of" | "set.of") => Some(items),
            ExprKind::Op(op, args) if op == "array.to_list" => match &args[..] {
                [Expr { kind: ExprKind::Items(items), .. }] => Some(items),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

pub fn improve(p: &mut Closed) {
    let mut sets: HashMap<Name, (usize, usize)> = HashMap::new();
    for s in p.statics.iter().filter(|s| matches!(s.ty, Type::Set(_))) {
        if let Some(items) = s.init.as_ref().and_then(values)
            && (1..=FEW).contains(&items.len())
            && items.iter().all(plain)
        {
            sets.insert((s.class.clone(), s.name.clone()), (0, 0));
        }
    }
    if sets.is_empty() {
        return;
    }
    // How often each is named, and how often to be asked for what a list knows.
    let mut see = |e: &Expr| match &e.kind {
        ExprKind::Static { class, name } => {
            if let Some((all, _)) = sets.get_mut(&(class.clone(), name.clone())) {
                *all += 1;
            }
        }
        ExprKind::Op(op, args) if asks(op) => {
            if let ExprKind::Static { class, name } = &args[0].kind
                && let Some((_, asked)) = sets.get_mut(&(class.clone(), name.clone()))
            {
                *asked += 1;
            }
        }
        _ => {}
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(init, &mut see, &mut |_| {});
    }
    sets.retain(|_, (all, asked)| all == asked);
    let is_one = |class: &String, name: &String| sets.contains_key(&(class.clone(), name.clone()));
    let mut change = |e: &mut Expr| {
        if let ExprKind::Op(op, args) = &mut e.kind
            && asks(op)
            && let ExprKind::Static { class, name } = &args[0].kind
            && is_one(class, name)
        {
            to_list(&mut args[0].ty);
        }
    };
    for m in p.methods.values_mut() {
        if let Some(body) = &mut m.body {
            rewrite_stmts(body, &mut change);
        }
    }
    for s in &mut p.statics {
        if let Some(init) = &mut s.init {
            rewrite(init, &mut change);
            if is_one(&s.class, &s.name) {
                to_list(&mut s.ty);
                to_list(&mut init.ty);
                let items = values(init).cloned().unwrap_or_default();
                init.kind = ExprKind::Op("list.of".into(), items);
            }
        }
    }
}

fn to_list(ty: &mut Type) {
    if let Type::Set(elem) = ty {
        *ty = Type::List(std::mem::replace(elem, Box::new(Type::Void)));
    }
}

/// Whether the expression is a number, a text or the like, written out.
fn plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) => plain(e),
        _ => false,
    }
}
