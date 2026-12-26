//! What all kinds of a thing have stands beside the kind. Records cannot share a field, so that each
//! kind of a step says again that it has a row, and what asks any step for its row goes to an
//! interface that each of them answers by itself. With one place for it, `Step { row, kind }`, it is
//! `step.row`.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// How many kinds there are at least of a thing for which that is worth it.
pub const KINDS: usize = 4;

/// Moves such fields to what the kinds have in common; says whether there were any.
pub fn common(p: &mut Closed) -> bool {
    let told = crate::touches::told_whole(p);
    let mut any = false;
    for root in roots(p) {
        let kinds: Vec<String> = p.made(&root).cloned().collect();
        let records = kinds.iter().any(|k| p.classes[k].kind == ClassKind::Record);
        // A record is told by all that it has, in the order of its parts.
        if records && told.as_ref().is_none_or(|t| kinds.iter().chain([&root]).any(|k| t.contains(k))) {
            crate::explained(&format!("the kinds of {root} have nothing in common, since a text has them"));
            continue;
        }
        for (field, methods) in shared(p, &root, &kinds) {
            lift(p, &root, &field, &methods);
            any = true;
        }
    }
    any
}

/// The topmost of what a thing with many kinds is.
fn roots(p: &Closed) -> Vec<String> {
    let above = |c: &str| {
        p.all_supers(c).into_iter().filter(|s| *s != c && p.classes.contains_key(*s)).any(|s| s != c)
    };
    let found = p.classes.iter().filter(|(name, c)| {
        matches!(c.kind, ClassKind::Interface | ClassKind::Class)
            && !c.absent
            && !above(name)
            && p.made(name).count() >= KINDS
            && p.made(name).all(|k| {
                matches!(p.classes[k].kind, ClassKind::Record | ClassKind::Class)
                    && p.all_supers(k).iter().all(|s| p.classes.get(*s).is_none_or(|_| p.extends(s, name)))
            })
    });
    found.map(|(name, _)| name.clone()).collect()
}

/// The fields that each kind has by itself and that a method gives for any of them, with those
/// methods.
fn shared(p: &Closed, root: &str, kinds: &[String]) -> Vec<(Field, Vec<String>)> {
    let below: Vec<(&String, &Class)> =
        p.classes.iter().filter(|(c, _)| *c != root && p.extends(c, root)).collect();
    let mut gives: HashMap<&str, HashSet<&str>> = HashMap::new();
    for ((class, method), m) in &p.methods {
        if let Some(field) = given(m).filter(|_| p.extends(class, root)) {
            gives.entry(method).or_default().insert(field);
        }
    }
    let mut out: Vec<(Field, Vec<String>)> = Vec::new();
    let Some((_, first)) = below.iter().find(|(c, _)| **c == kinds[0]) else { return out };
    for f in first.fields.iter().filter(|f| !f.is_static) {
        let has = |c: &Class| c.fields.iter().any(|x| !x.is_static && x.name == f.name && x.ty == f.ty);
        let clashes = |c: &Class| c.fields.iter().any(|x| x.name == f.name) && !has(c);
        let one = |k: &String| below.iter().filter(|(c, o)| p.extends(k, c) && has(o)).count() == 1;
        if !kinds.iter().all(one)
            || below.iter().any(|(_, c)| clashes(c))
            || p.classes[root].fields.iter().any(|x| x.name == f.name)
        {
            continue;
        }
        let of_all = |method: &str| {
            let mut own = p.methods.iter().filter(|((c, m), _)| m == method && p.extends(c, root));
            own.all(|(_, m)| m.body.is_none() || given(m) == Some(&f.name))
                && kinds.iter().all(|k| p.implementation(k, method).is_some())
        };
        let mut methods: Vec<String> = gives
            .iter()
            .filter(|(m, fields)| fields.len() == 1 && fields.contains(f.name.as_str()) && of_all(m))
            .map(|(m, _)| m.to_string())
            .collect();
        methods.sort();
        if !methods.is_empty() {
            out.push((f.clone(), methods));
        }
    }
    out
}

/// The field that is all that the method gives.
pub fn given(m: &Method) -> Option<&str> {
    let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = m.body.as_deref()? else { return None };
    match &e.kind {
        ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => Some(name),
        _ => None,
    }
}

fn lift(p: &mut Closed, root: &str, field: &Field, methods: &[String]) {
    let below: HashSet<String> =
        p.classes.keys().filter(|c| *c != root && p.extends(c, root)).cloned().collect();
    for c in &below {
        p.classes.get_mut(c).expect("a class").fields.retain(|f| f.is_static || f.name != field.name);
    }
    let class = p.classes.get_mut(root).expect("a class");
    class.fields.push(field.clone());
    if class.kind == ClassKind::Interface {
        (class.kind, class.is_abstract) = (ClassKind::Class, true);
    }
    for method in methods {
        let own: Vec<MethodKey> =
            p.methods.keys().filter(|(c, m)| m == method && below.contains(c)).cloned().collect();
        let mut one = None;
        for k in own {
            one = p.methods.remove(&k).filter(|m| m.body.is_some()).or(one);
        }
        if let Some(one) = one {
            p.methods.insert((root.to_string(), method.clone()), one);
        }
    }
    let mut named = |e: &mut Expr| {
        if let ExprKind::Field { class, name, .. } = &mut e.kind
            && *name == field.name
            && below.contains(class)
        {
            *class = root.to_string();
        }
    };
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut named));
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut named));
    let constants = p.classes.values_mut().flat_map(|c| &mut c.constants);
    constants.flat_map(|c| &mut c.args).for_each(|e| rewrite(e, &mut named));
}
