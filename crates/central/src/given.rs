//! A constructor that copies the list it is given asks its callers for a list of its own instead:
//! `new Route(stops)` with `this.stops = List.copyOf(stops)` is `Route::new(stops)`, and only a
//! caller that goes on with its list copies it.

use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// The copy that a constructor makes of one of its parameters.
struct Copy {
    op: String,
    ty: Type,
}

/// The program with such constructors, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut copies: BTreeMap<MethodKey, BTreeMap<usize, Copy>> = BTreeMap::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let body = m.body.as_deref().unwrap_or_default();
        for (i, param) in m.params.iter().enumerate() {
            let known = f.locals.get(&(k.clone(), param.name.clone())).is_some_and(|t| !f.null(*t));
            if known && let Some(copy) = copied(body, &param.name) {
                copies.entry(k.clone()).or_default().insert(i, copy);
            }
        }
    }
    if copies.is_empty() {
        return None;
    }
    let returned = returned(p);
    // Fields of a record that hold nothing but such copies of lists that never change.
    let frozen: HashSet<(String, String)> = copies
        .iter()
        .filter(|(k, _)| p.classes.get(&k.0).is_some_and(|c| c.kind == ClassKind::Record))
        .flat_map(|(k, all)| {
            let params = &p.methods[k].params;
            let of = all.iter().filter(|(_, c)| c.op.contains("frozen"));
            of.map(|(i, _)| (k.0.clone(), params[*i].name.split('#').next().unwrap_or_default().to_string()))
        })
        .collect();
    each(p, &mut |e| {
        let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty) else { return };
        let Some(all) = copies.get_mut(&(c.clone(), ctor.clone())) else { return };
        all.retain(|i, _| {
            let later = &args[i + 1..];
            later.iter().all(pure) || !changes(p, &returned, &args[*i], later, 0)
        });
    });
    let mut leave = |class: &str, ctor: &str| _ = copies.remove(&(class.to_string(), ctor.to_string()));
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                leave(c, ctor);
            }
        });
    }
    for (name, c) in &p.classes {
        c.constants.iter().for_each(|k| leave(k.class.as_ref().unwrap_or(name), &k.ctor));
    }
    copies.retain(|_, all| !all.is_empty());
    if copies.is_empty() {
        return None;
    }
    let mut out = p.clone();
    for (k, all) in &copies {
        let m = out.methods.get_mut(k).expect("a constructor");
        for (i, copy) in all {
            m.params[*i].ty = copy.ty.clone();
            let name = m.params[*i].name.clone();
            rewrite_stmts(m.body.as_mut().expect("a body"), &mut |e| {
                // From the inside out: the copy first, and then the test around it.
                let of = match &e.kind {
                    ExprKind::Cond { c, t, e } if tests(c, &name) => [t, e]
                        .into_iter()
                        .find(|e| matches!(&e.kind, ExprKind::Local(n) if *n == name))
                        .cloned(),
                    _ => copy_of(e, &name).cloned().map(Box::new),
                };
                if let Some(of) = of {
                    *e = Expr { ty: copy.ty.clone(), ..*of };
                }
            });
            one_name(m.body.as_mut().expect("a body"), &name);
        }
    }
    let mut hand = |e: &mut Expr| {
        let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&mut e.kind, &e.ty) else { return };
        for (i, copy) in copies.get(&(c.clone(), ctor.clone())).into_iter().flatten() {
            let a = &mut args[*i];
            let same = copy.op.contains("frozen")
                && matches!(&a.kind, ExprKind::Field { class, name, .. } if frozen.contains(&(class.clone(), name.clone())));
            if !same {
                let of = std::mem::replace(
                    a,
                    Expr { id: 0, ty: copy.ty.clone(), line: a.line, kind: ExprKind::Null },
                );
                a.kind = ExprKind::Op(copy.op.clone(), vec![of]);
            }
        }
    };
    for m in out.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut hand);
    }
    out.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut hand));
    for k in out.classes.values_mut().flat_map(|c| &mut c.constants) {
        k.args.iter_mut().for_each(|e| rewrite(e, &mut hand));
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// `let y = x;`, where nothing else asks for `x`, is `x` by its own name.
fn one_name(body: &mut Vec<Stmt>, name: &str) {
    let is = |s: &Stmt| matches!(&s.kind, StmtKind::Let { init: Some(Expr { kind: ExprKind::Local(n), .. }), .. } if n == name);
    let Some(at) = body.iter().position(is) else { return };
    let StmtKind::Let { name: other, .. } = body.remove(at).kind else { unreachable!("a declaration") };
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Local(n) = &mut e.kind
            && *n == other
        {
            *n = name.to_string();
        }
    });
}

