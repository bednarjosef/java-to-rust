//! Enums whose constants are used together with the objects of classes: `Actor` is an interface that
//! the class `Rabbit` and the enum `Season` implement. A constant has nothing that changes and is
//! compared by its name; an object is what it is. So the interface gets a class of its own for the
//! constants, which holds one, and the enum goes back to being nothing but an enum:
//! `enum Actor { Rabbit(Rabbit), Season(Season) }`.
//!
//! Here the enum gets what it had from its interfaces; [`crate::unions`] then puts the constants
//! into that class wherever they go to a place for any object of the interface.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{BTreeMap, BTreeSet};

/// The enums that need such a class, and the interfaces that they share with classes.
#[derive(Default)]
pub struct Among {
    pub enums: BTreeSet<String>,
    pub interfaces: BTreeSet<String>,
}

pub fn find(p: &Closed) -> Among {
    let enums: BTreeMap<&String, BTreeSet<String>> = p
        .classes
        .iter()
        .filter(|(_, c)| c.kind == ClassKind::Enum && !c.constants.is_empty())
        .map(|(name, _)| (name, above(p, name)))
        .collect();
    let constant = |c: &str| enums.keys().any(|e| p.extends(c, e));
    let mut out = Among {
        enums: BTreeSet::new(),
        interfaces: p
            .created
            .iter()
            .filter(|c| !constant(c))
            .flat_map(|c| above(p, c))
            .filter(|i| p.classes[i].kind == ClassKind::Interface)
            .collect(),
    };
    loop {
        let more = enums
            .iter()
            .find(|(e, above)| !out.enums.contains(**e) && above.iter().any(|i| out.interfaces.contains(i)));
        let Some((e, above)) = more else { break };
        out.enums.insert((*e).clone());
        out.interfaces.extend(above.iter().cloned());
    }
    out.interfaces.retain(|i| out.enums.iter().any(|e| p.extends(e, i)));
    out
}

/// The classes that the program also uses by themselves, and not only as one of the kinds of objects
/// of an interface: `Version[] versions` where a `Version` is also one of the things with a label.
/// Such a class is a struct of its own, and the enum for the interface holds one.
pub fn alone(p: &Closed) -> Vec<Among> {
    let named = |t: &Type, f: &mut dyn FnMut(&str)| {
        fn go(t: &Type, f: &mut dyn FnMut(&str)) {
            if let Type::Class(c, _) = t {
                f(c);
            }
            match t {
                Type::Fn(p, r) => p.iter().chain([&**r]).for_each(|t| go(t, f)),
                t => t.parts().iter().for_each(|t| go(t, f)),
            }
        }
        go(t, f);
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut see = |t: &Type| named(t, &mut |c| _ = used.insert(c.to_string()));
    p.classes.values().flat_map(|c| &c.fields).for_each(|f| see(&f.ty));
    p.statics.iter().for_each(|s| see(&s.ty));
    for m in p.methods.values() {
        m.params.iter().for_each(|x| see(&x.ty));
        if m.kind != MethodKind::Ctor {
            see(&m.ret);
        }
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { ty, init: Some(e), .. } if !matches!(ty, Type::Class(..)) => {
                see(ty);
                see(&e.ty);
            }
            StmtKind::Each { ty, .. } => see(ty),
            _ => {}
        });
    }
    let held = p.created.iter().filter(|c| used.contains(*c) && can_be_alone(p, c));
    held.map(|c| Among { enums: [c.clone()].into(), interfaces: above(p, c) }).collect()
}

/// Whether the class can be a struct of its own that the enum for its interface holds.
pub fn can_be_alone(p: &Closed, name: &str) -> bool {
    let plain = |c: &String| {
        let c = &p.classes[c];
        !c.absent
            && !c.fields.iter().any(|f| !f.is_static)
            && matches!(c.kind, ClassKind::Interface | ClassKind::Class)
    };
    let c = &p.classes[name];
    let above = above(p, name);
    let kin = |k: &&String| *k != name;
    matches!(c.kind, ClassKind::Class | ClassKind::Record)
        && !c.absent
        && !above.is_empty()
        && above.iter().all(plain)
        && c.fields.iter().any(|f| !f.is_static)
        && !p.created.iter().filter(kin).any(|k| p.extends(k, name))
        && p.created.iter().filter(kin).any(|k| above.iter().any(|a| p.extends(k, a)))
}

