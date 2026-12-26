//! Objects that are nothing but what they hold. The library's own classes that a program needs beside
//! classes of its own often do no more, once the program is seen as a whole, than keep a list or a text
//! that they were made with: that list or text goes where the object did.
//!
//! And an object of an inner class that has nothing but the object around it is that object: the host
//! that a hook asks for what it has to know of the tower that threw it, `new HookHost() { .. }` in the
//! tower, is the tower, and what it answers are methods of the tower.

use crate::dissolve::takes_fields;
use crate::ir::*;
use crate::phantom::{class_types, expr_types, method_types};
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// What an object of an inner class calls the one around it.
const AROUND: &str = "outer";

/// Takes such objects away; says whether there were any.
pub fn without(p: &mut Closed) -> bool {
    let mut found: HashMap<String, Type> = HashMap::new();
    for (name, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class) {
        let mut own = c.fields.iter().filter(|f| !f.is_static);
        if let (Some(only), None, true) = (own.next(), own.next(), p.created.contains(name))
            && only.is_final
            && (name.starts_with("java.") || is_inner(p, name, only))
            && p.created.iter().all(|o| o == name || !p.extends(o, name))
        {
            found.insert(name.clone(), only.ty.clone());
        }
    }
    if found.is_empty() {
        return false;
    }
    let used = crate::plan::used_types(p);
    found.retain(|name, _| p.supers(name).all(|above| !used.contains(above)));
    for ((class, name), m) in &p.methods {
        if m.kind == MethodKind::Ctor && !takes_fields(name) {
            found.remove(class);
        }
    }
    // What it was made with besides, or what a class above it has, would be lost.
    crate::dissolve::each_expr(p, &mut |e| {
        if let (ExprKind::New { args, .. }, Type::Class(c, _)) = (&e.kind, &e.ty)
            && args.len() != 1
        {
            found.remove(c);
        }
    });
    let stay = others(p, &found);
    found.retain(|c, _| !stay.contains(c));
    // One in another one is that when the other one is what is around it.
    let again = found.clone();
    found.retain(|_, held| !is_one(held, &again));
    if found.is_empty() {
        return false;
    }
    let moved = moved(p, &found);
    let mut held = |t: &mut Type| *t = with(t, &found);
    for c in p.classes.values_mut() {
        let supers = c.supers.clone();
        class_types(c, &mut held);
        c.supers = supers;
    }
    for s in &mut p.statics {
        held(&mut s.ty);
    }
    let mut plain = |e: &mut Expr| {
        let inner = match &mut e.kind {
            ExprKind::New { args, .. } if is_one(&e.ty, &found) => args.pop(),
            ExprKind::Field { obj, class, .. } if found.contains_key(class) => Some(std::mem::replace(
                &mut **obj,
                Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null },
            )),
            _ => None,
        };
        if let Some(inner) = inner {
            *e = inner;
        }
        if let ExprKind::Call { class, method, recv: Some(_), .. } = &mut e.kind
            && let Some((to, name)) = moved.get(&(class.clone(), method.clone()))
        {
            class.clone_from(to);
            method.clone_from(name);
        }
        expr_types(e, &mut |t| *t = with(t, &found));
    };
    for s in &mut p.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut plain));
    }
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut plain));
        method_types(m, &mut |t| *t = with(t, &found));
    }
    for (from, to) in moved {
        let mut m = p.methods.remove(&from).expect("a key");
        m.name.clone_from(&to.1);
        let of = p.moved.remove(&from).unwrap_or_else(|| Class {
            fields: Vec::new(),
            methods: Vec::new(),
            ..p.classes[&from.0].clone()
        });
        p.moved.insert(to.clone(), of);
        p.declared.insert(to.clone());
        p.called = std::mem::take(&mut p.called)
            .into_iter()
            .map(|((k, class), name)| ((if k == from { to.clone() } else { k }, class), name))
            .collect();
        p.methods.insert(to, m);
    }
    p.methods.retain(|k, m| !is_own(k, m, &found));
    p.created.retain(|c| !found.contains_key(c));
    p.settle();
    true
}

/// Whether the field is all that an object of an inner class has, and what is around it can have its
/// methods.
fn is_inner(p: &Closed, name: &str, only: &Field) -> bool {
    let around = match &only.ty {
        Type::Class(around, _) if around != name && !p.lone.contains(around) => p.classes.get(around),
        _ => None,
    };
    let instance = |m: &Method| m.kind != MethodKind::Static && m.body.is_some();
    let own = p.classes[name].fields.len() == 1 && p.entry.0 != name;
    own && only.name == AROUND
        && around.is_some_and(|c| c.kind == ClassKind::Class && !c.absent)
        && p.methods.iter().filter(|(k, _)| k.0 == name).all(|(_, m)| instance(m))
}

