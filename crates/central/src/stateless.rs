//! An object without fields says nothing but which class it is of. Where a method is given one of the
//! same class by all who call it, it needs none: `node.eval()` for `node.accept(new Eval())`.
//!
//! What the method does with the object is to call its methods, and those that ask their object for
//! nothing are functions then.

use crate::dissolve::{Numbers, Targets, groups, is_fixed};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

/// A parameter: of which methods, that override each other, and which one it is.
type Place = (usize, usize);

/// Takes such parameters away; says whether there were any.
pub fn without(p: &mut Closed) -> bool {
    let bare = bare(p);
    if bare.is_empty() {
        return false;
    }
    let targets = Targets::new(p);
    let groups = groups(p, &targets);
    let mut group_of: HashMap<&MethodKey, usize> = HashMap::new();
    for (n, g) in groups.iter().enumerate() {
        group_of.extend(g.iter().map(|k| (k, n)));
    }
    // The class of what each parameter is given, as long as it is the same everywhere.
    let mut found: HashMap<Place, String> = HashMap::new();
    let mut others: HashSet<Place> = HashSet::new();
    // What is only handed on, from one parameter to another.
    let mut handed: Vec<(Place, Place)> = Vec::new();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        let mut made: HashMap<&str, &str> = HashMap::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let {
                name, init: Some(Expr { kind: ExprKind::New { args, .. }, ty, .. }), ..
            } = &s.kind
                && let Type::Class(c, _) = ty
                && args.is_empty()
                && !assigns(body, name)
            {
                made.insert(name, c);
            }
        });
        let mut give = |e: &Expr| {
            let ExprKind::Call { args, .. } = &e.kind else { return };
            for to in targets.called(e) {
                let Some(group) = group_of.get(to) else { continue };
                for (i, a) in args.iter().enumerate() {
                    let place = (*group, i);
                    let class = match &a.kind {
                        ExprKind::This => Some(k.0.as_str()),
                        ExprKind::New { args, .. } if args.is_empty() => match &a.ty {
                            Type::Class(c, _) => Some(c.as_str()),
                            _ => None,
                        },
                        ExprKind::Local(n) => {
                            let own = m.params.iter().position(|x| x.name == *n);
                            if let Some(j) = own.filter(|_| !assigns(body, n)) {
                                handed.push(((group_of[k], j), place));
                                continue;
                            }
                            made.get(n.as_str()).copied()
                        }
                        _ => None,
                    };
                    match class.filter(|c| bare.contains_key(*c)) {
                        Some(c) if found.get(&place).is_none_or(|o| o == c) => {
                            found.insert(place, c.to_string());
                        }
                        _ => _ = others.insert(place),
                    }
                }
            }
        };
        walk(body, &mut give, &mut |_| {});
    }
    let start = |e: &Expr, others: &mut HashSet<Place>| {
        for to in targets.called(e) {
            if let (Some(g), ExprKind::Call { args, .. }) = (group_of.get(to), &e.kind) {
                others.extend((0..args.len()).map(|i| (*g, i)));
            }
        }
    };
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| {
        walk_expr(e, &mut |e| start(e, &mut others), &mut |_| {});
    });
    for k in p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args) {
        walk_expr(k, &mut |e| start(e, &mut others), &mut |_| {});
    }
    for (n, g) in groups.iter().enumerate() {
        if g.iter()
            .any(|k| is_fixed(p, k) || p.methods[k].body.is_none() || p.methods[k].kind == MethodKind::Ctor)
        {
            others.extend(found.keys().filter(|f| f.0 == n).copied().collect::<Vec<_>>());
        }
    }
    // What is handed on is of the same class, or of none that is known.
    loop {
        let mut more = false;
        for (from, to) in &handed {
            match found.get(from).cloned().filter(|_| !others.contains(from)) {
                Some(c) if found.get(to).is_none_or(|o| *o == c) => {
                    more |= found.insert(*to, c).is_none();
                }
                Some(_) => more |= others.insert(*to),
                None if others.contains(from) => more |= others.insert(*to),
                None => {}
            }
        }
        if !more {
            break;
        }
    }
    // One that nobody gives anything known hands on nothing known either.
    for (from, to) in &handed {
        if !found.contains_key(from) {
            others.insert(*to);
        }
    }
    found.retain(|place, _| !others.contains(place));
    // Its methods are called, and it is handed on: nothing else is done with it.
    loop {
        let before = found.len();
        for (n, g) in groups.iter().enumerate() {
            for k in g {
                let m = &p.methods[k];
                for (i, param) in m.params.iter().enumerate() {
                    if found.contains_key(&(n, i))
                        && !only_called(m, &param.name, &targets, &group_of, &found)
                    {
                        found.remove(&(n, i));
                    }
                }
            }
        }
        if found.len() == before {
            break;
        }
    }
    if found.is_empty() {
        return false;
    }
    let mut gone: HashMap<MethodKey, BTreeSet<usize>> = HashMap::new();
    let mut classes: HashMap<(MethodKey, usize), String> = HashMap::new();
    let mut called: HashMap<MethodKey, String> = HashMap::new();
    for ((n, i), class) in &found {
        let runs = |k: &MethodKey| only_runs(&p.methods[k], *i);
        if groups[*n].iter().all(runs) {
            let short = &p.classes[class].short;
            let name = short.strip_suffix("Visitor").filter(|s| !s.is_empty()).unwrap_or(short);
            let mut letters = name.chars();
            let first = letters.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
            called.extend(groups[*n].iter().map(|k| (k.clone(), format!("{first}{}", letters.as_str()))));
        }
        for k in &groups[*n] {
            gone.entry(k.clone()).or_default().insert(*i);
            classes.insert((k.clone(), *i), class.clone());
        }
    }
    drop(group_of);
    let mut numbers = Numbers::take(p);
    for (k, m) in &mut p.methods {
        let own: HashMap<String, &String> = (m.params.iter().enumerate())
            .filter_map(|(i, x)| Some((x.name.clone(), classes.get(&(k.clone(), i))?)))
            .collect();
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if let Some(gone) = targets.called(e).first().and_then(|k| gone.get(k))
                && let ExprKind::Call { args, .. } = &mut e.kind
            {
                let mut i = 0;
                args.retain(|_| {
                    i += 1;
                    !gone.contains(&(i - 1))
                });
            }
        });
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if let ExprKind::Local(n) = &e.kind
                && let Some(class) = own.get(n)
            {
                e.kind = ExprKind::New { ctor: bare[*class].clone(), args: Vec::new() };
                e.ty = Type::Class((*class).clone(), Vec::new());
                numbers.renew(e);
            }
        });
        if let Some(gone) = gone.get(k) {
            let mut i = 0;
            m.params.retain(|_| {
                i += 1;
                !gone.contains(&(i - 1))
            });
        }
        if let Some(name) = called.get(k) {
            m.short = name.clone();
        }
    }
    numbers.give_back(p);
    true
}

