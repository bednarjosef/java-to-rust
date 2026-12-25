//! Classes that the program has no objects of. A list of listeners is always empty where nothing in
//! the program is one: loops over it do nothing, and what they were told of need not be worked out.

use crate::infer::pure;
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// Takes away what is only done for objects that there are none of; says whether there was anything.
pub fn without(p: &mut Closed) -> bool {
    let nobody = nobody(p);
    if nobody.is_empty() {
        return false;
    }
    let mut found = false;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        found |= loops(body, &nobody);
        rewrite_stmts(body, &mut |e| {
            if let Some(always) = always(e, &nobody) {
                e.kind = always;
                found = true;
            }
        });
    }
    found
}

/// The classes that nothing in the program is an object of.
fn nobody(p: &Closed) -> HashSet<String> {
    let mut there: HashSet<&str> = p.created.iter().map(String::as_str).collect();
    there.extend(p.failures.values().map(String::as_str));
    there.extend(p.classes.iter().filter(|(_, c)| !c.constants.is_empty()).map(|(n, _)| n.as_str()));
    let mut look = |e: &Expr| {
        if let (ExprKind::Lambda { .. } | ExprKind::New { .. } | ExprKind::Enum { .. }, Type::Class(c, _)) =
            (&e.kind, &e.ty)
            && let Some((name, _)) = p.classes.get_key_value(c)
        {
            there.insert(name);
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    let mut some: HashSet<&str> = HashSet::new();
    for c in there {
        some.extend(p.all_supers(c));
    }
    let kinds = |c: &Class| matches!(c.kind, ClassKind::Class | ClassKind::Interface);
    // An `Origin<?>` can be an `Origin<Reader>`.
    let source = |n: &str| p.kinds.get(n).map(|(source, _)| source.as_str());
    let sources: HashSet<&str> = some.iter().filter_map(|n| source(n)).collect();
    let none = |n: &str| !some.contains(n) && !source(n).is_some_and(|of| sources.contains(of));
    p.classes.iter().filter(|(n, c)| kinds(c) && none(n)).map(|(n, _)| n.clone()).collect()
}

/// Whether there is no value of the type but the missing one.
fn hollow(t: &Type, nobody: &HashSet<String>) -> bool {
    match t {
        Type::Class(c, _) => nobody.contains(c),
        Type::Entry(k, v) => hollow(k, nobody) || hollow(v, nobody),
        _ => false,
    }
}

/// Whether a container can only be empty.
fn empty(t: &Type, nobody: &HashSet<String>) -> bool {
    match t {
        Type::List(t) | Type::Set(t) => hollow(t, nobody),
        Type::Map(k, v) => hollow(k, nobody) || hollow(v, nobody),
        _ => false,
    }
}

fn always(e: &Expr, nobody: &HashSet<String>) -> Option<ExprKind> {
    match &e.kind {
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
            let of = match (&l.kind, &r.kind) {
                (ExprKind::Null, _) => r,
                (_, ExprKind::Null) => l,
                _ => return None,
            };
            (hollow(&of.ty, nobody) && pure(of)).then_some(ExprKind::Bool(*op == BinOp::Eq))
        }
        ExprKind::Op(name, args) => {
            args.first().filter(|of| empty(&of.ty, nobody) && still(of))?;
            match name.as_str() {
                "is_empty" => Some(ExprKind::Bool(true)),
                "len" => Some(ExprKind::Int(0)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether working out the container does nothing else: the entries of a map, a copy of a list.
fn still(e: &Expr) -> bool {
    let holds = |e: &Expr| matches!(e.ty, Type::List(_) | Type::Set(_) | Type::Map(..));
    pure(e)
        || matches!(&e.kind, ExprKind::Op(name, args)
            if !crate::touches::changes(name) && args.iter().all(|a| holds(a) && still(a)))
}

/// Takes the loops over such containers away.
fn loops(body: &mut Vec<Stmt>, nobody: &HashSet<String>) -> bool {
    let mut found = false;
    body.retain_mut(|s| {
        let StmtKind::Each { over, .. } = &s.kind else { return true };
        if !empty(&over.ty, nobody) {
            return true;
        }
        found = true;
        if still(over) {
            return false;
        }
        s.kind = StmtKind::Expr(over.clone());
        true
    });
    for s in body {
        own_bodies(s, &mut |b| found |= loops(b, nobody));
        inner_bodies(s, &mut |b| found |= loops(b, nobody));
    }
    found
}
