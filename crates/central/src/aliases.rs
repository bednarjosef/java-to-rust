//! `Reader source = reader;`, where neither of them is ever given another value: one thing with two
//! names. It keeps the first one.

use crate::dissolve::{drop_stmts, given_again};
use crate::ir::*;
use crate::specialize::{Closed, declared, rename};
use hashbrown::HashMap;

pub fn without(p: &mut Closed) -> bool {
    let mut changed = false;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        while let Some((name, of)) = found(&m.params, body) {
            drop_stmts(body, &|s| match &s.kind {
                // What has to be there still has to be.
                StmtKind::Let { name: n, init, .. } if *n == name => {
                    Some(init.clone().filter(|e| p.needed.contains(&e.id)))
                }
                _ => None,
            });
            rename(body, &HashMap::from([(name, ExprKind::Local(of))]));
            changed = true;
        }
    }
    changed
}

/// A second name, and the first one.
fn found(params: &[Param], body: &[Stmt]) -> Option<(String, String)> {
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
    let first = aliases.next()?;
    let mut names = declared(body);
    names.extend(params.iter().map(|q| q.name.clone()));
    let again = given_again(body);
    // Nor one whose name another local takes over.
    let once = |n: &String| {
        !again.contains(n)
            && names.iter().filter(|o| *o == n).count() == 1
            && !names.iter().any(|o| crate::again::before(o) == Some(n))
    };
    let (name, of) = std::iter::once(first).chain(aliases).find(|(name, of)| once(name) && once(of))?;
    Some((name.clone(), of.clone()))
}
