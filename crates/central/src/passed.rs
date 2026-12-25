//! Parameters that say nothing new. Where each call hands over `battle` and `battle.random`, the
//! method can ask the battle: one parameter less, and the battle can own what is only its own.

use crate::generate::{same_value, unwrapped};
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashSet;
use std::collections::{BTreeMap, BTreeSet};

/// The field of another argument that has the value: the place of that argument, or `None` for the
/// receiver, and the field's class and name.
type Source = (Option<usize>, String, String);

/// The program without such parameters, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut out = p.clone();
    let mut found = false;
    loop {
        let all = needless(&out, f);
        if all.is_empty() {
            break;
        }
        for (group, at, source) in all {
            remove(&mut out, &group, at, &source);
        }
        found = true;
    }
    if !found {
        return None;
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// A call of a method or a constructor.
struct Site<'a> {
    from: &'a MethodKey,
    recv: Option<&'a Expr>,
    args: &'a [Expr],
}

/// The method that an expression names.
fn called(e: &Expr) -> Option<MethodKey> {
    match (&e.kind, &e.ty) {
        (ExprKind::Call { class, method, .. }, _) => Some((class.clone(), method.clone())),
        (ExprKind::New { ctor, .. }, Type::Class(c, _)) => Some((c.clone(), ctor.clone())),
        _ => None,
    }
}

/// The methods that calls cannot tell apart, by the one that stands for them.
pub fn groups(p: &Closed) -> BTreeMap<MethodKey, MethodKey> {
    let mut parent: BTreeMap<MethodKey, MethodKey> = BTreeMap::new();
    fn root(parent: &BTreeMap<MethodKey, MethodKey>, k: &MethodKey) -> MethodKey {
        let mut k = k;
        while let Some(up) = parent.get(k) {
            k = up;
        }
        k.clone()
    }
    // A call can name a class that only says that there is such a method.
    let mut named: BTreeSet<MethodKey> = p.methods.keys().cloned().collect();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        walk(body, &mut |e| named.extend(called(e)), &mut |_| {});
    }
    for key in &named {
        let (class, method) = key;
        for (_, owner) in p.targets(class, method).into_iter().chain(own_body(p, class, method)) {
            let (a, b) = (root(&parent, key), root(&parent, &(owner, method.clone())));
            if a != b {
                parent.insert(a, b);
            }
        }
    }
    named.iter().map(|k| (k.clone(), root(&parent, k))).collect()
}

/// The body that a call of exactly this class's method runs.
fn own_body(p: &Closed, class: &str, method: &str) -> Option<(String, String)> {
    p.implementation(class, method).map(|owner| (class.to_string(), owner))
}

/// The first parameter that each call takes from a field of another argument.
fn needless(p: &Closed, f: &Facts) -> Vec<(BTreeSet<MethodKey>, usize, Source)> {
    let mut out = Vec::new();
    let groups = groups(p);
    let group = |k: &MethodKey| {
        groups.get(k).cloned().or_else(|| {
            let owner = p.implementation(&k.0, &k.1)?;
            groups.get(&(owner, k.1.clone())).cloned()
        })
    };
    let bodies = |g: &MethodKey| -> BTreeSet<MethodKey> {
        groups.iter().filter(|(k, r)| *r == g && p.methods.contains_key(k)).map(|(k, _)| k.clone()).collect()
    };
    let mut sites: BTreeMap<MethodKey, Vec<Site>> = BTreeMap::new();
    // What is not only called from the bodies of methods keeps its parameters.
    let mut open: BTreeSet<MethodKey> = BTreeSet::new();
    let mut written: HashSet<(String, String)> = HashSet::new();
    for (from, m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let Some(g) = called(e).and_then(|k| group(&k)) {
                    match &e.kind {
                        ExprKind::Call { recv, args, .. } => {
                            sites.entry(g).or_default().push(Site { from, recv: recv.as_deref(), args });
                        }
                        ExprKind::New { args, .. } => {
                            sites.entry(g).or_default().push(Site { from, recv: None, args });
                        }
                        _ => {}
                    }
                }
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { class, name, .. } = &target.kind
                    && !(m.kind == MethodKind::Ctor && from.0 == *class)
                {
                    written.insert((class.clone(), name.clone()));
                }
            },
            &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                    open.extend(group(&(c.clone(), ctor.clone())));
                }
            },
        );
    }
    let mut outside = |e: &Expr| {
        walk_expr(e, &mut |e| open.extend(called(e).and_then(|k| group(&k))), &mut |_| {});
    };
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(&mut outside);
    p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args).for_each(&mut outside);
    for (name, c) in &p.classes {
        open.extend(c.constants.iter().filter_map(|k| group(&(name.clone(), k.ctor.clone()))));
    }
    for (g, sites) in &sites {
        if open.contains(g) || g == &p.entry || known_name(&g.1) {
            continue;
        }
        let members = bodies(g);
        for i in 0..sites[0].args.len() {
            // A method that hands on what it was given itself says nothing about the source.
            let given: Vec<&Site> =
                sites.iter().filter(|s| !(members.contains(s.from) && own(p, s, i))).collect();
            let Some(first) = given.first() else { continue };
            let source = sources(f, first, i, &written).into_iter().find(|source| {
                given.iter().all(|s| sources(f, s, i, &written).contains(source))
                    && sites.iter().all(|s| {
                        !(members.contains(s.from) && own(p, s, i))
                            || match source.0 {
                                Some(j) => own(p, s, j),
                                None => s.recv.is_some_and(|e| matches!(e.kind, ExprKind::This)),
                            }
                    })
                    && members.iter().all(|k| can_ask(p, k, i, source))
            });
            if let Some(source) = source {
                let all = groups.iter().filter(|(_, r)| *r == g).map(|(k, _)| k.clone()).collect();
                out.push((all, i, source));
                break;
            }
        }
    }
    out
}

