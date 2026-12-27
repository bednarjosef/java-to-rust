//! An object that keeps another one only to ask it for a field or two, which never change, keeps what
//! is in them instead.
//!
//! ```text
//! Order(int id) { this.id = id; this.receipt = new Receipt(this); }   // reads order.id
//! ```
//!
//! is `Order { id, receipt: Receipt { order_id: id } }`: a part that leads back to what it is a part of
//! needs a list of all orders and the place in it where that one is.

use crate::construct;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use hashbrown::{HashMap, HashSet};

type FieldKey = (String, String);

/// Makes such objects of the program keep fields; says whether there were any.
pub fn keepers(p: &mut Closed) -> bool {
    let mut all = candidates(p);
    if !all.is_empty() {
        let asked = only_asked(p, &all);
        all.retain(|(key, _)| asked.contains(key));
    }
    if all.is_empty() {
        return false;
    }
    let lone = crate::only::only(p);
    let mut about = About::new(p);
    let mut any = false;
    for (key, of) in all {
        // What the program has only one of is not handed around at all in the end.
        if !lone.contains(&of)
            && let Some(kept) = kept(p, &about, &key, &of)
        {
            instead(p, &key, &kept);
            about = About::new(p);
            any = true;
        }
    }
    any
}

/// The methods that make objects of each class or have to do with their fields, and its constructors.
struct About(HashMap<String, Vec<MethodKey>>);

impl About {
    fn new(p: &Closed) -> About {
        let mut out: HashMap<String, Vec<MethodKey>> = HashMap::new();
        for (k, m) in &p.methods {
            let classes = std::cell::RefCell::new(HashSet::new());
            let see = |class: &str| {
                let mut classes = classes.borrow_mut();
                if !classes.contains(class) {
                    classes.insert(class.to_string());
                }
            };
            if m.kind == MethodKind::Ctor {
                see(&k.0);
            }
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| match (&e.kind, &e.ty) {
                    (ExprKind::Field { class, .. }, _) | (ExprKind::New { .. }, Type::Class(class, _)) => {
                        see(class);
                    }
                    _ => {}
                },
                &mut |s| {
                    if let StmtKind::Construct { on: Type::Class(c, _), .. } = &s.kind {
                        see(c);
                    }
                },
            );
            for class in classes.into_inner() {
                out.entry(class).or_default().push(k.clone());
            }
        }
        About(out)
    }

    fn methods<'a>(&self, p: &'a Closed, class: &str) -> Vec<(&'a MethodKey, &'a Method)> {
        let all = self.0.get(class).into_iter().flatten();
        all.filter_map(|k| p.methods.get_key_value(k)).collect()
    }
}

/// The fields that hold an object of a class which made theirs: the field, and the class.
fn candidates(p: &Closed) -> Vec<(FieldKey, String)> {
    // By what is made: who makes it.
    let mut makers: HashMap<&str, HashSet<&str>> = HashMap::new();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                let ExprKind::New { args, .. } = &e.kind else { return };
                let Type::Class(made, _) = &e.ty else { return };
                for a in args {
                    if let (ExprKind::This, Type::Class(by, _)) = (&a.kind, &a.ty) {
                        makers.entry(made).or_default().insert(by);
                    }
                }
            },
            &mut |_| {},
        );
    }
    let mut out = Vec::new();
    for (name, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class) {
        let Some(by) = makers.get(name.as_str()) else { continue };
        for f in c.fields.iter().filter(|f| !f.is_static) {
            if let Type::Class(of, _) = &f.ty
                && by.iter().any(|by| p.extends(by, of))
            {
                out.push(((name.clone(), f.name.clone()), of.clone()));
            }
        }
    }
    out
}