/// The classes that `class` extends or implements, directly or not.
fn above(p: &Closed, class: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut open = vec![class.to_string()];
    while let Some(c) = open.pop() {
        for s in p.supers(&c).filter(|s| p.classes.contains_key(*s)) {
            if out.insert(s.to_string()) {
                open.push(s.to_string());
            }
        }
    }
    out
}

/// The program where each of the enums has all methods of its interfaces itself.
pub fn apart(p: &Closed, among: &Among) -> Result<Closed, String> {
    let mut out = p.clone();
    let class = |c: &str| Type::Class(c.to_string(), Vec::new());
    for e in &among.enums {
        for i in above(p, e) {
            for ((_, name), m) in p.methods.iter().filter(|((c, _), _)| *c == i) {
                let own = (e.clone(), name.clone());
                if m.kind != MethodKind::Instance || out.methods.contains_key(&own) {
                    continue;
                }
                let from = p.implementation(e, name).map(|c| (c, name.clone()));
                let mut m = from.map_or(m, |k| &p.methods[&k]).clone();
                rewrite_stmts(m.body.get_or_insert_default(), &mut |x| {
                    let id = x.id;
                    x.id = out.exprs;
                    out.exprs += 1;
                    if p.needed.contains(&id) {
                        out.needed.insert(x.id);
                    }
                    if p.untested.contains(&id) {
                        out.untested.insert(x.id);
                    }
                    if matches!(x.kind, ExprKind::This) {
                        x.ty = class(e);
                    }
                });
                if p.implementation(e, name).is_none() {
                    m.body = None;
                }
                out.methods.insert(own, m);
            }
        }
    }
    // Calls that go to a constant go to its enum.
    let of = |t: &Type| {
        let Type::Class(c, _) = t else { return None };
        among.enums.iter().find(|e| p.extends(c, e))
    };
    let mut wrong = None;
    for ((owner, _), m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |x| {
            if let ExprKind::Call { class, recv: Some(recv), method, direct, .. } = &mut x.kind
                && among.interfaces.contains(class)
                && let Some(e) = of(&recv.ty)
            {
                if *direct && p.methods.get(&(e.clone(), method.clone())).is_some_and(|m| m.body.is_some()) {
                    wrong =
                        Some(p.place(owner, x.line) + ": a constant's method that calls the one it replaces");
                }
                *class = e.clone();
            }
        });
    }
    wrong.map_or(Ok(out), |w| Err(format!("line {w}")))
}

/// What the class for the constants of `e` is called.
pub fn holder(p: &Closed, e: &str) -> String {
    format!("{e}.{}", p.classes[e].short)
}

