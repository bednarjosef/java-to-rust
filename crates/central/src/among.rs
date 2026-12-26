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
    let used = by_themselves(p);
    let held = p.created.iter().filter(|c| used.contains(*c) && can_be_alone(p, c));
    held.map(|c| Among { enums: [c.clone()].into(), interfaces: above(p, c) }).collect()
}

/// The classes that a field, a parameter, a result or a container has by themselves.
fn by_themselves(p: &Closed) -> BTreeSet<String> {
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
    used
}

/// The program where the kinds of a thing have by themselves what they have from abstract classes
/// above them, if that is all that keeps most of them from being structs of their own: `Wait` has the
/// `name` that each `Order` has. Whoever has an order of any kind asks it for the name. Only for what
/// stays as it is made: what changes is kept in one place. And not for what is `kept` as it is. Gives
/// the abstract classes that have nothing left, too.
pub fn by_itself(p: &Closed, kept: &BTreeSet<String>) -> Option<(Closed, Vec<String>)> {
    let mut changed: BTreeSet<(&str, &str)> = BTreeSet::new();
    for m in p.methods.values().filter(|m| m.kind != MethodKind::Ctor) {
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Field { class, name, .. } = &target.kind
                && let Some((class, c)) = p.classes.get_key_value(class)
                && let Some(f) = c.fields.iter().find(|f| f.name == *name)
            {
                changed.insert((class.as_str(), f.name.as_str()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    let stays = |c: &str| {
        let mut fields = p.classes[c].fields.iter().filter(|f| !f.is_static);
        fields.all(|f| !changed.contains(&(c, &*f.name)))
    };
    let used = by_themselves(p);
    let has_fields = |c: &str| p.classes[c].fields.iter().any(|f| !f.is_static);
    let of_all = |c: &&String| {
        let class = &p.classes[*c];
        class.kind == ClassKind::Class
            && !class.absent
            && !p.created.contains(*c)
            && !kept.contains(*c)
            && has_fields(c)
            && stays(c)
    };
    let mut heads: BTreeSet<&str> = p.classes.keys().filter(of_all).map(String::as_str).collect();
    // Those that have fields from something else, too, stay as they are.
    let fits = |c: &str, heads: &BTreeSet<&str>| {
        let above = above(p, c);
        let state = above.iter().filter(|a| p.classes[*a].absent || has_fields(a));
        let mut names = BTreeSet::new();
        let all = above.iter().map(String::as_str).chain([c]);
        state.clone().all(|a| heads.contains(a.as_str()))
            && all.flat_map(|a| &p.classes[a].fields).filter(|f| !f.is_static).all(|f| names.insert(&f.name))
    };
    let asks = |f: &str| format!("{f}/0");
    loop {
        let wrong = heads.iter().copied().find(|h| {
            let kinds: Vec<&String> = p.made(h).collect();
            let by_itself = |c: &&&String| used.contains(**c) && stays(c);
            let below = |c: &&String| kinds.iter().any(|k| k != c && p.extends(c, k));
            // A method of the field's name gives the field, if there is one.
            let named = |f: &Field| {
                p.methods.iter().any(|((c, key), m)| {
                    *key == asks(&f.name)
                        && (p.extends(c, h) || p.extends(h, c))
                        && !(c == h && crate::common::given(m) == Some(f.name.as_str())
                            || m.body.is_none() && c != h)
                })
            };
            kinds.len() < 2
                || kinds.iter().any(below)
                || kinds.iter().filter(by_itself).count() * 2 < kinds.len()
                || !kinds.iter().all(|k| fits(k, &heads))
                || p.classes[*h].fields.iter().any(|f| !f.is_static && named(f))
        });
        match wrong {
            Some(h) => heads.remove(h),
            None => break,
        };
    }
    if heads.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut fresh = p.exprs;
    let class = |c: &str| Type::Class(c.to_string(), Vec::new());
    for h in &heads {
        let own = out.classes.get_mut(*h).expect("a class of the program");
        let (stay, fields): (Vec<Field>, Vec<Field>) =
            std::mem::take(&mut own.fields).into_iter().partition(|f| f.is_static);
        own.fields = stay;
        for f in &fields {
            let short = f.name.clone();
            let mut add = |c: &str, body: Option<Vec<Stmt>>| {
                let of = (c.to_string(), asks(&f.name));
                out.declared.insert(of.clone());
                let made = Method {
                    name: of.1.clone(),
                    short: short.clone(),
                    kind: MethodKind::Instance,
                    params: Vec::new(),
                    ret: f.ty.clone(),
                    body,
                    tparams: Vec::new(),
                    tests: Vec::new(),
                    line: 0,
                };
                out.methods.insert(of, made);
            };
            add(h, None);
            for k in p.made(h) {
                let mut next = |ty, kind| {
                    fresh += 1;
                    Expr { id: fresh - 1, ty, line: 0, kind }
                };
                let this = Box::new(next(class(k), ExprKind::This));
                let field = ExprKind::Field { obj: this, class: k.clone(), name: f.name.clone() };
                let gives = StmtKind::Return(Some(next(f.ty.clone(), field)));
                add(k, Some(vec![Stmt { line: 0, kind: gives }]));
            }
        }
        for k in p.made(h) {
            let kind = out.classes.get_mut(k).expect("a class of the program");
            kind.fields.splice(0..0, fields.iter().cloned());
        }
    }
    out.exprs = fresh;
    let emptied = heads.iter().map(ToString::to_string).collect();
    for ((owner, _), m) in &mut out.methods {
        let made = m.kind == MethodKind::Ctor && p.created.contains(owner);
        let mut change = |e: &mut Expr| {
            if made && matches!(e.kind, ExprKind::This) {
                e.ty = class(owner);
            }
            let ExprKind::Field { obj, class: of, name } = &mut e.kind else { return };
            if !heads.contains(of.as_str()) {
                return;
            }
            match &obj.ty {
                Type::Class(c, _) if p.created.contains(c) => *of = c.clone(),
                _ => {
                    let nothing = Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null };
                    let recv = Some(Box::new(std::mem::replace(&mut **obj, nothing)));
                    e.kind = ExprKind::Call {
                        class: std::mem::take(of),
                        on: None,
                        method: asks(name),
                        recv,
                        args: Vec::new(),
                        direct: false,
                        targs: Vec::new(),
                    };
                }
            }
        };
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut change));
    }
    Some((out, emptied))
}

/// The methods that the class has from an interface and that something asks an object for that it
/// knows to be of the class, those that Rust asks by itself included.
fn asked(p: &Closed, class: &str, above: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = crate::touches::UNSAID.iter().map(ToString::to_string).collect();
    let calls = |m: &Method, on: &dyn Fn(&Expr) -> bool, out: &mut Vec<String>| {
        let mut see = |x: &Expr| {
            if let ExprKind::Call { recv: Some(recv), method, .. } = &x.kind
                && on(recv)
            {
                out.push(method.clone());
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    };
    let mut open: Vec<String> = out.iter().cloned().collect();
    let known = |x: &Expr| matches!(&x.ty, Type::Class(c, _) if c == class);
    p.methods.values().for_each(|m| calls(m, &known, &mut open));
    // What these ask of the object themselves.
    let mut done = BTreeSet::new();
    while let Some(name) = open.pop() {
        if !done.insert(name.clone()) {
            continue;
        }
        let from = p.implementation(class, &name).filter(|c| above.contains(c));
        if let Some(m) = from.and_then(|c| p.methods.get(&(c, name.clone()))) {
            calls(m, &|x| matches!(x.kind, ExprKind::This), &mut open);
        }
        out.insert(name);
    }
    out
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
        let above = above(p, e);
        // An object that is held by one of the interface's does what all of them do by way of that.
        let asked = (p.classes[e].kind != ClassKind::Enum).then(|| asked(p, e, &above));
        for i in &above {
            for ((_, name), m) in p.methods.iter().filter(|((c, _), _)| c == i) {
                let own = (e.clone(), name.clone());
                if m.kind != MethodKind::Instance
                    || out.methods.contains_key(&own)
                    || asked.as_ref().is_some_and(|a| !a.contains(name))
                {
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
        // What all objects of an interface do alike, this one does as one of them.
        let alike = |key: &str| {
            p.classes[e].kind != ClassKind::Enum
                && !p.declares_itself(e, key)
                && above.iter().any(|i| p.implementation(i, key).is_some())
        };
        let methods: BTreeMap<String, Method> = p
            .methods
            .iter()
            .filter(|((c, key), m)| {
                c == e && m.kind == MethodKind::Instance && !itself.contains(&key.as_str()) && !alike(key)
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
