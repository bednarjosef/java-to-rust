//! A method that is given what its object has: `self.halve(&self.data, 0, n)`, where `halve` changes
//! the object, too, and rustc lends nothing of it meanwhile. The method looks at its own field
//! instead, `self.halve(0, n)`, for it is given that one by all who call it.

use crate::dissolve::{Numbers, Targets, is_fixed};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches::UNSAID;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// The class that has a field, and the field's name.
type FieldKey = (String, String);

/// The parameters that are given a field of the method's own object, and which.
type Own = BTreeMap<(MethodKey, usize), FieldKey>;

/// The program without the parameters that `caller` gives fields of its own object to; if there are
/// some that it can do without.
pub fn read(p: &Closed, caller: &MethodKey) -> Option<Closed> {
    let targets = Targets::new(p);
    let mut own = Own::new();
    let mut open = vec![caller.clone()];
    while let Some(k) = open.pop() {
        let m = &p.methods[&k];
        walk(
            m.body.as_deref()?,
            &mut |e| {
                let (Some((to, args)), first) = (on_this(e, &targets), k == *caller) else { return };
                for (i, a) in args.iter().enumerate() {
                    let field = if first { field(a) } else { None }.or_else(|| given(&k, m, a, &own));
                    let place = (to.clone(), i);
                    if let Some(field) = field
                        && !own.contains_key(&place)
                        && fits(p, to, i, &field)
                    {
                        own.insert(place, field);
                        open.push(to.clone());
                    }
                }
            },
            &mut |_| {},
        );
    }
    own.retain(|(k, _), of| changed_by(p, &targets, of).is_some_and(|by| !by.contains(k)));
    while !own.is_empty() {
        let before = own.len();
        let bad = others(p, &targets, &own);
        own.retain(|place, _| !bad.contains(place));
        if own.len() == before {
            return Some(without(p, &targets, &own));
        }
    }
    None
}

/// The method that a call runs on the object which calls it, and what it is given.
fn on_this<'a>(e: &'a Expr, targets: &'a Targets) -> Option<(&'a MethodKey, &'a [Expr])> {
    let ExprKind::Call { recv: Some(recv), args, .. } = &e.kind else { return None };
    let [to] = targets.called(e) else { return None };
    matches!(recv.kind, ExprKind::This).then_some((to, args))
}

/// The field of the object itself that `e` reads.
fn field(e: &Expr) -> Option<FieldKey> {
    match &e.kind {
        ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    }
}

/// The field that `e` is, as a parameter that is given it.
fn given(k: &MethodKey, m: &Method, e: &Expr, own: &Own) -> Option<FieldKey> {
    let ExprKind::Local(n) = &e.kind else { return None };
    let i = m.params.iter().position(|q| q.name == *n)?;
    own.get(&(k.clone(), i)).cloned()
}

/// Whether the method can read the field in place of its parameter.
fn fits(p: &Closed, k: &MethodKey, i: usize, field: &FieldKey) -> bool {
    let m = &p.methods[k];
    let (Some(body), Some(param)) = (&m.body, m.params.get(i)) else { return false };
    let copied = param.ty.is_prim() || matches!(param.ty, Type::Str | Type::Boxed(_) | Type::Fn(..));
    !copied
        && m.kind == MethodKind::Instance
        && !is_fixed(p, k)
        && (k.0 == field.0 || p.extends(&k.0, &field.0))
        && !assigns(body, &param.name)
}

/// The methods that can give the field another value, in some object; `None` where a function does,
/// which can run at any time.
fn changed_by(p: &Closed, targets: &Targets, field: &FieldKey) -> Option<HashSet<MethodKey>> {
    let assigned = |e: &Expr| {
        matches!(&e.kind, ExprKind::Assign { target, .. }
            if matches!(&target.kind, ExprKind::Field { class, name, .. } if (class, name) == (&field.0, &field.1)))
    };
    let mut out: HashSet<MethodKey> = HashSet::new();
    loop {
        let before = out.len();
        for (k, m) in p.methods.iter().filter(|(k, _)| !out.contains(*k)).collect::<Vec<_>>() {
            let (mut own, mut kept) = (false, false);
            let changes = |e: &Expr| {
                let made = match (&e.kind, &e.ty) {
                    (ExprKind::New { ctor, .. }, Type::Class(c, _)) => {
                        out.contains(&(c.clone(), ctor.clone()))
                    }
                    _ => false,
                };
                made || assigned(e) && m.kind != MethodKind::Ctor
                    || targets.called(e).iter().any(|t| out.contains(t))
            };
            let mut look = |e: &Expr| {
                own |= changes(e);
                if let ExprKind::Lambda { body, .. } = &e.kind {
                    walk(body, &mut |e| kept |= changes(e), &mut |_| {});
                }
            };
            walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
            if kept || own && UNSAID.contains(&k.1.as_str()) {
                return None;
            }
            if own {
                out.insert(k.clone());
            }
        }
        if out.len() == before {
            return Some(out);
        }
    }
}

/// Those of the parameters that some call gives something else.
fn others(p: &Closed, targets: &Targets, own: &Own) -> HashSet<(MethodKey, usize)> {
    let mut out = HashSet::new();
    let places = |to: &MethodKey| own.keys().filter(|(k, _)| k == to).cloned().collect::<Vec<_>>();
    let mut inside: HashSet<ExprId> = HashSet::new();
    for (k, m) in &p.methods {
        let mut look = |e: &Expr| {
            let ExprKind::Call { args, .. } = &e.kind else { return };
            inside.insert(e.id);
            for place in targets.called(e).iter().flat_map(places) {
                let a = &args[place.1];
                let same = field(a).or_else(|| given(k, m, a, own)).as_ref() == own.get(&place);
                if !same || on_this(e, targets).is_none() {
                    out.insert(place);
                }
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    // Nor does a method have it that something outside of methods calls.
    crate::dissolve::each_expr(p, &mut |e| {
        if matches!(e.kind, ExprKind::Call { .. }) && !inside.contains(&e.id) {
            out.extend(targets.called(e).iter().flat_map(places));
        }
    });
    out
}

/// The program without these parameters.
fn without(p: &Closed, targets: &Targets, own: &Own) -> Closed {
    let mut p = p.clone();
    let mut numbers = Numbers::take(&mut p);
    for (k, m) in &mut p.methods {
        let mine: HashMap<String, &FieldKey> = (m.params.iter().enumerate())
            .filter_map(|(i, q)| Some((q.name.clone(), own.get(&(k.clone(), i))?)))
            .collect();
        let body = m.body.get_or_insert_default();
        rewrite_stmts(body, &mut |e| {
            let gone = |to: &MethodKey, i: usize| own.contains_key(&(to.clone(), i));
            let Some(to) = targets.called(e).first().cloned() else { return };
            if let ExprKind::Call { args, .. } = &mut e.kind {
                let mut i = 0;
                args.retain(|_| {
                    i += 1;
                    !gone(&to, i - 1)
                });
            }
        });
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Local(n) = &e.kind
                && let Some((class, name)) = mine.get(n)
            {
                let ty = Type::Class(k.0.clone(), Vec::new());
                let this = Expr { id: numbers.id(), ty, line: e.line, kind: ExprKind::This };
                e.kind = ExprKind::Field { obj: Box::new(this), class: class.clone(), name: name.clone() };
                numbers.renew(e);
            }
        });
        m.params.retain(|q| !mine.contains_key(&q.name));
    }
    numbers.give_back(&mut p);
    p
}
