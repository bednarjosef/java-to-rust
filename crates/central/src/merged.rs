//! A class that no object is of, but for those of the one class that extends it, is a part of that
//! class: `HashSet` of `Names extends HashSet<String>`, or an abstract class with only one kind left.
//! What it has goes to the class below, and with it what is known of the one goes for the other.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// Puts such classes into the one below; says whether there were any.
pub fn merge(p: &mut Closed) -> bool {
    let mut changed = false;
    while let Some((above, below)) = pair(p) {
        one(p, &above, &below);
        p.settle();
        changed = true;
    }
    changed
}

/// A class and the only one that extends it.
fn pair(p: &Closed) -> Option<(String, String)> {
    let mut below: HashMap<&str, Vec<&str>> = HashMap::new();
    for (name, c) in &p.classes {
        for s in &c.supers {
            if let Type::Class(s, _) = s {
                below.entry(s).or_default().push(name);
            }
        }
    }
    let plain = |c: &Class| c.kind == ClassKind::Class && !c.absent && c.constants.is_empty();
    p.classes.iter().find_map(|(name, c)| {
        let [one] = below.get(name.as_str())?[..] else { return None };
        let other = &p.classes[one];
        let own = |c: &Class| c.fields.iter().map(|f| f.name.clone()).collect::<HashSet<_>>();
        let extends = matches!(&other.supers[..], [Type::Class(first, _), ..] if first == name);
        (plain(c)
            && plain(other)
            && extends
            && p.created.contains(one)
            && !p.created.contains(name)
            && own(c).is_disjoint(&own(other)))
        .then(|| (name.clone(), one.to_string()))
    })
}

fn one(p: &mut Closed, above: &str, below: &str) {
    let to = |c: &mut String| {
        if c == above {
            *c = below.to_string();
        }
    };
    let from = Class { fields: Vec::new(), methods: Vec::new(), ..p.classes[above].clone() };
    // What the class below does in its own way is another method of it, for `super.add(x)`.
    let mut others: HashMap<String, String> = HashMap::new();
    let own: Vec<MethodKey> = p
        .methods
        .iter()
        .filter(|(k, m)| k.0 == above && m.kind == MethodKind::Instance)
        .map(|(k, _)| k.clone())
        .collect();
    for k in own {
        let mut m = p.methods.remove(&k).expect("a key");
        let mut name = k.1.clone();
        let has = p.methods.get(&(below.to_string(), name.clone())).is_some_and(|m| m.body.is_some());
        if has {
            if m.body.is_none() {
                continue;
            }
            let (first, rest) = name.split_once('/').unwrap_or((&name, "0"));
            name = format!("{first}Of{}/{rest}", from.short);
            m.name.clone_from(&name);
            others.insert(k.1.clone(), name.clone());
        }
        let to = (below.to_string(), name);
        let of = p.moved.remove(&k).unwrap_or_else(|| from.clone());
        p.moved.insert(to.clone(), of);
        p.methods.insert(to, m);
    }
    let said: Vec<String> = p.declared.iter().filter(|k| k.0 == above).map(|k| k.1.clone()).collect();
    for name in said {
        p.declared.insert((below.to_string(), name));
    }
    p.called = std::mem::take(&mut p.called)
        .into_iter()
        .map(|((mut k, class), name)| {
            to(&mut k.0);
            ((k, class), name)
        })
        .collect();
    let mut named = |t: &mut Type| *t = with(t, above, below);
    let mut plain = |e: &mut Expr| match &mut e.kind {
        ExprKind::Call { class, method, recv: Some(_), direct, .. } if class == above => {
            to(class);
            if let (true, Some(other)) = (*direct, others.get(method)) {
                method.clone_from(other);
            }
        }
        ExprKind::Field { class, .. } => to(class),
        _ => {}
    };
    let mut change = |e: &mut Expr| {
        crate::phantom::expr_types(e, &mut named);
        plain(e);
    };
    let mut up = p.classes[above].clone();
    let fields = std::mem::take(&mut up.fields);
    let (fixed, own): (Vec<Field>, Vec<Field>) = fields.into_iter().partition(|f| f.is_static);
    up.fields = fixed;
    let supers = std::mem::take(&mut up.supers);
    let has = |class: &str| class == above;
    let kept = !up.fields.is_empty()
        || p.methods.keys().any(|k| has(&k.0))
        || p.statics.iter().any(|s| has(&s.class))
        || has(&p.entry.0);
    match kept {
        true => p.classes.insert(above.to_string(), up),
        false => p.classes.remove(above),
    };
    p.declared.retain(|k| k.0 != above);
    let c = p.classes.get_mut(below).expect("a class");
    c.fields.splice(..0, own);
    c.supers.remove(0);
    let more: Vec<Type> = c.supers.iter().filter(|s| !supers.contains(s)).cloned().collect();
    c.supers = supers;
    c.supers.extend(more);
    for c in p.classes.values_mut() {
        c.supers.iter_mut().for_each(|t| *t = with(t, above, below));
        for f in &mut c.fields {
            f.ty = with(&f.ty, above, below);
            f.init.iter_mut().for_each(|e| rewrite(e, &mut change));
        }
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut change));
    }
    for s in &mut p.statics {
        s.ty = with(&s.ty, above, below);
        s.init.iter_mut().for_each(|e| rewrite(e, &mut change));
    }
    for m in p.methods.values_mut() {
        crate::phantom::method_types(m, &mut |t| *t = with(t, above, below));
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut plain));
    }
}

fn with(t: &Type, above: &str, below: &str) -> Type {
    match t {
        Type::Class(c, _) if c == above => Type::Class(below.to_string(), Vec::new()),
        Type::Class(..) => t.clone(),
        t => t.map(&mut |t| with(t, above, below)),
    }
}
