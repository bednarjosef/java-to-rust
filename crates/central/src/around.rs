//! The object around an object is called what it is.
//!
//! ```text
//! class Oven {                                struct Timer {
//!     class Timer {                               oven: OvenId,
//!         void ring() { open(); }                 left: i32,
//!         int left;                           }
//! ```
//!
//! An object of an inner class, and one of a function that is an object, has the one that it was made in
//! under the name `outer`, as long as the passes look for it. In the end that says nothing: it is named
//! after its class, or the class at the top of its family, which all inner classes of a family then
//! have under one name.

use crate::ir::*;
use crate::specialize::{Closed, declared, rename};
use hashbrown::{HashMap, HashSet};

const OUTER: &str = "outer";

/// Names the objects around others.
pub fn improve(p: &mut Closed) {
    let mut new: HashMap<String, String> = HashMap::new();
    for c in p.classes.values() {
        let field = c.fields.iter().find(|f| !f.is_static && f.name == OUTER);
        if let Some(Type::Class(of, _)) = field.map(|f| &f.ty)
            && is_around(p, of, &c.name)
        {
            let has: HashSet<&str> =
                relatives(p, &c.name).flat_map(|c| &c.fields).map(|f| &*f.name).collect();
            if let Some(name) = names(p, of).into_iter().find(|n| !has.contains(n.as_str())) {
                new.insert(c.name.clone(), name);
            }
        }
    }
    // A class and those below it know the field by one name.
    let known = new.clone();
    new.retain(|c, name| {
        known.iter().all(|(other, n)| *n == *name || !p.extends(c, other) && !p.extends(other, c))
    });
    let mut handed = Vec::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let Some(Type::Class(of, _)) = m.params.iter().find(|q| q.name == OUTER).map(|q| &q.ty) else {
            continue;
        };
        let taken = m.params.iter().map(|q| q.name.clone());
        let taken: HashSet<String> = taken.chain(declared(m.body.as_deref().unwrap_or_default())).collect();
        if is_around(p, of, &k.0)
            && let Some(name) = names(p, of).into_iter().find(|n| !taken.contains(n))
        {
            handed.push((k.clone(), name));
        }
    }
    for (k, name) in handed {
        let m = p.methods.get_mut(&k).expect("a method that was just there");
        m.params.iter_mut().filter(|q| q.name == OUTER).for_each(|q| q.name.clone_from(&name));
        let to = HashMap::from([(OUTER.to_string(), ExprKind::Local(name))]);
        m.body.iter_mut().for_each(|b| rename(b, &to));
    }
    if new.is_empty() {
        return;
    }
    let mut change = |e: &mut Expr| {
        if let ExprKind::Field { class, name, .. } = &mut e.kind
            && name == OUTER
            && let Some(other) = new.get(class)
        {
            name.clone_from(other);
        }
    };
    p.methods.values_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, &mut change));
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut change));
    for c in p.classes.values_mut() {
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut change));
        for f in &mut c.fields {
            f.init.iter_mut().for_each(|e| rewrite(e, &mut change));
            if !f.is_static
                && f.name == OUTER
                && let Some(other) = new.get(&c.name)
            {
                f.name.clone_from(other);
            }
        }
    }
    let place = |(class, name): (String, String)| match new.get(&class).filter(|_| name == OUTER) {
        Some(other) => (class, other.clone()),
        None => (class, name),
    };
    p.waits = std::mem::take(&mut p.waits).into_iter().map(place).collect();
    p.joined = std::mem::take(&mut p.joined).into_iter().map(|(k, of)| (place(k), of)).collect();
}

/// Whether objects of the class are made inside of one of the class `of`: a field that the program
/// itself calls `outer` can be anything.
fn is_around(p: &Closed, of: &str, class: &str) -> bool {
    let within = |around: &str| {
        let around = around.split('<').next().unwrap_or(around);
        class.strip_prefix(around).is_some_and(|rest| rest.starts_with(['.', '$']))
    };
    class.contains("$Lambda") || p.classes.keys().any(|c| within(c) && (p.extends(of, c) || p.extends(c, of)))
}

/// The class, and those above and below it.
fn relatives<'a>(p: &'a Closed, class: &'a str) -> impl Iterator<Item = &'a Class> {
    p.classes.values().filter(move |c| p.extends(&c.name, class) || p.extends(class, &c.name))
}

/// What an object of the class can be called: after the class at the top of its family, or its own.
fn names(p: &Closed, class: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut at = p.classes.get(class);
    while let Some(c) = at {
        all.extend(name(&c.short));
        at = c.supers.iter().find_map(|s| match s {
            Type::Class(n, _) => p.classes.get(n).filter(|c| c.kind != ClassKind::Interface),
            _ => None,
        });
    }
    all.reverse();
    all
}

/// The name for an object of a class of that name, if it has one.
fn name(short: &str) -> Option<String> {
    let first = short.chars().next().filter(|c| c.is_alphabetic())?;
    let name: String = first.to_lowercase().chain(short.chars().skip(1)).collect();
    let plain = name.chars().all(char::is_alphanumeric);
    (plain && !short.starts_with("Anonymous") && !crate::generate::named::is_keyword(&name)).then_some(name)
}
