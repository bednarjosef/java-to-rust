//! Generic methods that only take a value of any kind for what the caller says it is: `<T> T
//! get(Key<T> key) { return (T) all.get(key); }`. A copy for each kind would do the same, up to that
//! cast, so there is one that gives the value as it has it, and who calls it makes it what it is.
//! What such a method is given and only keeps among values of any kind goes in as one of those.

use crate::ir::*;
use crate::phantom::method_types;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Program) {
    while step(p) {}
}

/// A type variable of the methods with a name: which of theirs it is, and what is taken for it.
struct Erased {
    at: usize,
    all: usize,
    by: Option<Type>,
}

fn step(p: &mut Program) -> bool {
    let found = found(p);
    if found.is_empty() {
        return false;
    }
    let mut calls = |e: &mut Expr| {
        let ExprKind::Call { method, targs, .. } = &mut e.kind else { return };
        let Some(erased) = found.get(&**method) else { return };
        if targs.len() == erased.all {
            targs.remove(erased.at);
        }
    };
    let mut kinds: HashMap<String, Type> = HashMap::new();
    for m in p.classes.iter().flat_map(|c| &c.methods) {
        if let Some(Erased { at, by: Some(by), .. }) = found.get(&m.name)
            && m.ret == Type::Var(m.tparams[*at].clone())
        {
            kinds.insert(m.name.clone(), by.clone());
        }
    }
    let mut results = |e: &mut Expr| {
        if let ExprKind::Call { method, .. } = &e.kind
            && let Some(by) = kinds.get(&**method)
            && e.ty != Type::Void
        {
            let (line, ty) = (e.line, std::mem::replace(&mut e.ty, by.clone()));
            let whole = std::mem::replace(e, Expr { id: 0, ty, line, kind: ExprKind::Null });
            e.kind = ExprKind::Cast(Box::new(whole));
        }
    };
    for c in &mut p.classes {
        let inits = c.fields.iter_mut().filter_map(|f| f.init.as_mut());
        inits.chain(c.constants.iter_mut().flat_map(|k| &mut k.args)).for_each(|e| {
            rewrite(e, &mut calls);
            rewrite(e, &mut results);
        });
        for m in &mut c.methods {
            if let Some(Erased { at, by, .. }) = found.get(&m.name) {
                let name = m.tparams.remove(*at);
                if let Some(by) = by {
                    method_types(m, &mut |t| *t = taken(t, &name, by));
                }
            }
            if let Some(body) = &mut m.body {
                rewrite_stmts(body, &mut calls);
                rewrite_stmts(body, &mut results);
                unused(body);
            }
        }
    }
    true
}

/// What nobody uses need not be made what it is.
fn unused(body: &mut Vec<Stmt>) {
    for s in body {
        if let StmtKind::Expr(e) = &mut s.kind
            && let ExprKind::Cast(call) = &mut e.kind
            && matches!(call.kind, ExprKind::Call { .. })
        {
            let call =
                std::mem::replace(&mut **call, Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null });
            *e = call;
        }
        inner_bodies(s, &mut unused);
        own_bodies(s, &mut unused);
    }
}

fn taken(t: &Type, name: &str, by: &Type) -> Type {
    match t {
        Type::Var(n) if n == name => by.clone(),
        t => t.map(&mut |t| taken(t, name, by)),
    }
}

fn mentions(t: &Type, name: &str) -> bool {
    matches!(t, Type::Var(n) if n == name) || t.parts().iter().any(|t| mentions(t, name))
}