/// The methods of the inner classes, and whose they are now: another one of the name keeps it.
fn moved(p: &Closed, found: &HashMap<String, Type>) -> BTreeMap<MethodKey, MethodKey> {
    let mut out: BTreeMap<MethodKey, MethodKey> = BTreeMap::new();
    let mut new: HashSet<MethodKey> = HashSet::new();
    for (k, _) in p.methods.iter().filter(|(k, m)| is_own(k, m, found) && m.kind == MethodKind::Instance) {
        if k.0.starts_with("java.") {
            continue;
        }
        let Type::Class(around, _) = &found[&k.0] else { continue };
        let related = |c: &String| c == around || p.extends(c, around) || p.extends(around, c);
        let family: Vec<&String> = p.classes.keys().filter(|c| related(c)).collect();
        let has = |name: &str| {
            family.iter().any(|c| {
                let key = ((*c).clone(), name.to_string());
                p.methods.contains_key(&key) || p.declared.contains(&key) || new.contains(&key)
            })
        };
        let (first, rest) = k.1.split_once('/').unwrap_or((&k.1, "0"));
        let of = format!("{first}Of{}", p.classes[&k.0].short);
        let names = std::iter::once(k.1.clone()).chain((1..).map(|n| match n {
            1 => format!("{of}/{rest}"),
            n => format!("{of}{n}/{rest}"),
        }));
        let name = names.into_iter().find(|n| !has(n)).expect("there are numbers enough");
        new.insert((around.clone(), name.clone()));
        out.insert(k.clone(), (around.clone(), name));
    }
    out
}

/// Whether it is a method of such an object, or makes one.
fn is_own(k: &MethodKey, m: &Method, found: &HashMap<String, Type>) -> bool {
    m.kind != MethodKind::Static && found.contains_key(&k.0)
}

fn is_one(t: &Type, found: &HashMap<String, Type>) -> bool {
    matches!(t, Type::Class(c, _) if found.contains_key(c))
}

fn with(t: &Type, found: &HashMap<String, Type>) -> Type {
    match t {
        Type::Class(c, _) if found.contains_key(c) => with(&found[c], found),
        Type::Class(..) => t.clone(),
        t => t.map(&mut |t| with(t, found)),
    }
}

/// Those whose objects are more than that to something: they are compared, or stand where any object can.
fn others(p: &Closed, found: &HashMap<String, Type>) -> HashSet<String> {
    let class = |t: &Type| match t {
        Type::Class(c, _) if found.contains_key(c) => Some(c.clone()),
        _ => None,
    };
    // How often there is a value of the class, less how often it stands where one is expected.
    let count: RefCell<HashMap<String, isize>> = RefCell::default();
    let see = |t: &Type, by: isize| {
        if let Some(c) = class(t) {
            *count.borrow_mut().entry(c).or_default() += by;
        }
    };
    let expected = |e: &Expr, to: &Type| {
        if class(&e.ty).is_some() && class(&e.ty) == class(to) {
            see(&e.ty, -1);
        }
    };
    let look = |e: &Expr| {
        see(&e.ty, 1);
        match &e.kind {
            ExprKind::Field { obj, class, .. } => expected(obj, &Type::Class(class.clone(), Vec::new())),
            ExprKind::Assign { target, value } => {
                expected(target, &target.ty);
                expected(value, &target.ty);
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                expected(l, &l.ty);
            }
            ExprKind::Cond { t, e: other, .. } => [t, other].iter().for_each(|x| expected(x, &e.ty)),
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                if let ExprKind::Call { class, recv: Some(recv), .. } = &e.kind
                    && !class.starts_with("java.")
                {
                    expected(recv, &Type::Class(class.clone(), Vec::new()));
                }
                let to = targets(p, e);
                for (i, a) in args.iter().enumerate() {
                    let takes = |k: &MethodKey| {
                        p.methods.get(k).and_then(|m| m.params.get(i)).is_some_and(|q| q.ty == a.ty)
                    };
                    if !to.is_empty() && to.iter().all(takes) {
                        expected(a, &a.ty);
                    }
                }
            }
            ExprKind::Op(op, args) if matches!(op.as_str(), "needed" | "non_null") => {
                expected(&args[0], &e.ty)
            }
            _ => {}
        }
    };
    // Whoever asks one of them for something else than what it holds has it as a receiver.
    let gone = |k: &MethodKey, m: &Method| {
        is_own(k, m, found) && (k.0.starts_with("java.") || m.kind == MethodKind::Ctor)
    };
    for m in p.methods.iter().filter(|(k, m)| !gone(k, m)).map(|(_, m)| m) {
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| look(e), &mut |s| match &s.kind {
            StmtKind::Let { ty, init: Some(e), .. } => expected(e, ty),
            StmtKind::Expr(e) => expected(e, &e.ty),
            _ => {}
        });
        crate::copies::returned(m, &mut |e| expected(e, &m.ret));
    }
    for s in &p.statics {
        s.init.iter().for_each(|e| {
            walk_expr(e, &mut |e| look(e), &mut |_| {});
            expected(e, &s.ty);
        });
    }
    for c in p.classes.values() {
        c.constants.iter().flat_map(|k| &k.args).for_each(|e| walk_expr(e, &mut |e| look(e), &mut |_| {}));
    }
    count.into_inner().into_iter().filter(|(_, n)| *n > 0).map(|(c, _)| c).collect()
}
