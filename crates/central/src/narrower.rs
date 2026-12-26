//! `Iterable<? extends Node>` takes an `Iterable<Text>`, too. The two are kinds of one interface that
//! say different things of what they hold, so the wider one stands above the narrower one, as if that
//! extended it.

use crate::ir::*;
use crate::specialize::{Closed, key};
use hashbrown::HashMap;
use std::cell::RefCell;

/// The kinds of a class that stand above others of it, by the class: the name of each, and what it
/// holds.
type Wide = HashMap<String, Vec<(String, Vec<Type>)>>;

/// Whether what a kind holds can stand where another one holds `of`: something of the same class or of
/// one that extends it, for each.
pub fn narrower(p: &Closed, args: &[Type], of: &[Type]) -> bool {
    args.len() == of.len()
        && args.iter().zip(of).all(|(a, of)| match (a, of) {
            (Type::Class(a, _), Type::Class(of, _)) => p.extends(a, of),
            _ => a == of && *a != Type::Any,
        })
}

/// Finds the kinds of interfaces that the program gives narrower ones for; says whether there are more
/// than those in `wide`.
pub fn widen(program: &Program, p: &Closed, wide: &mut Wide) -> bool {
    let found: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    let flows = |from: &Type, to: &Type| {
        if let (Type::Class(from, _), Type::Class(to, _)) = (from, to)
            && from != to
            && p.kinds.get(to).is_some_and(|(_, args)| !args.is_empty())
            && !p.extends(from, to)
        {
            found.borrow_mut().push((from.clone(), to.clone()));
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| each(p, m, e, &flows), &mut |s| match &s.kind {
            StmtKind::Let { ty, init: Some(init), .. } => flows(&init.ty, ty),
            StmtKind::Return(Some(e)) => flows(&e.ty, &m.ret),
            _ => {}
        });
    }
    let source: HashMap<&str, &Class> = program.classes.iter().map(|c| (c.name.as_str(), c)).collect();
    let mut found = found.into_inner();
    let mut any = false;
    while let Some((from, to)) = found.pop() {
        let (class, of) = &p.kinds[&to];
        let Some(c) = source.get(class.as_str()).filter(|c| c.kind == ClassKind::Interface) else { continue };
        let known = wide.entry(class.clone()).or_default();
        if known.iter().any(|(n, _)| *n == to) {
            continue;
        }
        // The kind of the interface that the class is of.
        let above = p.all_supers(&from).into_iter().filter_map(|s| p.kinds.get(s));
        let Some((_, args)) = above.into_iter().find(|(c, args)| c == class && narrower(p, args, of)) else {
            continue;
        };
        known.push((to.clone(), of.clone()));
        any = true;
        // What its methods give is one of the wider kind as well.
        for m in c.methods.iter().filter(|m| m.kind == MethodKind::Instance) {
            let kind = |args: &[Type]| {
                let of: HashMap<&str, &Type> = c.params.iter().map(String::as_str).zip(args).collect();
                closed(&m.ret, &of)
            };
            let (narrow, wider) = (kind(args), kind(of));
            if let (Type::Class(a, _), Type::Class(b, _)) = (&narrow, &wider)
                && a != b
                && p.kinds.contains_key(a)
                && p.kinds.contains_key(b)
            {
                found.push((a.clone(), b.clone()));
            }
        }
    }
    any
}

/// The type for what is taken for its variables, as the program names it once it is closed.
fn closed(t: &Type, of: &HashMap<&str, &Type>) -> Type {
    match t {
        Type::Var(v) => of.get(v.as_str()).map_or(Type::Any, |t| (*t).clone()),
        Type::Class(n, args) => {
            let args: Vec<Type> = args.iter().map(|a| closed(a, of)).collect();
            Type::Class(key(n, &args), Vec::new())
        }
        other => other.map(&mut |t| closed(t, of)),
    }
}

/// What the expression puts where.
fn each(p: &Closed, m: &Method, e: &Expr, flows: &dyn Fn(&Type, &Type)) {
    match &e.kind {
        ExprKind::Assign { target, value } => flows(&value.ty, &target.ty),
        // A version of the method for what it is given, which it reads as what it says it takes.
        ExprKind::Local(n) => {
            if let Some(q) = m.params.iter().find(|q| q.name == *n) {
                flows(&q.ty, &e.ty);
            }
        }
        ExprKind::Call { class, method, args, .. } => {
            let owner = p.implementation(class, method).unwrap_or_else(|| class.clone());
            if let Some(m) = p.methods.get(&(owner, method.clone())) {
                args.iter().zip(&m.params).for_each(|(a, q)| flows(&a.ty, &q.ty));
            }
        }
        ExprKind::New { ctor, args } => {
            if let Type::Class(c, _) = &e.ty
                && let Some(m) = p.methods.get(&(c.clone(), ctor.clone()))
            {
                args.iter().zip(&m.params).for_each(|(a, q)| flows(&a.ty, &q.ty));
            }
        }
        _ => {}
    }
}
