//! What an object has twice. `class Run extends Step`, made inside of an action that it hands to
//! `Step` too, has that action in a field of its own and in the one of `Step`: where each
//! constructor gives both the same value and nothing changes either of them, one is enough.

use crate::construct::{Part, plan};
use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// A field, by the class that declares it and its name.
type Field = (String, String);

/// The program with one field for each value, or `None` where it has that already.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let filled = filled(p);
    let same = same(p, f, &filled);
    if same.is_empty() {
        return None;
    }
    let mut out = p.clone();
    for (key, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        forget(body, &same);
        // The constructor asks what it is given itself: the other field can come later.
        if let Some(filled) = filled.get(key) {
            rewrite_stmts(body, &mut |e| {
                if let ExprKind::Field { obj, class, name } = &e.kind
                    && matches!(obj.kind, ExprKind::This)
                    && let own = declared(p, class, name)
                    && same.contains_key(&own)
                    && let Some(param) = filled.get(&own).and_then(|n| m.params.iter().find(|q| q.name == *n))
                {
                    (e.kind, e.ty) = (ExprKind::Local(param.name.clone()), param.ty.clone());
                }
            });
        }
        rewrite_stmts(body, &mut |e| instead(p, e, &same));
    }
    for s in out.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(s, &mut |e| instead(p, e, &same));
    }
    for (class, c) in &mut out.classes {
        c.fields.retain(|x| x.is_static || !same.contains_key(&(class.clone(), x.name.clone())));
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// What each constructor fills with a parameter that it leaves as it is: the fields, and the names of
/// the parameters.
fn filled(p: &Closed) -> HashMap<MethodKey, HashMap<Field, String>> {
    let mut out = HashMap::new();
    for (key, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let body = m.body.as_deref().unwrap_or_default();
        let mut given: HashSet<&str> = HashSet::new();
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Local(n) = &target.kind
                {
                    given.insert(n);
                }
            },
            &mut |_| {},
        );
        let mut fields: HashMap<Field, String> = HashMap::new();
        for part in plan(body).parts {
            let Part::Field(name, value) = part else { continue };
            let param = match &value.kind {
                ExprKind::Local(n) if m.params.iter().any(|q| q.name == *n) => Some(n.clone()),
                ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
                    fields.get(&declared(p, class, name)).cloned()
                }
                _ => None,
            };
            if let Some(param) = param.filter(|n| !given.contains(n.as_str())) {
                fields.insert(declared(p, &key.0, name), param);
            }
        }
        out.insert(key.clone(), fields);
    }
    out
}

/// The fields that another one can stand for, each with that one.
fn same(p: &Closed, f: &Facts, filled: &HashMap<MethodKey, HashMap<Field, String>>) -> HashMap<Field, Field> {
    let mut writes: HashMap<Field, usize> = HashMap::new();
    let mut named: HashSet<Field> = HashSet::new();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    if let ExprKind::Field { class, name, .. } = &target.kind {
                        *writes.entry(declared(p, class, name)).or_default() += 1;
                    }
                }
                ExprKind::Match { arms, .. } => {
                    arms.iter().flat_map(|a| &a.pats).for_each(|q| in_pattern(p, q, &mut named));
                }
                _ => {}
            },
            &mut |_| {},
        );
    }
    let mut fills: HashMap<&Field, usize> = HashMap::new();
    for field in filled.values().flat_map(HashMap::keys) {
        *fills.entry(field).or_default() += 1;
    }
    let steady = |field: &Field| !named.contains(field) && fills.get(field) == writes.get(field);
    let missing = |field: &Field| f.fields.get(field).is_none_or(|t| f.null(*t));
    let mut out: HashMap<Field, Field> = HashMap::new();
    for (class, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class) {
        let makers: Vec<_> =
            filled.iter().filter(|(k, _)| k.0 == *class || p.extends(&k.0, class)).map(|(_, m)| m).collect();
        let Some(first) = makers.first() else { continue };
        for x in c.fields.iter().filter(|x| !x.is_static) {
            let own = (class.clone(), x.name.clone());
            if !first.contains_key(&own) || !steady(&own) {
                continue;
            }
            let mut others: Vec<&Field> =
                first.keys().filter(|o| **o != own && !out.contains_key(*o) && steady(o)).collect();
            others.sort();
            let found = others.into_iter().find(|other| {
                let fits = other.0 == *class || p.extends(class, &other.0);
                let alike = |m: &HashMap<_, _>| m.contains_key(&own) && m.get(&own) == m.get(*other);
                fits && makers.iter().all(|m| alike(m)) && (missing(&own) || !missing(other))
            });
            if let Some(other) = found {
                out.insert(own, other.clone());
            }
        }
    }
    out
}

/// The field after the class that declares it.
fn declared(p: &Closed, class: &str, name: &str) -> Field {
    (p.declaring(class, name).unwrap_or(class).to_string(), name.to_string())
}

/// The fields that a pattern takes apart, which have to stay.
fn in_pattern(p: &Closed, pat: &Pat, out: &mut HashSet<Field>) {
    if let Pat::Record { class: Type::Class(c, _), fields, subs } = pat {
        out.extend(fields.iter().map(|name| declared(p, c, name)));
        subs.iter().for_each(|q| in_pattern(p, q, out));
    }
}

/// Takes away the statements that give the fields their values.
fn forget(body: &mut Vec<Stmt>, same: &HashMap<Field, Field>) {
    body.retain(|s| {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &s.kind else { return true };
        !matches!(&target.kind, ExprKind::Field { class, name, .. }
            if same.contains_key(&(class.clone(), name.clone())))
    });
}

/// Asks the other field for what this one had.
fn instead(p: &Closed, e: &mut Expr, same: &HashMap<Field, Field>) {
    let ExprKind::Field { class, name, .. } = &mut e.kind else { return };
    let Some((of, other)) = same.get(&declared(p, class, name)) else { return };
    let ty = p.classes[of].fields.iter().find(|x| x.name == *other).map(|x| x.ty.clone());
    (*class, *name) = (of.clone(), other.clone());
    if let Some(ty) = ty.filter(|t| *t != e.ty) {
        let kind = std::mem::replace(&mut e.kind, ExprKind::Null);
        let field = Expr { id: 0, ty, line: e.line, kind };
        e.kind = ExprKind::Cast(Box::new(field));
    }
}