/// Adds the classes that hold the constants, and takes the enums from their interfaces.
/// `missing`: whether a method of theirs can return nothing.
pub fn declare(p: &mut Closed, among: &Among, value: &str, missing: &dyn Fn(&MethodKey) -> bool) {
    let expr = |ty: &Type, kind| Expr { id: 0, ty: ty.clone(), line: 0, kind };
    let stmt = |kind| Stmt { line: 0, kind };
    // What the calls that go to any object of an interface get.
    let mut asked: BTreeMap<MethodKey, Type> = BTreeMap::new();
    for m in p.methods.values() {
        let mut see = |x: &Expr| {
            if let ExprKind::Call { class, method, .. } = &x.kind
                && among.interfaces.contains(class)
            {
                asked.insert((class.clone(), method.clone()), x.ty.clone());
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    for e in &among.enums {
        let name = holder(p, e);
        let above = above(p, e);
        // What nothing asks of an object of the interface goes again. That it has the text, and is
        // the same as another one, by what it holds, a record does by itself.
        let itself = ["toString/0", "equals/1", "hashCode/0"];
        let methods: BTreeMap<String, Method> = p
            .methods
            .iter()
            .filter(|((c, key), m)| {
                c == e && { c == e && m.kind == MethodKind::Instance && !itself.contains(&key.as_str()) }
            })
            .map(|((_, key), m)| (key.clone(), m.clone()))
            .collect();
        let source = p.classes.get_mut(e).expect("an enum of the program");
        let shared = |s: &Type| matches!(s, Type::Class(c, _) if among.interfaces.contains(c));
        let (supers, rest) = std::mem::take(&mut source.supers).into_iter().partition(shared);
        source.supers = rest;
        let of = Type::Class(e.clone(), Vec::new());
        let own = Type::Class(name.clone(), Vec::new());
        let field =
            Field { name: value.into(), ty: of.clone(), is_static: false, is_final: true, at: 0, init: None };
        let holder = Class {
            name: name.clone(),
            short: source.short.clone(),
            kind: ClassKind::Record,
            params: Vec::new(),
            is_abstract: false,
            absent: false,
            supers,
            fields: vec![field],
            methods: Vec::new(),
            constants: Vec::new(),
            file: source.file.clone(),
            source: Some(source.source.clone().unwrap_or_else(|| e.clone())),
            place: source.place,
        };
        p.classes.insert(name.clone(), holder);
        p.kinds.insert(name.clone(), (name.clone(), Vec::new()));
        p.created.insert(name.clone());
        let held = || {
            let this = expr(&own, ExprKind::This);
            expr(&of, ExprKind::Field { obj: Box::new(this), class: name.clone(), name: value.into() })
        };
        let made = |of| expr(&own, ExprKind::New { ctor: "<init>/1".into(), args: vec![of] });
        let mut add = |key: &str, kind, params, ret, does| {
            let short = key.split('/').next().unwrap_or(key).to_string();
            let body = Some(vec![stmt(does)]);
            let m = Method {
                name: key.into(),
                short,
                kind,
                params,
                ret,
                body,
                tparams: Vec::new(),
                tests: Vec::new(),
                line: 0,
            };
            p.methods.insert((name.clone(), key.to_string()), m);
        };
        let shown = expr(&Type::Str, ExprKind::Op("text".into(), vec![held()]));
        add("toString/0", MethodKind::Instance, Vec::new(), Type::Str, StmtKind::Return(Some(shown)));
        for (key, m) in methods {
            let args = m.params.iter().map(|p| expr(&p.ty, ExprKind::Local(p.name.clone()))).collect();
            let kind = ExprKind::Call {
                class: e.clone(),
                on: None,
                method: key.clone(),
                recv: Some(Box::new(held())),
                args,
                direct: false,
                targs: Vec::new(),
            };
            let call = expr(&m.ret, kind);
            // One that returns more of what the object is than the interface says.
            let said = above.iter().filter_map(|i| asked.get(&(i.clone(), key.clone())));
            let ret = said.into_iter().find(|r| **r != m.ret).cloned().unwrap_or(m.ret.clone());
            let call = if ret == m.ret || m.ret != of {
                call
            } else if missing(&(e.clone(), key.clone())) {
                crate::unions::mapped(call, ret.clone(), made)
            } else {
                made(call)
            };
            let does = if m.ret == Type::Void { StmtKind::Expr(call) } else { StmtKind::Return(Some(call)) };
            add(&key, MethodKind::Instance, m.params.clone(), ret, does);
        }
        let one = crate::generate::snake(&p.classes[e].short);
        let given = expr(&of, ExprKind::Local(one.clone()));
        let set = expr(&of, ExprKind::Assign { target: Box::new(held()), value: Box::new(given) });
        let params = vec![Param { name: one, ty: of.clone() }];
        add("<init>/1", MethodKind::Ctor, params, own.clone(), StmtKind::Expr(set));
    }
    p.settle();
}
