//! Type parameters that say nothing of what a class is: `class Key<T> {}`, whose `T` is only there for
//! the methods that take one. In Rust each kind of `T` would be a struct of its own, and no map could
//! have keys of several, so the class goes without them.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Program) {
    let mut open: HashMap<String, Vec<bool>> = HashMap::new();
    for c in p.classes.iter().filter(|c| !c.params.is_empty()) {
        open.insert(c.name.clone(), vec![true; c.params.len()]);
    }
    if open.is_empty() {
        return;
    }
    let mut changed = true;
    while std::mem::take(&mut changed) {
        for i in 0..p.classes.len() {
            let mut used = HashSet::new();
            class_types(&mut p.classes[i], &mut |t| names(t, &open, &mut used));
            let c = &p.classes[i];
            let Some(is) = open.get_mut(&c.name) else { continue };
            for (_, is) in c.params.iter().zip(is).filter(|(n, is)| **is && used.contains(*n)) {
                (*is, changed) = (false, true);
            }
        }
    }
    open.retain(|_, is| is.contains(&true));
    if open.is_empty() {
        return;
    }
    for c in &mut p.classes {
        if let Some(is) = open.get(&c.name) {
            let mut is = is.iter();
            c.params.retain(|_| !is.next().expect("one for each"));
        }
        class_types(c, &mut |t| *t = without(t, &open));
    }
}

/// The type variables in the type, but for those in the place of one that says nothing.
fn names(t: &Type, open: &HashMap<String, Vec<bool>>, used: &mut HashSet<String>) {
    match t {
        Type::Var(n) => {
            used.insert(n.clone());
        }
        Type::Class(c, args) => {
            let is = open.get(c).filter(|is| is.len() == args.len());
            for (i, a) in args.iter().enumerate() {
                if !is.is_some_and(|is| is[i]) {
                    names(a, open, used);
                }
            }
        }
        t => t.parts().iter().for_each(|t| names(t, open, used)),
    }
}

fn without(t: &Type, open: &HashMap<String, Vec<bool>>) -> Type {
    match t {
        Type::Class(c, args) if open.get(c).is_some_and(|is| is.len() == args.len()) => {
            let kept = args.iter().zip(&open[c]).filter(|(_, is)| !**is);
            Type::Class(c.clone(), kept.map(|(a, _)| without(a, open)).collect())
        }
        t => t.map(&mut |t| without(t, open)),
    }
}

/// Calls `f` on each type that the class's code has.
pub fn class_types(c: &mut Class, f: &mut dyn FnMut(&mut Type)) {
    c.supers.iter_mut().for_each(&mut *f);
    for x in &mut c.fields {
        f(&mut x.ty);
        x.init.iter_mut().for_each(|e| rewrite(e, &mut |e| expr_types(e, f)));
    }
    c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut |e| expr_types(e, f)));
    c.methods.iter_mut().for_each(|m| method_types(m, f));
}

/// Calls `f` on each type that the method has.
pub fn method_types(m: &mut Method, f: &mut dyn FnMut(&mut Type)) {
    f(&mut m.ret);
    m.params.iter_mut().for_each(|q| f(&mut q.ty));
    if let Some(body) = &mut m.body {
        rewrite_stmts(body, &mut |e| expr_types(e, f));
        stmt_types(body, f);
    }
}

/// The types of the statements themselves, and of those in the functions and switches in them.
fn stmt_types(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Type)) {
    for s in body {
        match &mut s.kind {
            StmtKind::Let { ty, .. } | StmtKind::Each { ty, .. } | StmtKind::Construct { on: ty, .. } => {
                f(ty)
            }
            StmtKind::Try { resources, catches, .. } => {
                resources.iter_mut().for_each(|r| f(&mut r.ty));
                catches.iter_mut().for_each(|c| f(&mut c.ty));
            }
            _ => {}
        }
        inner_bodies(s, &mut |b| stmt_types(b, f));
        own_bodies(s, &mut |b| stmt_types(b, f));
    }
}

pub fn expr_types(e: &mut Expr, f: &mut dyn FnMut(&mut Type)) {
    f(&mut e.ty);
    match &mut e.kind {
        ExprKind::Is { class, .. } => f(class),
        ExprKind::Call { on, targs, .. } => on.iter_mut().chain(targs).for_each(f),
        ExprKind::Lambda { params, .. } => params.iter_mut().for_each(|q| f(&mut q.ty)),
        ExprKind::Match { arms, .. } => {
            arms.iter_mut().flat_map(|a| &mut a.pats).for_each(|p| pattern_types(p, f));
        }
        _ => {}
    }
}

fn pattern_types(p: &mut Pat, f: &mut dyn FnMut(&mut Type)) {
    match p {
        Pat::Type { class, .. } => f(class),
        Pat::Record { class, subs, .. } => {
            f(class);
            subs.iter_mut().for_each(|p| pattern_types(p, f));
        }
        _ => {}
    }
}