/// Those of the fields that stand nowhere but where the object is asked for something, and once in each
/// constructor.
fn only_asked(p: &Closed, all: &[(FieldKey, String)]) -> HashSet<FieldKey> {
    let mut left: HashMap<&str, HashMap<&str, isize>> = HashMap::new();
    for ((class, name), _) in all {
        left.entry(class).or_default().insert(name, 0);
    }
    for (class, _) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor).map(|(k, _)| k) {
        left.get_mut(class.as_str()).into_iter().flatten().for_each(|(_, n)| *n -= 1);
    }
    let mut count = |e: &Expr, by: isize| {
        if let ExprKind::Field { class, name, .. } = &e.kind
            && let Some(n) = left.get_mut(class.as_str()).and_then(|f| f.get_mut(name.as_str()))
        {
            *n += by;
        }
    };
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                count(e, 1);
                if let ExprKind::Field { obj, .. } = &e.kind {
                    count(obj, -1);
                }
            },
            &mut |_| {},
        );
    }
    let mut out = HashSet::new();
    for (class, fields) in left {
        let asked = fields.into_iter().filter(|(_, n)| *n == 0);
        out.extend(asked.map(|(name, _)| (class.to_string(), name.to_string())));
    }
    out
}

/// What is kept instead: each field of the other object with its new name, and the place of the
/// parameter that each constructor has the object from.
struct Kept {
    fields: Vec<(FieldKey, String, Type)>,
    ctors: HashMap<MethodKey, usize>,
}

fn kept(p: &Closed, about: &About, key: &FieldKey, of: &str) -> Option<Kept> {
    let (class, field) = key;
    let methods = about.methods(p, class);
    if p.classes.keys().any(|c| c != class && p.extends(c, class)) {
        return None;
    }
    let reads =
        |e: &Expr| matches!(&e.kind, ExprKind::Field { class, name, .. } if class == &key.0 && name == field);
    // How often the field stands somewhere, and how often only to ask for one of the object's.
    let (mut all, mut asked) = (0, 0);
    let mut wanted: Vec<FieldKey> = Vec::new();
    let mut ask = |e: &Expr, is: &dyn Fn(&Expr) -> bool| {
        if let ExprKind::Field { obj, class, name } = &e.kind
            && is(obj)
        {
            let key = (class.clone(), name.clone());
            if !wanted.contains(&key) {
                wanted.push(key);
            }
            return 1;
        }
        0
    };
    let mut ctors: HashMap<MethodKey, usize> = HashMap::new();
    for &(k, m) in &methods {
        let body = m.body.as_deref().unwrap_or_default();
        walk(
            body,
            &mut |e| {
                all += usize::from(reads(e));
                asked += ask(e, &reads);
            },
            &mut |_| {},
        );
        if m.kind != MethodKind::Ctor || k.0 != *class {
            continue;
        }
        // Each constructor has it from a parameter, which it uses for nothing else.
        let from = body.iter().find_map(|s| match gives(s) {
            Some((c, f, Expr { kind: ExprKind::Local(n), .. })) if c == class && f == field => Some(n),
            _ => None,
        })?;
        let at = m.params.iter().position(|q| q.name == *from)?;
        let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == from);
        let (mut named, mut known) = (0, 1);
        walk(
            body,
            &mut |e| {
                named += usize::from(is(e));
                known += ask(e, &is);
            },
            &mut |_| {},
        );
        if named != known || assigns(body, from) {
            return None;
        }
        // The one place that gives the field its value.
        asked += 1;
        ctors.insert(k.clone(), at);
    }
    let elsewhere = p.statics.iter().filter_map(|s| s.init.as_ref());
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
    let mut outside = false;
    elsewhere.chain(constants).for_each(|e| {
        let made =
            |e: &Expr| matches!((&e.kind, &e.ty), (ExprKind::New { .. }, Type::Class(c, _)) if c == class);
        walk_expr(e, &mut |e| outside |= reads(e) || made(e), &mut |_| {});
    });
    if all != asked || outside || wanted.is_empty() || wanted.len() > 3 {
        return None;
    }
    // Everyone who makes one gives it the object that it is in.
    let (mut within, mut ok, mut extended) = (true, true, false);
    for (k, m) in methods {
        let body = m.body.as_deref().unwrap_or_default();
        let mut sites = 0;
        walk(
            body,
            &mut |e| {
                let ExprKind::New { ctor, args } = &e.kind else { return };
                if !matches!(&e.ty, Type::Class(c, _) if c == class) {
                    return;
                }
                sites += 1;
                let at = ctors.get(&(class.clone(), ctor.clone()));
                ok &= at.and_then(|at| args.get(*at)).is_some_and(|a| matches!(a.kind, ExprKind::This));
            },
            &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), .. } = &s.kind {
                    extended |= c == class;
                }
            },
        );
        if sites == 0 {
            continue;
        }
        let there = m.kind == MethodKind::Ctor && p.extends(&k.0, of);
        within &= there;
        // The fields have their values where the constructor makes the part.
        ok &= !there || wanted.iter().all(|f| known_there(p, k, body, class, f));
    }
    if !ok || extended || !within && wanted.len() > 2 {
        return None;
    }
    let own: HashSet<&str> = p.classes[class].fields.iter().map(|f| f.name.as_str()).collect();
    let mut names: Vec<String> = Vec::new();
    let mut fields = Vec::new();
    for (c, name) in wanted {
        let ty = &p.classes.get(&c)?.fields.iter().find(|f| f.name == name && !f.is_static)?.ty;
        if !stays(p, about, &(c.clone(), name.clone()), within)
            || !(is_plain(p, ty) || within && is_small(ty))
        {
            return None;
        }
        let (first, rest) = name.split_at(name.chars().next()?.len_utf8());
        let long = format!("{field}{}{rest}", first.to_uppercase());
        let free = |n: &String| !own.contains(n.as_str()) && !names.contains(n);
        let ways = if field == "outer" { [name.clone(), long] } else { [long, name.clone()] };
        let new = ways.into_iter().find(free)?;
        names.push(new.clone());
        fields.push(((c, name), new, ty.clone()));
    }
    Some(Kept { fields, ctors })
}