/// Every expression of the program.
fn each<'a>(p: &'a Closed, f: &mut dyn FnMut(&'a Expr)) {
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), f, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, f, &mut |_| {}));
    for k in p.classes.values().flat_map(|c| &c.constants) {
        k.args.iter().for_each(|e| walk_expr(e, f, &mut |_| {}));
    }
}

/// `x == null` or `x != null`.
fn tests(c: &Expr, name: &str) -> bool {
    matches!(&c.kind, ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r }
        if matches!(&l.kind, ExprKind::Local(n) if n == name) && matches!(r.kind, ExprKind::Null))
}

/// The parameter in `List.copyOf(x)`, or in `x == null ? List.of() : List.copyOf(x)`.
fn copy_of<'a>(e: &'a Expr, name: &str) -> Option<&'a Expr> {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    match &e.kind {
        ExprKind::Op(op, args)
            if matches!(op.as_str(), "list.copy" | "list.frozen_copy" | "map.frozen_copy") =>
        {
            args.first().filter(|a| is(a))
        }
        ExprKind::Cond { c, t, e } if tests(c, name) => {
            copy_of(if matches!(c.kind, ExprKind::Binary { op: BinOp::Eq, .. }) { e } else { t }, name)
        }
        _ => None,
    }
}

/// The copy of the parameter, if that is all that the constructor does with it.
fn copied(body: &[Stmt], name: &str) -> Option<Copy> {
    let mut uses = 0;
    let mut found: Vec<(usize, Copy)> = Vec::new();
    walk(
        body,
        &mut |e| {
            uses += usize::from(matches!(&e.kind, ExprKind::Local(n) if n == name));
            if let Some(of) = copy_of(e, name) {
                let (whole, op) = match &e.kind {
                    ExprKind::Op(op, _) => (1, op.clone()),
                    _ => (2, String::new()),
                };
                if of.ty == e.ty {
                    found.push((whole, Copy { op, ty: e.ty.clone() }));
                }
            }
        },
        &mut |_| {},
    );
    let whole = found.iter().map(|(n, _)| *n).max()?;
    // The outer of two that belong together comes first.
    (whole == uses && found.len() == whole).then(|| found.pop().expect("a copy").1)
}

/// What the bodies of the methods return, where that is the value of a field.
fn returned(p: &Closed) -> HashMap<&MethodKey, Vec<&Expr>> {
    let mut out: HashMap<&MethodKey, Vec<&Expr>> = HashMap::new();
    for (k, m) in &p.methods {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Return(Some(e)) = &s.kind {
                out.entry(k).or_default().push(e);
            }
        });
    }
    out
}

/// Whether working out `later` can change the list that `e` is.
fn changes(
    p: &Closed,
    returned: &HashMap<&MethodKey, Vec<&Expr>>,
    e: &Expr,
    later: &[Expr],
    depth: u32,
) -> bool {
    match &e.kind {
        ExprKind::Local(n) => {
            let mut named = false;
            for l in later.iter().filter(|l| !pure(l)) {
                walk_expr(l, &mut |e| named |= matches!(&e.kind, ExprKind::Local(m) if m == n), &mut |_| {});
            }
            named
        }
        ExprKind::Field { class, name, .. } => {
            let fixed = |c: &Class| {
                c.kind == ClassKind::Record && c.fields.iter().any(|f| f.name == *name && f.is_final)
            };
            !p.classes.get(class).is_some_and(fixed)
        }
        ExprKind::Cond { t, e, .. } => {
            changes(p, returned, t, later, depth) || changes(p, returned, e, later, depth)
        }
        ExprKind::Cast(e) => changes(p, returned, e, later, depth),
        ExprKind::Call { class, method, .. } => {
            depth > 2
                || p.targets(class, method).into_iter().any(|(_, owner)| {
                    let all = returned.get(&(owner, method.clone())).into_iter().flatten();
                    all.into_iter().any(|e| {
                        !matches!(e.kind, ExprKind::Local(_)) && changes(p, returned, e, &[], depth + 1)
                    })
                })
        }
        ExprKind::Items(_) | ExprKind::New { .. } | ExprKind::NewArray(_) | ExprKind::Null => false,
        ExprKind::Op(op, _) => !["list.of", "list.new", "copy", "stream.", "str.", "array.to_list"]
            .iter()
            .any(|w| op.contains(w)),
        _ => true,
    }
}
