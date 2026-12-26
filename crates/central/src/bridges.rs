//! Methods that say what they give more exactly than what they override: `String make()` for `Object
//! make()`. Who asks by the class above gets a value of any kind, and who knows the class gets a text.
//! Where what overrides a method gives unlike things, these are two methods, and the wide one calls the
//! other; so it is with what they take, where the class above says less of it. `Set<String> names()`
//! for `Collection<String> names()` is such a method too, if another one gives a list.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the type is one of a list, or of a collection or text that is not known better.
fn loose(t: &Type) -> bool {
    matches!(t, Type::List(_) | Type::Str)
}

/// Gives such methods a wide one beside them; says whether there are any. What methods without code say
/// is only there for this.
pub fn improve(p: &mut Closed) -> bool {
    let found = beside(p);
    p.methods.retain(|_, m| m.body.is_some());
    p.settle();
    found
}

fn beside(p: &mut Closed) -> bool {
    // What each class says that its methods give, by their names.
    let mut said: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for ((class, name), m) in &p.methods {
        if m.kind == MethodKind::Instance && !name.starts_with('<') {
            said.entry(name).or_default().push(class);
        }
    }
    let mut wide: HashSet<MethodKey> = HashSet::new();
    let mut made: BTreeMap<MethodKey, MethodKey> = BTreeMap::new();
    for (name, classes) in said {
        let of = |c: &str| &p.methods[&(c.to_string(), name.to_string())];
        let any = |t: &Type| *t == Type::Any;
        let is_wide =
            |c: &&str| any(&of(c).ret) || loose(&of(c).ret) || of(c).params.iter().any(|q| any(&q.ty));
        if classes.len() < 2 || !classes.iter().any(is_wide) {
            continue;
        }
        for above in classes.iter().filter(|c| is_wide(c)) {
            let m = of(above);
            let owners: BTreeSet<String> =
                p.targets(above, name).into_iter().map(|(_, owner)| owner).collect();
            let alike = |i: usize, t: &Type| {
                let types: BTreeSet<Type> = owners.iter().map(|o| bare(&part(of(o), i))).collect();
                if *t == Type::Str {
                    // What builds a text here and a text there.
                    return !types.contains(&Type::Builder);
                }
                if loose(t) {
                    // Sets here and lists there.
                    let sets = types.iter().filter(|t| matches!(t, Type::Set(_))).count();
                    return sets == 0 || sets == types.len();
                }
                !any(t) || types.len() < 2
            };
            if (0..=m.params.len()).all(|i| alike(i, &part(m, i))) {
                continue;
            }
            wide.insert((above.to_string(), name.to_string()));
            for o in owners.iter().filter(|o| signature(of(o)) != signature(m)) {
                made.insert((o.clone(), name.to_string()), (above.to_string(), name.to_string()));
            }
        }
    }
    if made.is_empty() {
        return false;
    }
    // Those of the same signature have the wide name too, and it is what calls through their classes use.
    let mut other: HashMap<MethodKey, String> = HashMap::new();
    for k in &wide {
        for c in p.classes.keys() {
            let own = (c.clone(), k.1.clone());
            let same = |m: &Method| signature(m) == signature(&p.methods[k]);
            if (p.extends(c, &k.0) || p.extends(&k.0, c)) && p.methods.get(&own).is_some_and(same) {
                other.insert(own, wide_name(&k.1));
            }
        }
    }
    let mut calls: HashMap<MethodKey, bool> = HashMap::new();
    let declaring = |class: &str, method: &str| -> bool {
        let mut open = vec![class];
        let mut seen = HashSet::new();
        // The nearest class that says something of the method says which of the two is meant.
        while !open.is_empty() {
            let known: Vec<&str> = open.iter().copied().filter(|c| p.declares(c, method)).collect();
            if !known.is_empty() {
                return known.iter().all(|c| other.contains_key(&(c.to_string(), method.to_string())));
            }
            open = open.into_iter().flat_map(|c| p.supers(c)).filter(|c| seen.insert(*c)).collect();
        }
        false
    };
    let names: HashSet<&str> = wide.iter().map(|k| &*k.1).collect();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Call { class, method, recv: Some(_), .. } = &e.kind
                    && names.contains(&**method)
                {
                    let key = (class.clone(), method.clone());
                    calls.entry(key).or_insert_with(|| declaring(class, method));
                }
            },
            &mut |_| {},
        );
    }
    let mut numbers = crate::dissolve::Numbers::take(p);
    for (k, above) in &made {
        // One above that has the method already gives what this one does.
        let known = p.all_supers(&k.0).into_iter().skip(1).any(|c| {
            let other = (c.to_string(), k.1.clone());
            made.contains_key(&other) && p.methods[&other].body.is_some()
        });
        if known {
            continue;
        }
        let (m, over) = (&p.methods[k], &p.methods[above]);
        let line = m.line;
        let mut expr = |ty: Type, kind| Expr { id: numbers.id(), ty, line, kind };
        let class = Type::Class(k.0.clone(), Vec::new());
        let this = expr(class, ExprKind::This);
        let mut args = Vec::new();
        for (q, own) in over.params.iter().zip(&m.params) {
            let given = expr(q.ty.clone(), ExprKind::Local(q.name.clone()));
            args.push(if q.ty == own.ty {
                given
            } else {
                expr(own.ty.clone(), ExprKind::Cast(Box::new(given)))
            });
        }
        let kind = ExprKind::Call {
            class: k.0.clone(),
            on: None,
            method: k.1.clone(),
            recv: Some(Box::new(this)),
            args,
            direct: false,
            targs: Vec::new(),
        };
        let value = expr(m.ret.clone(), kind);
        let kind = if over.ret == Type::Void { StmtKind::Expr(value) } else { StmtKind::Return(Some(value)) };
        let name = wide_name(&k.1);
        let new = Method { name: name.clone(), body: Some(vec![Stmt { line, kind }]), line, ..over.clone() };
        p.methods.insert((k.0.clone(), name), new);
    }
    numbers.give_back(p);
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.as_mut().unwrap_or(&mut Vec::new()), &mut |e| {
            if let ExprKind::Call { class, method, recv: Some(_), .. } = &mut e.kind
                && names.contains(&**method)
                && calls.get(&(class.clone(), method.clone())).is_some_and(|is| *is)
            {
                *method = wide_name(method);
            }
        });
    }
    let wides: Vec<MethodKey> = other.keys().cloned().collect();
    for (k, name) in other {
        let mut m = p.methods.remove(&k).expect("it was there");
        m.name.clone_from(&name);
        p.methods.insert((k.0, name), m);
    }
    for (class, name) in wides {
        let of = name.split_once('<').map_or(&*name, |(of, _)| of).to_string();
        if p.declared.remove(&(class.clone(), of.clone())) {
            p.declared.insert((class, wide_name(&of)));
        }
    }
    true
}

fn wide_name(name: &str) -> String {
    match name.split_once('/') {
        Some((of, rest)) => format!("{of}~/{rest}"),
        None => format!("{name}~"),
    }
}

/// What it gives, or takes at the place before `i`.
fn part(m: &Method, i: usize) -> Type {
    if i == 0 { m.ret.clone() } else { m.params[i - 1].ty.clone() }
}

fn signature(m: &Method) -> Vec<&Type> {
    std::iter::once(&m.ret).chain(m.params.iter().map(|q| &q.ty)).collect()
}

fn bare(t: &Type) -> Type {
    match t {
        Type::Boxed(t) => (**t).clone(),
        t => t.clone(),
    }
}