/// `this.field = value`: the class and the name of the field, and the value.
fn gives(s: &Stmt) -> Option<(&str, &str, &Expr)> {
    let StmtKind::Expr(e) = &s.kind else { return None };
    let ExprKind::Assign { target, value } = &e.kind else { return None };
    let ExprKind::Field { obj, class, name } = &target.kind else { return None };
    matches!(obj.kind, ExprKind::This).then_some((class, name, value))
}

/// Whether the constructor, or the one of a superclass, has given the field its value before it makes
/// an object of `class`.
fn known_there(p: &Closed, k: &MethodKey, body: &[Stmt], class: &str, field: &FieldKey) -> bool {
    if field.0 != k.0 {
        return p.extends(&k.0, &field.0);
    }
    for s in body {
        let mut makes = false;
        let mut look = |e: &Expr| {
            makes |= matches!((&e.kind, &e.ty), (ExprKind::New { .. }, Type::Class(c, _)) if c == class);
        };
        walk_stmt(s, &mut look, &mut |_| {});
        if makes {
            return false;
        }
        if gives(s).is_some_and(|(c, f, _)| (c, f) == (field.0.as_str(), field.1.as_str())) {
            return true;
        }
    }
    false
}

/// Whether the field only ever has the value that the constructors give it before anything else can
/// see the object. `handed`: an object in it has to be one that the constructor was given.
fn stays(p: &Closed, about: &About, field: &FieldKey, handed: bool) -> bool {
    about.methods(p, &field.0).into_iter().all(|(k, m)| {
        let body = m.body.as_deref().unwrap_or_default();
        let mut set = 0;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { class, name, .. } = &target.kind
                {
                    set += usize::from((class, name) == (&field.0, &field.1));
                }
            },
            &mut |_| {},
        );
        if m.kind != MethodKind::Ctor || k.0 != field.0 {
            return set == 0;
        }
        let mut given = body.iter().filter_map(gives);
        let Some((_, _, value)) = given.find(|(c, f, _)| *c == field.0 && *f == field.1) else {
            return false;
        };
        let given = matches!(&value.kind, ExprKind::Local(n) if m.params.iter().any(|q| q.name == *n));
        let first = construct::plan(body).fields.contains(&field.1);
        set == 1 && (first || handed) && (is_plain(p, &value.ty) || given)
    })
}

/// A number, a truth value, a character or a constant of an enum.
fn is_plain(p: &Closed, ty: &Type) -> bool {
    match ty {
        Type::Class(c, _) => p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Enum),
        _ => ty.is_prim(),
    }
}

