//! Failures that are only handed on. A function that throws what it is given, so that the compiler
//! need not be told what that can be, is a `throw` where it is called; and to catch a failure only
//! to throw it again is not to catch it. Nor is there one to catch where nothing is done, or where the
//! failure is of a class that nothing fails with.

use crate::dissolve::Targets;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashSet;
use std::collections::BTreeMap;

/// Leaves both out; says whether there was anything.
pub fn thrown(p: &mut Closed) -> bool {
    let on: BTreeMap<MethodKey, (usize, bool)> =
        p.methods.iter().filter_map(|(k, m)| Some((k.clone(), hands_on(m, &p.needed)?))).collect();
    let targets = Targets::new(p);
    let caught = can_be_caught(p);
    // It fails too where there is nothing to throw.
    let mut needed = std::mem::take(&mut p.needed);
    let mut changed = false;
    for m in p.methods.values_mut() {
        if let Some(body) = &mut m.body {
            in_list(body, &targets, &on, &caught, &mut needed, &mut changed);
        }
    }
    p.needed = needed;
    changed
}

fn in_list(
    list: &mut Vec<Stmt>,
    targets: &Targets,
    on: &BTreeMap<MethodKey, (usize, bool)>,
    caught: &HashSet<String>,
    needed: &mut HashSet<ExprId>,
    changed: &mut bool,
) {
    let mut i = 0;
    while i < list.len() {
        own_bodies(&mut list[i], &mut |b| in_list(b, targets, on, caught, needed, changed));
        inner_bodies(&mut list[i], &mut |b| in_list(b, targets, on, caught, needed, changed));
        let s = &mut list[i];
        i += 1;
        match &mut s.kind {
            StmtKind::Throw(e) => {
                let Some(what) = given(targets, on, needed, e) else { continue };
                *e = what;
            }
            StmtKind::Expr(e) => {
                let Some(what) = given(targets, on, needed, e) else { continue };
                s.kind = StmtKind::Throw(what);
                list.truncate(i);
            }
            StmtKind::Try { resources, body, catches, last } => {
                // Nothing fails where nothing is done.
                if resources.is_empty() && body.is_empty() {
                    let last = std::mem::take(last);
                    list.splice(i - 1..i, last);
                    *changed = true;
                    continue;
                }
                let before = catches.len();
                catches.retain(|c| c.classes.iter().any(|k| caught.contains(k)));
                while catches.last().is_some_and(throws_on) {
                    catches.pop();
                }
                if resources.is_empty() && catches.is_empty() && last.is_empty() {
                    let body = std::mem::take(body);
                    list.splice(i - 1..i, body);
                } else if catches.len() == before {
                    continue;
                }
            }
            _ => continue,
        }
        *changed = true;
    }
}

/// The classes that a failure which the program makes, or something of the library, can be caught as.
fn can_be_caught(p: &Closed) -> HashSet<String> {
    let library = p.classes.iter().filter(|(name, c)| c.file.is_empty() && of_library(name));
    let mut out: HashSet<String> = library.map(|(name, _)| name.clone()).collect();
    let mut look = |e: &Expr| {
        if let (ExprKind::New { .. }, Type::Class(c, _)) = (&e.kind, &e.ty)
            && p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Exception)
        {
            out.extend(p.all_supers(c).into_iter().map(str::to_string));
        }
    };
    crate::dissolve::each_expr(p, &mut look);
    let first = p.classes.values().flat_map(|c| &c.fields).filter_map(|f| f.init.as_ref());
    first.for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    out
}

/// Whether something of the library can fail with it. A copy of an object is never refused.
fn of_library(class: &str) -> bool {
    class != "java.lang.CloneNotSupportedException"
}

/// Which of its parameters the method throws, if it does nothing else, and whether it needs it.
fn hands_on(m: &Method, needed: &HashSet<ExprId>) -> Option<(usize, bool)> {
    let (last, names) = m.body.as_deref()?.split_last()?;
    let StmtKind::Throw(e) = &last.kind else { return None };
    let mut needs = false;
    // The local that a value is, as whatever class.
    let mut local = |e: &Expr| {
        let mut e = e;
        needs |= needed.contains(&e.id);
        while let ExprKind::Cast(of) = &e.kind {
            e = of;
            needs |= needed.contains(&e.id);
        }
        if let ExprKind::Local(n) = &e.kind { Some(n.clone()) } else { None }
    };
    let mut thrown = local(e)?;
    // `E same = (E) e; throw same;`
    for s in names.iter().rev() {
        let StmtKind::Let { name, init: Some(init), .. } = &s.kind else { return None };
        let of = local(init)?;
        if *name == thrown {
            thrown = of;
        }
    }
    Some((m.params.iter().position(|q| q.name == thrown)?, needs))
}

/// What a call of such a method throws.
fn given(
    targets: &Targets,
    on: &BTreeMap<MethodKey, (usize, bool)>,
    needed: &mut HashSet<ExprId>,
    e: &Expr,
) -> Option<Expr> {
    let ExprKind::Call { recv, args, .. } = &e.kind else { return None };
    let to = targets.of(e);
    let [k] = &to[..] else { return None };
    let (which, needs) = *on.get(k)?;
    let idle = |(i, a): (usize, &Expr)| i == which || pure(a);
    if !recv.as_ref().is_none_or(|r| pure(r)) || !args.iter().enumerate().all(idle) {
        return None;
    }
    let what = args[which].clone();
    if needs {
        needed.insert(what.id);
    }
    Some(what)
}

fn throws_on(c: &Catch) -> bool {
    matches!(&c.body[..], [Stmt { kind: StmtKind::Throw(e), .. }] if matches!(&e.kind, ExprKind::Local(n) if *n == c.name))
}
