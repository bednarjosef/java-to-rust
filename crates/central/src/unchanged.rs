//! What nothing changes once the program has started. A table that is worked out for a static, and only
//! read from then on, needs no place in what the functions of the program share: it is a `static` of
//! Rust, which is worked out when it is first asked for.

use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches;
use hashbrown::HashSet;

/// The containers that something changes after the statics have their values, by their nodes.
pub fn changed_later(p: &Closed, f: &Facts) -> HashSet<u32> {
    let mut out = HashSet::new();
    let mut later: Vec<MethodKey> = vec![p.entry.clone()];
    later.extend(p.unsaid().cloned());
    // The functions that are made at the start run later, and so does the code between the statics: it
    // is not part of the value of one.
    let mut start: Vec<MethodKey> = Vec::new();
    // What makes the value of one can change another one, which it names: `best.put(name, 0)`.
    let (mut worked_on, mut named): (HashSet<u32>, HashSet<u32>) = Default::default();
    for s in &p.statics {
        let Some(init) = &s.init else { continue };
        let body = [Stmt { line: init.line, kind: StmtKind::Expr(init.clone()) }];
        start.extend(touches::calls_later(p, &body));
        if s.ty == Type::Void {
            changed_in(f, &body, &mut out);
            later.extend(touches::calls_later(p, &body));
        } else {
            functions_in(p, f, &body, &mut later, &mut out);
            changed_in(f, &body, &mut worked_on);
            statics_in(p, f, &body, &mut named);
        }
    }
    let body = |k: &MethodKey| p.methods.get(k).and_then(|m| m.body.as_deref()).unwrap_or_default();
    let mut seen: HashSet<MethodKey> = HashSet::new();
    while let Some(k) = start.pop() {
        if seen.insert(k.clone()) {
            functions_in(p, f, body(&k), &mut later, &mut out);
            changed_in(f, body(&k), &mut worked_on);
            statics_in(p, f, body(&k), &mut named);
            start.extend(touches::calls_later(p, body(&k)));
        }
    }
    out.extend(worked_on.intersection(&named));
    seen.clear();
    while let Some(k) = later.pop() {
        if seen.insert(k.clone()) {
            changed_in(f, body(&k), &mut out);
            later.extend(touches::calls_later(p, body(&k)));
        }
    }
    out
}

/// What the functions that are written in `body` change and call.
fn functions_in(
    p: &Closed,
    f: &Facts,
    body: &[Stmt],
    calls: &mut Vec<MethodKey>,
    changed: &mut HashSet<u32>,
) {
    let mut see = |e: &Expr| {
        if let ExprKind::Lambda { body, .. } = &e.kind {
            changed_in(f, body, changed);
            calls.extend(touches::calls_later(p, body));
        }
    };
    walk(body, &mut see, &mut |_| {});
}

/// The containers in the statics that `body` names, but for those that it only looks into there.
fn statics_in(p: &Closed, f: &Facts, body: &[Stmt], out: &mut HashSet<u32>) {
    let is_static = |e: &Expr| matches!(e.kind, ExprKind::Static { .. });
    let mut looks: HashSet<ExprId> = HashSet::new();
    let mut look = |e: &Expr| {
        if is_static(e) && !f.writes.contains(&e.id) {
            looks.insert(e.id);
        }
    };
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Op(_, args) => args.first().into_iter().for_each(&mut look),
            ExprKind::Index { array, .. } => look(array),
            _ => {}
        },
        &mut |_| {},
    );
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Each { over, .. } = &s.kind {
            look(over);
        }
    });
    let mut see = |e: &Expr| {
        let Some(ty) = f.exprs.get(e.id as usize).copied().flatten().filter(|_| is_static(e)) else { return };
        let mut inside = HashSet::new();
        containers(p, f, ty, &mut inside, &mut Vec::new());
        if looks.contains(&e.id) {
            container(f, e).into_iter().for_each(|n| _ = inside.remove(&n));
        }
        out.extend(inside);
    };
    walk(body, &mut see, &mut |_| {});
}

/// The containers that a value of the type is or has in it.
fn containers(p: &Closed, f: &Facts, ty: Ty, out: &mut HashSet<u32>, seen: &mut Vec<String>) {
    match f.shape(ty) {
        Shape::Prim(_) | Shape::Str | Shape::Fn => {}
        Shape::Class(c) => {
            for (k, class) in p.classes.iter().filter(|(k, _)| p.extends(k, c) || p.extends(c, k)) {
                if seen.contains(k) {
                    continue;
                }
                seen.push(k.clone());
                for x in class.fields.iter().filter(|x| !x.is_static) {
                    if let Some(t) = f.fields.get(&(k.clone(), x.name.clone())) {
                        containers(p, f, *t, out, seen);
                    }
                }
            }
        }
        _ => {
            if out.insert(f.root(ty.node)) {
                f.node(ty).args.iter().for_each(|t| containers(p, f, *t, out, seen));
            }
        }
    }
}

/// The containers that `body` changes itself, but for those that it has just made.
fn changed_in(f: &Facts, body: &[Stmt], out: &mut HashSet<u32>) {
    let (mut own, mut names): (HashSet<&str>, HashSet<&str>) = Default::default();
    walk(body, &mut |_| {}, &mut |s| {
        let StmtKind::Let { name, init, .. } = &s.kind else { return };
        if !names.insert(name) {
            // The other variable of the name can be another container.
            own.remove(name.as_str());
        } else if init.as_ref().is_some_and(touches::fresh) && !assigns(body, name) {
            own.insert(name);
        }
    });
    let mut see = |e: &Expr| match &e.kind {
        // Which container that is, nothing says here.
        ExprKind::Op(name, _) if matches!(name.as_str(), "iter.set" | "iter.remove" | "entry.set") => {
            out.extend((0..f.nodes.len() as u32).map(|n| f.root(n)));
        }
        ExprKind::Local(n) if own.contains(n.as_str()) => {}
        _ if f.writes.contains(&e.id) => out.extend(container(f, e)),
        _ => {}
    };
    walk(body, &mut see, &mut |_| {});
}

/// The node of the container that `e` gives, if it is one.
fn container(f: &Facts, e: &Expr) -> Option<u32> {
    let mut ty = f.exprs.get(e.id as usize).copied().flatten()?;
    while *f.shape(ty) == Shape::Opt {
        ty = f.arg(ty, 0);
    }
    Some(f.root(ty.node))
}