/// What costs little to have twice: a text or an object, but not a container.
fn is_small(ty: &Type) -> bool {
    matches!(ty, Type::Str | Type::Class(..))
}

fn instead(p: &mut Closed, key: &FieldKey, kept: &Kept) {
    let (class, field) = key;
    let of = |key: &FieldKey| kept.fields.iter().find(|(k, ..)| k == key);
    for (k, m) in &mut p.methods {
        let Some(body) = &mut m.body else { continue };
        if let Some(at) = kept.ctors.get(k) {
            let line = m.line;
            let from = m.params.remove(*at);
            let mut taken: HashSet<String> = m.params.iter().map(|q| q.name.clone()).collect();
            taken.extend(crate::specialize::declared(body));
            let mut names: Vec<String> = Vec::new();
            for (i, (_, new, ty)) in kept.fields.iter().enumerate() {
                let mut name = new.clone();
                while taken.contains(&name) || names.contains(&name) {
                    name.push('_');
                }
                m.params.insert(at + i, Param { name: name.clone(), ty: ty.clone() });
                names.push(name);
            }
            rewrite_stmts(body, &mut |e| {
                if let ExprKind::Field { obj, class, name } = &e.kind
                    && matches!(&obj.kind, ExprKind::Local(n) if *n == from.name)
                    && let Some(i) = kept.fields.iter().position(|(k, ..)| k.0 == *class && k.1 == *name)
                {
                    e.kind = ExprKind::Local(names[i].clone());
                }
            });
            let i = body.iter().position(|s| gives(s).is_some_and(|(c, f, _)| c == class && f == field));
            let i = i.expect("each constructor gives it");
            let this = |target: &Expr| match &target.kind {
                ExprKind::Field { obj, .. } => (**obj).clone(),
                _ => unreachable!("a field of the object"),
            };
            let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &body[i].kind else {
                unreachable!("it is given a value")
            };
            let this = this(target);
            let each = kept.fields.iter().zip(&names).map(|((_, new, ty), name)| {
                let e = |kind: ExprKind| Expr { id: 0, line, ty: ty.clone(), kind };
                let obj = Box::new(this.clone());
                let target = e(ExprKind::Field { obj, class: class.clone(), name: new.clone() });
                let value = e(ExprKind::Local(name.clone()));
                let set = ExprKind::Assign { target: Box::new(target), value: Box::new(value) };
                Stmt { line, kind: StmtKind::Expr(e(set)) }
            });
            let each: Vec<Stmt> = each.collect();
            body.splice(i..=i, each);
        }
        rewrite_stmts(body, &mut |e| match &mut e.kind {
            ExprKind::Field { obj, class: c, name } => {
                let Some((_, new, _)) = of(&(c.clone(), name.clone())) else { return };
                let ExprKind::Field { obj: inner, class: holder, name: f } = &mut obj.kind else { return };
                if (&*holder, &*f) == (class, field) {
                    let (inner, holder) = ((**inner).clone(), holder.clone());
                    e.kind = ExprKind::Field { obj: Box::new(inner), class: holder, name: new.clone() };
                }
            }
            ExprKind::New { ctor, args } if matches!(&e.ty, Type::Class(c, _) if c == class) => {
                let at = kept.ctors[&(class.clone(), ctor.clone())];
                let this = args[at].clone();
                let each = kept.fields.iter().map(|((c, name), _, ty)| {
                    let obj = Box::new(this.clone());
                    let kind = ExprKind::Field { obj, class: c.clone(), name: name.clone() };
                    Expr { id: 0, line: this.line, ty: ty.clone(), kind }
                });
                args.splice(at..=at, each.collect::<Vec<_>>());
            }
            _ => {}
        });
    }
    let fields = &mut p.classes.get_mut(class).expect("it has the field").fields;
    let i = fields.iter().position(|f| f.name == *field && !f.is_static).expect("it has the field");
    let new = kept.fields.iter().map(|(_, name, ty)| Field {
        name: name.clone(),
        ty: ty.clone(),
        is_static: false,
        is_final: true,
        init: None,
        at: 0,
    });
    fields.splice(i..=i, new.collect::<Vec<_>>());
}