/// Whether the argument is the caller's own parameter at the same place.
fn own(p: &Closed, s: &Site, i: usize) -> bool {
    let param = p.methods[s.from].params.get(i).map(|p| &p.name);
    matches!(&s.args[i].kind, ExprKind::Local(n) if Some(n) == param)
}

/// The other arguments of a call that have the argument `i` in a field, one that is there and is
/// never written once its object is made.
fn sources(f: &Facts, s: &Site, i: usize, written: &HashSet<(String, String)>) -> Vec<Source> {
    let ExprKind::Field { obj, class, name } = &unwrapped(&s.args[i]).kind else { return Vec::new() };
    let key = (class.clone(), name.clone());
    if !pure(obj) || written.contains(&key) || f.fields.get(&key).is_none_or(|t| f.null(*t)) {
        return Vec::new();
    }
    let same = |e: &Expr| same_value(e, obj);
    let recv = s.recv.is_some_and(same).then_some(None);
    let args = s.args.iter().enumerate().filter(|(j, a)| *j != i && same(a)).map(|(j, _)| Some(j));
    recv.into_iter().chain(args).map(|j| (j, key.0.clone(), key.1.clone())).collect()
}

/// Methods that the library calls.
pub fn known_name(method: &str) -> bool {
    matches!(method.split('/').next(), Some("toString" | "equals" | "hashCode" | "compareTo" | "compare"))
}

/// Whether the method can take the value of its parameter `i` from where the other argument has it.
fn can_ask(p: &Closed, k: &MethodKey, i: usize, (j, class, name): &Source) -> bool {
    let m = &p.methods[k];
    let holder = match j {
        Some(j) => m.params[*j].ty.clone(),
        None => Type::Class(k.0.clone(), Vec::new()),
    };
    if !matches!(&holder, Type::Class(c, _) if p.declaring(c, name) == Some(class)
        && (j.is_none() || !crate::opened::is_kind(p, c)))
    {
        return false;
    }
    let param = &m.params[i].name;
    let is = |e: &Expr, n: &str| matches!(&e.kind, ExprKind::Local(m) if m == n);
    let mut can = true;
    walk(
        m.body.as_deref().unwrap_or_default(),
        &mut |e| match &e.kind {
            ExprKind::Assign { target, value } => {
                can &= !is(target, param) && j.is_none_or(|j| !is(target, &m.params[j].name));
                // An object that keeps what its constructor is given has it from the constructor.
                can &= m.kind != MethodKind::Ctor || !is(value, param);
            }
            ExprKind::Update { target, .. } => can &= !is(target, param),
            ExprKind::Lambda { body, .. } => walk(body, &mut |e| can &= !is(e, param), &mut |_| {}),
            _ => {}
        },
        &mut |_| {},
    );
    can
}

/// Takes the parameter `at` from the methods and from every call that names one of them.
fn remove(p: &mut Closed, group: &BTreeSet<MethodKey>, at: usize, (j, class, name): &Source) {
    for (k, m) in &mut p.methods {
        let Some(body) = &mut m.body else { continue };
        if group.contains(k) {
            let Param { name: param, ty } = m.params[at].clone();
            let (kind, of) = match j.map(|j| m.params[j].clone()) {
                Some(holder) => (ExprKind::Local(holder.name), holder.ty),
                None => (ExprKind::This, Type::Class(k.0.clone(), Vec::new())),
            };
            rewrite_stmts(body, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == param) {
                    let obj = Box::new(Expr { id: 0, ty: of.clone(), line: e.line, kind: kind.clone() });
                    let kind = ExprKind::Field { obj, class: class.clone(), name: name.clone() };
                    *e = Expr { id: 0, ty: ty.clone(), line: e.line, kind };
                }
            });
        }
        rewrite_stmts(body, &mut |e| {
            if called(e).is_some_and(|k| group.contains(&k))
                && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut e.kind
            {
                args.remove(at);
            }
        });
    }
    for k in group {
        if let Some(m) = p.methods.get_mut(k) {
            m.params.remove(at);
        }
    }
}