/// One type variable for each name of methods that has such a one.
fn found(p: &mut Program) -> HashMap<String, Erased> {
    let mut named: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    for (i, c) in p.classes.iter().enumerate() {
        for (j, m) in c.methods.iter().enumerate().filter(|(_, m)| !m.tparams.is_empty()) {
            named.entry(m.name.clone()).or_default().push((i, j));
        }
    }
    let own: HashSet<String> = p.classes.iter().map(|c| c.name.clone()).collect();
    named.retain(|name, _| {
        let mut all = p
            .classes
            .iter()
            .flat_map(|c| c.methods.iter().map(move |m| (c, m)))
            .filter(|(_, m)| m.name == *name);
        // The library may ask for one of the name, and those of one name go together.
        let of = named_params(&all.clone().map(|(_, m)| m).collect::<Vec<_>>());
        of && all.all(|(c, _)| c.supers.iter().all(|s| matches!(s, Type::Class(n, _) if own.contains(n))))
    });
    let mut kinds: HashMap<String, Vec<HashSet<Type>>> = HashMap::new();
    let mut see = |e: &mut Expr| {
        if let ExprKind::Call { method, targs, .. } = &e.kind
            && named.contains_key(method)
        {
            let all = kinds.entry(method.clone()).or_default();
            all.resize_with(targs.len().max(all.len()), HashSet::new);
            targs.iter().zip(all).for_each(|(t, all)| {
                all.insert(t.clone());
            });
        }
    };
    for c in &mut p.classes {
        let inits = c.fields.iter_mut().filter_map(|f| f.init.as_mut());
        inits.chain(c.constants.iter_mut().flat_map(|k| &mut k.args)).for_each(|e| rewrite(e, &mut see));
        c.methods.iter_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, &mut see));
    }
    let mut out = HashMap::new();
    for (name, places) in named {
        let all = p.classes[places[0].0].methods[places[0].1].tparams.len();
        let several = |at: usize| {
            kinds
                .get(&name)
                .and_then(|k| k.get(at))
                .is_some_and(|k| k.len() > 1 || k.iter().any(|t| matches!(t, Type::Var(_))))
        };
        for at in 0..all {
            let mut by = Vec::new();
            let mut idle = true;
            let fine = places.iter().all(|&(i, j)| {
                let m = &mut p.classes[i].methods[j];
                let of = m.tparams[at].clone();
                let mut there = false;
                method_types(m, &mut |t| there |= mentions(t, &of));
                idle &= !there;
                !there || erasable(m, &of, &mut by)
            });
            by.dedup();
            let by = match &by[..] {
                _ if !fine => continue,
                [] if idle => None,
                [by] if several(at) => Some(by.clone()),
                _ => continue,
            };
            out.insert(name.clone(), Erased { at, all, by });
            break;
        }
    }
    out
}

/// Whether the pattern is for objects of the class that the variable stands for.
fn tells(p: &Pat, of: &str) -> bool {
    match p {
        Pat::Type { class, .. } => mentions(class, of),
        Pat::Record { class, subs, .. } => mentions(class, of) || subs.iter().any(|p| tells(p, of)),
        Pat::Default | Pat::Null | Pat::Const(_) => false,
    }
}

/// Whether the methods all have as many type variables.
fn named_params(all: &[&Method]) -> bool {
    all.iter().all(|m| m.tparams.len() == all[0].tparams.len())
}

/// Whether the method does the same for all that its type variable stands for. `by`: what it takes
/// for a value of that type, or keeps one as.
fn erasable(m: &mut Method, of: &str, by: &mut Vec<Type>) -> bool {
    let bare = |t: &Type| matches!(t, Type::Var(n) if n == of);
    let mut fine = true;
    method_types(m, &mut |t| fine &= bare(t) || !mentions(t, of));
    let Some(body) = &mut m.body else { return fine };
    let mut see = |e: &mut Expr| match &e.kind {
        ExprKind::Cast(from) if bare(&e.ty) && !bare(&from.ty) => match &from.ty {
            Type::Var(_) => fine = false,
            t => by.push(t.clone()),
        },
        ExprKind::Cast(from) if bare(&from.ty) && !bare(&e.ty) => fine &= e.ty == Type::Any,
        ExprKind::Op(_, args) => {
            let any = args.first().is_some_and(|a| a.ty.parts().contains(&Type::Any));
            if any && args[1..].iter().any(|a| bare(&a.ty)) {
                by.push(Type::Any);
            }
        }
        ExprKind::Assign { target, value } if target.ty == Type::Any && bare(&value.ty) => by.push(Type::Any),
        ExprKind::Call { targs, .. } => fine &= !targs.iter().any(|t| mentions(t, of)),
        // Which class an object is of is another question for each of the kinds.
        ExprKind::Is { class, .. } => fine &= !mentions(class, of),
        ExprKind::Match { arms, .. } => {
            fine &= !arms.iter().flat_map(|a| &a.pats).any(|p| tells(p, of));
        }
        ExprKind::Lambda { .. } => fine = false,
        _ => {}
    };
    rewrite_stmts(body, &mut see);
    by.dedup();
    fine
}