/// The classes whose objects have no fields and no other kinds, each with a constructor that does
/// nothing.
fn bare(p: &Closed) -> HashMap<String, String> {
    let empty = |c: &str| p.classes.get(c).is_some_and(|c| c.fields.iter().all(|f| f.is_static) && !c.absent);
    let mut out = HashMap::new();
    for ((class, name), m) in &p.methods {
        let c = &p.classes[class];
        if m.kind == MethodKind::Ctor
            && m.params.is_empty()
            && c.kind == ClassKind::Class
            && !c.is_abstract
            && name.starts_with("<init>")
            && m.body.iter().flatten().all(|s| match &s.kind {
                StmtKind::Fields => true,
                StmtKind::Construct { args, .. } => args.is_empty(),
                _ => false,
            })
            && p.made(class).all(|o| o == class)
            && above(p, class).iter().all(|a| empty(a))
        {
            out.insert(class.clone(), name.clone());
        }
    }
    out
}

/// The class, and all that it extends.
fn above(p: &Closed, class: &str) -> Vec<String> {
    let mut out = vec![class.to_string()];
    let mut i = 0;
    while i < out.len() {
        let more: Vec<String> = p.supers(&out[i]).map(str::to_string).collect();
        out.extend(more.into_iter().filter(|m| p.classes.contains_key(m)));
        i += 1;
    }
    out
}

/// Whether the method only calls methods of the object that its parameter is, and hands it on to where
/// no object is needed.
fn only_called(
    m: &Method,
    name: &str,
    targets: &Targets,
    group_of: &HashMap<&MethodKey, usize>,
    found: &HashMap<Place, String>,
) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let (mut all, mut fine) = (0, 0);
    walk(
        m.body.as_deref().unwrap_or_default(),
        &mut |e| {
            all += usize::from(is(e));
            let ExprKind::Call { recv, args, .. } = &e.kind else { return };
            fine += usize::from(recv.as_deref().is_some_and(is));
            for (i, _) in args.iter().enumerate().filter(|(_, a)| is(a)) {
                let to = targets.called(e);
                let known = |k: &MethodKey| group_of.get(k).is_some_and(|g| found.contains_key(&(*g, i)));
                fine += usize::from(!to.is_empty() && to.iter().all(known));
            }
        },
        &mut |_| {},
    );
    all == fine
}

/// Whether the method does nothing but to run one of the object that it is given, as what is called
/// `accept` does, whatever has been put in place of that call.
fn only_runs(m: &Method, i: usize) -> bool {
    if m.short == "accept" && m.params.len() == 1 {
        return true;
    }
    let [s] = m.body.as_deref().unwrap_or_default() else { return false };
    let (StmtKind::Return(Some(e)) | StmtKind::Expr(e)) = &s.kind else { return false };
    matches!(&e.kind, ExprKind::Call { recv: Some(r), .. }
        if matches!(&r.kind, ExprKind::Local(n) if *n == m.params[i].name))
}
