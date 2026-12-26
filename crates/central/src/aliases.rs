//! `Reader source = reader;`, where neither of them is ever given another value: one thing with two
//! names. It keeps the first one. And `Reader source = null;` is nothing, whatever it is called.

use crate::dissolve::{drop_stmts, given_again};
use crate::ir::*;
use crate::specialize::{Closed, declared, rename};
use hashbrown::{HashMap, HashSet};

pub fn without(p: &mut Closed) -> bool {
    let mut changed = false;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        while let Some((name, of)) = found(&m.params, body, &p.needed) {
            drop_stmts(body, &|s| match &s.kind {
                // What has to be there still has to be.
                StmtKind::Let { name: n, init, .. } if *n == name => {
                    Some(init.clone().filter(|e| p.needed.contains(&e.id)))
                }
                _ => None,
            });
            let nothing = matches!(of, ExprKind::Null);
            rename(body, &HashMap::from([(name, of)]));
            if nothing {
                // It is of every class.
                rewrite_stmts(body, &mut |e| {
                    if matches!(&e.kind, ExprKind::Cast(of) if matches!(of.kind, ExprKind::Null) && !e.ty.is_prim())
                    {
                        e.kind = ExprKind::Null;
                    }
                });
            }
            changed = true;
        }
    }
    changed
}

/// A second name, and what it is one of.
fn found(params: &[Param], body: &[Stmt], needed: &HashSet<ExprId>) -> Option<(String, ExprKind)> {
    let mut types: HashMap<&str, &Type> = params.iter().map(|q| (q.name.as_str(), &q.ty)).collect();
    let mut lets = Vec::new();
    walk(body, &mut |_| {}, &mut |s| match &s.kind {
        StmtKind::Let { name, ty, init } => lets.push((name, ty, init.as_ref())),
        StmtKind::Each { name, ty, .. } => lets.push((name, ty, None)),
        StmtKind::Try { resources, .. } => lets.extend(resources.iter().map(|r| (&r.name, &r.ty, None))),
        _ => {}
    });
    types.extend(lets.iter().map(|(n, ty, _)| (n.as_str(), *ty)));
    let mut aliases = lets.iter().filter_map(|(name, ty, init)| match init {
        Some(Expr { kind: ExprKind::Local(of), .. }) if types.get(of.as_str()) == Some(ty) => {
            Some((*name, of))
        }
        _ => None,
    });
    let nothing = |init: &Option<&Expr>| matches!(init, Some(Expr { kind: ExprKind::Null, .. }));
    let first = aliases.next();
    if first.is_none() && !lets.iter().any(|(_, _, init)| nothing(init)) {
        return None;
    }
    let mut names = declared(body);
    names.extend(params.iter().map(|q| q.name.clone()));
    let again = given_again(body);
    // Nor one whose name another local takes over.
    let once = |n: &String| {
        !again.contains(n)
            && names.iter().filter(|o| *o == n).count() == 1
            && !names.iter().any(|o| crate::again::before(o) == Some(n))
    };
    if let Some((name, of)) = first.into_iter().chain(aliases).find(|(name, of)| once(name) && once(of)) {
        return Some((name.clone(), ExprKind::Local(of.clone())));
    }
    // What a program needs, and does not have, is there to fail.
    let asked = |name: &String| {
        let mut found = false;
        let mut look =
            |e: &Expr| found |= needed.contains(&e.id) && matches!(&e.kind, ExprKind::Local(n) if n == name);
        walk(body, &mut look, &mut |_| {});
        found
    };
    let (name, ..) = lets.iter().find(|(name, _, init)| nothing(init) && once(name) && !asked(name))?;
    Some(((*name).clone(), ExprKind::Null))
}
