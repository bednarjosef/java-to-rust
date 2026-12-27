//! Names for what is in something else, `Reader in = state.in;`, where that is used as a whole while
//! the name lasts: `refill(state); in.next();`. Rust lends nobody the state then. The code goes
//! through the owner instead, `state.in.next()`, wherever the owner has the same one all along.

use crate::dissolve::{Numbers, drop_stmts, given_again};
use crate::generate::unwrapped;
use crate::infer::Facts;
use crate::ir::*;
use crate::passed::{Writes, groups};
use crate::specialize::{Closed, MethodKey, declared, rename};
use hashbrown::{HashMap, HashSet};

/// The program with the way to such things instead of names for them, if `method` has any.
/// `fits`: the types that it is about.
pub fn owners(p: &Closed, f: &Facts, method: &MethodKey, fits: &dyn Fn(&Type) -> bool) -> Option<Closed> {
    let m = p.methods.get(method).filter(|m| m.kind != MethodKind::Ctor)?;
    let body = m.body.as_deref()?;
    let mut found = ways(m, body, fits);
    if found.is_empty() {
        return None;
    }
    let groups: HashMap<MethodKey, MethodKey> = groups(p).into_iter().collect();
    let writes = Writes::of(p, &|k| {
        groups.get(&k).or_else(|| {
            let owner = p.implementation(k.0, k.1)?;
            groups.get(&crate::dissolve::Made(&owner, k.1))
        })
    });
    let changed = writes.while_running(groups.get(method)?);
    // What may be missing would have to be asked for each time.
    let there = |place: &(String, String)| f.fields.get(place).is_some_and(|t| !f.null(*t));
    found.retain(|(_, way)| places(way).all(|place| !changed.contains(&place) && there(&place)));
    if found.is_empty() {
        return None;
    }
    let names: Vec<String> = found.iter().map(|(n, _)| n.to_string()).collect();
    crate::explained(&format!("{}.{} goes through the owner of {}", method.0, method.1, names.join(", ")));
    let mut p = p.clone();
    let mut numbers = Numbers::take(&mut p);
    let body = p.methods.get_mut(method)?.body.as_mut()?;
    names.iter().for_each(|n| say(body, n));
    let mut seen = HashSet::new();
    rewrite_stmts(body, &mut |e| {
        if !seen.insert(e.id) {
            let id = numbers.id();
            numbers.copy(e.id, id);
            e.id = id;
        }
    });
    numbers.give_back(&mut p);
    Some(p)
}

/// The locals that have what is in a field of something, with the way there, where nothing else is
/// ever called the same and all that the way begins with stays the same.
pub fn ways<'a>(m: &Method, body: &'a [Stmt], fits: &dyn Fn(&Type) -> bool) -> Vec<(&'a str, &'a Expr)> {
    let mut out = Vec::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, ty, init: Some(init) } = &s.kind
            && fits(ty)
            && unwrapped(init).ty == *ty
            && matches!(unwrapped(init).kind, ExprKind::Field { .. })
        {
            out.push((name.as_str(), unwrapped(init)));
        }
    });
    if out.is_empty() {
        return out;
    }
    let mut all = declared(body);
    all.extend(m.params.iter().map(|q| q.name.clone()));
    let again = given_again(body);
    let once = |n: &str| !again.contains(n) && all.iter().filter(|o| *o == n).count() == 1;
    out.retain(|(name, way)| {
        once(name)
            && match &start(way).kind {
                ExprKind::This => true,
                ExprKind::Local(n) => once(n),
                _ => false,
            }
    });
    out
}

/// What a way from field to field begins with.
fn start(way: &Expr) -> &Expr {
    match &unwrapped(way).kind {
        ExprKind::Field { obj, .. } => start(obj),
        _ => unwrapped(way),
    }
}

/// The fields on the way.
pub fn places(way: &Expr) -> impl Iterator<Item = (String, String)> {
    let mut at = Some(way);
    std::iter::from_fn(move || {
        let ExprKind::Field { obj, class, name } = &unwrapped(at?).kind else { return None };
        at = Some(obj);
        Some((class.clone(), name.clone()))
    })
}

/// Says what a name stands for wherever the name is.
pub fn say(body: &mut Vec<Stmt>, name: &str) {
    let part = std::cell::OnceCell::new();
    drop_stmts(body, &|s| match &s.kind {
        StmtKind::Let { name: n, init: Some(init), .. } if n == name => {
            Some(part.set(unwrapped(init).kind.clone()).err().map(|_| init.clone()))
        }
        _ => None,
    });
    if let Some(part) = part.into_inner() {
        rename(body, &HashMap::from([(name.to_string(), part)]));
    }
}
