//! Functions that are kept somewhere and capture nothing: `fn(i32) -> i32`, a plain value, where a
//! closure that captures needs an `Rc<dyn Fn(i32) -> i32>`.

use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// The kinds of the functions, by their nodes, that a container or a field has and none of which
/// captures anything.
pub fn find(p: &Closed, f: &Facts) -> HashSet<u32> {
    let mut kept: HashSet<u32> = HashSet::new();
    let mut see = |t: Ty| {
        if *f.shape(t) == Shape::Fn {
            kept.insert(f.root(t.node));
        }
    };
    f.fields.values().chain(f.statics.values()).chain(f.returns.values()).for_each(|t| see(*t));
    let holds = [Shape::List, Shape::Array, Shape::Map, Shape::Set, Shape::Deque, Shape::Opt];
    let nodes = (0..f.nodes.len() as u32).filter(|n| f.root(*n) == *n).map(|n| &f.nodes[n as usize]);
    nodes.filter(|n| holds.contains(&n.shape)).flat_map(|n| &n.args).for_each(|t| see(*t));
    if kept.is_empty() {
        return kept;
    }
    let mut look = |e: &Expr| {
        let made = matches!(&e.kind, ExprKind::Lambda { .. }) || put_together(e).is_some();
        if made
            && keeps(e)
            && let Some(t) = f.exprs.get(e.id as usize).copied().flatten()
        {
            kept.remove(&f.root(t.node));
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    kept
}

/// The others that a function is put together from.
fn put_together(e: &Expr) -> Option<&[Expr]> {
    match &e.kind {
        ExprKind::Op(name, args) if name.starts_with("fn.") || name.starts_with("cmp.") => Some(args),
        _ => None,
    }
}

/// Whether the function that is made here has something with it.
fn keeps(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lambda { params, body, .. } => captures(params, body),
        ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Bool(_) => false,
        _ => put_together(e).is_none_or(|args| args.iter().any(keeps)),
    }
}

/// Whether a function with this body uses something from around it.
pub fn captures(params: &[Param], body: &[Stmt]) -> bool {
    let own = crate::handed::names(params, body);
    let mut found = false;
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => found |= !own.contains(n),
            ExprKind::This => found = true,
            _ => {}
        },
        &mut |_| {},
    );
    found
}
