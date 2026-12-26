//! Iterators that only one variable has. A program with iterators of its own has the library's as
//! objects beside them, `ListWalk`; where one of those is made for a variable, and the variable is
//! only asked for the next element, it is what goes through the list, and the loop around it one over
//! the list.

use crate::ir::*;
use crate::specialize::{Closed, declared};
use hashbrown::HashMap;

const WALK: &str = "java.util.ListWalk";

pub fn alone(p: &mut Closed) -> bool {
    if !p.classes.keys().any(|c| c.starts_with(WALK)) {
        return false;
    }
    let mut changed = false;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let names = declared(body);
        let mut found: HashMap<String, Type> = HashMap::new();
        let mut asked: HashMap<String, (usize, usize)> = HashMap::new();
        let count = std::cell::RefCell::new(&mut asked);
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Local(n) => count.borrow_mut().entry(n.clone()).or_default().0 += 1,
                ExprKind::Call { method, recv: Some(r), .. }
                    if matches!(method.as_str(), "hasNext/0" | "next/0") =>
                {
                    if let ExprKind::Local(n) = &r.kind {
                        count.borrow_mut().entry(n.clone()).or_default().1 += 1;
                    }
                }
                _ => {}
            },
            &mut |s| {
                if let StmtKind::Let { name, init: Some(init), .. } = &s.kind
                    && let Some(Type::List(of)) = walked(init).map(|l| &l.ty)
                {
                    found.insert(name.clone(), (**of).clone());
                }
            },
        );
        found.retain(|n, _| {
            asked.get(n).is_some_and(|(all, asks)| all == asks)
                && names.iter().filter(|o| *o == n).count() == 1
        });
        if found.is_empty() {
            continue;
        }
        changed = true;
        crate::unrelated::every(body, &mut |s| {
            if let StmtKind::Let { name, ty, init: Some(init) } = &mut s.kind
                && let Some(of) = found.get(name)
                && let Some(list) = walked(init)
            {
                *ty = Type::Iter(Box::new(of.clone()));
                // The copy was for an iterator that goes elsewhere.
                let list = match &list.kind {
                    ExprKind::Op(op, args) if op == "list.copy" => args[0].clone(),
                    _ => list.clone(),
                };
                *init = Expr { ty: ty.clone(), kind: ExprKind::Op("iter".into(), vec![list]), ..*init };
            }
        });
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Local(n) = &e.kind
                && let Some(of) = found.get(n)
            {
                e.ty = Type::Iter(Box::new(of.clone()));
            }
            if let ExprKind::Call { method, recv: Some(r), .. } = &mut e.kind
                && let ExprKind::Local(n) = &r.kind
                && found.contains_key(n)
            {
                let op = if method == "next/0" { "iter.next" } else { "iter.has_next" };
                let it = (**r).clone();
                e.kind = ExprKind::Op(op.into(), vec![it]);
            }
        });
    }
    changed
}

/// The list that an iterator is made for, at its start.
pub fn walked(e: &Expr) -> Option<&Expr> {
    let args = match &e.kind {
        ExprKind::New { args, .. } if matches!(&e.ty, Type::Class(c, _) if c.starts_with(WALK)) => args,
        ExprKind::Call { class, method, recv: None, args, .. }
            if class.starts_with(WALK) && method.starts_with("of/1:Collection") =>
        {
            args
        }
        _ => return None,
    };
    let (lists, other): (Vec<&Expr>, Vec<&Expr>) = args.iter().partition(|a| matches!(a.ty, Type::List(_)));
    let [list] = lists[..] else { return None };
    other.iter().all(|a| matches!(a.kind, ExprKind::Int(0))).then_some(list)
}
