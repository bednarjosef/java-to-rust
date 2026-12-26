//! An object that another one makes when it is made itself, keeps for good, and lets know whom it
//! belongs to: the iterator of a reader that goes on where the last loop over it stopped. There is
//! one of it for each owner, which has its fields and methods, so that the two need not know each
//! other.

use crate::dissolve::{Numbers, each_expr};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns, declared, dissolved, rename};
use crate::touches::UNSAID;
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};

/// Where a constructor makes an object for its own: the owner, the field, the constructor of the object
/// and which of the arguments the owner is.
type Home<'a> = (&'a str, &'a str, &'a str, Option<usize>);

/// A class whose objects are parts of others.
struct Part {
    class: String,
    /// The class of their owners, and the field that they are in.
    owner: String,
    field: String,
    /// The class, and the interfaces that nothing else is of.
    names: BTreeSet<String>,
    /// The field that has the owner.
    outer: String,
}

/// Makes the objects that are parts of others so, one class after another.
pub fn join(p: &mut Closed) -> bool {
    let mut changed = false;
    while let Some(part) = found(p) {
        part.join(p);
        changed = true;
    }
    if changed {
        crate::simplify::simplify(p);
        dissolved(p);
    }
    changed
}

/// `this.field = new Class(..)` in a constructor: the class, the field, and what the class is made with.
fn makes(s: &Stmt) -> Option<(&str, &str, &str, &[Expr])> {
    let StmtKind::Expr(e) = &s.kind else { return None };
    let ExprKind::Assign { target, value } = &e.kind else { return None };
    let ExprKind::Field { obj, name, .. } = &target.kind else { return None };
    let ExprKind::New { ctor, args } = &value.kind else { return None };
    let Type::Class(class, _) = &value.ty else { return None };
    matches!(obj.kind, ExprKind::This).then_some((class, name, ctor, args))
}

/// The statements that a body goes through in any case, as long as nothing fails.
fn straight(body: &[Stmt]) -> Vec<&Stmt> {
    let inner = body.iter().flat_map(|s| match &s.kind {
        StmtKind::Block(b) => straight(b),
        StmtKind::Try { body, resources, .. } if resources.is_empty() => straight(body),
        _ => vec![s],
    });
    inner.collect()
}

/// Puts other statements in the place of one of those.
fn instead(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&Stmt) -> Option<Vec<Stmt>>) {
    for mut s in std::mem::take(body) {
        match &mut s.kind {
            StmtKind::Block(b) => instead(b, f),
            StmtKind::Try { body, resources, .. } if resources.is_empty() => instead(body, f),
            _ => {
                if let Some(new) = f(&s) {
                    body.extend(new);
                    continue;
                }
            }
        }
        body.push(s);
    }
}

/// The classes that something in the program is said to be of: a variable, a field, or what is inside
/// of one.
fn places(p: &Closed) -> HashSet<String> {
    fn add(t: &Type, out: &mut HashSet<String>) {
        if let Type::Class(c, _) = t
            && !out.contains(c)
        {
            out.insert(c.clone());
        }
        t.parts().iter().for_each(|t| add(t, out));
    }
    let mut out = HashSet::new();
    p.classes.values().flat_map(|c| &c.fields).for_each(|f| add(&f.ty, &mut out));
    p.statics.iter().for_each(|s| add(&s.ty, &mut out));
    for m in p.methods.values() {
        m.params.iter().for_each(|q| add(&q.ty, &mut out));
        add(&m.ret, &mut out);
    }
    each_expr(p, &mut |e| {
        if !matches!(e.kind, ExprKind::This) {
            add(&e.ty, &mut out);
        }
    });
    out
}

fn found<'a>(p: &'a Closed) -> Option<Part> {
    // How often each class is made, and which are asked for by name.
    let mut made: HashMap<&str, usize> = HashMap::new();
    let mut asked: HashSet<&str> = HashSet::new();
    // Which of them an operation of the library is given.
    let mut handed: HashSet<&str> = HashSet::new();
    let mut hand = |args: &'a [Expr]| {
        for a in args {
            if let Type::Class(c, _) = &a.ty {
                handed.insert(c);
            }
        }
    };
    let mut patterns: Vec<&Pat> = Vec::new();
    each_expr(p, &mut |e| match (&e.kind, &e.ty) {
        (ExprKind::Op(op, _), _) if matches!(op.as_str(), "needed" | "non_null" | "same_value") => {}
        (ExprKind::Op(_, args) | ExprKind::Concat(args) | ExprKind::Items(args), _) => hand(args),
        (ExprKind::New { .. }, Type::Class(c, _)) => *made.entry(c).or_default() += 1,
        (ExprKind::Is { class: Type::Class(c, _), .. }, _) => _ = asked.insert(c),
        (ExprKind::Cast(of), Type::Class(c, _)) if of.ty != e.ty => _ = asked.insert(c),
        (ExprKind::Match { arms, .. }, _) => patterns.extend(arms.iter().flat_map(|a| &a.pats)),
        _ => {}
    });
    while let Some(q) = patterns.pop() {
        if let Pat::Type { class: Type::Class(c, _), .. } | Pat::Record { class: Type::Class(c, _), .. } = q {
            asked.insert(c);
        }
        if let Pat::Record { subs, .. } = q {
            patterns.extend(subs);
        }
    }
    let places = places(p);
    let ctors = |class: &str| -> Vec<(&MethodKey, &Method)> {
        p.methods.iter().filter(|(k, m)| k.0 == class && m.kind == MethodKind::Ctor).collect()
    };
    let mut homes: HashMap<&str, Vec<Home>> = HashMap::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        for s in straight(m.body.as_deref().unwrap_or_default()) {
            if let Some((class, field, ctor, args)) = makes(s) {
                let outer = args.iter().position(|a| matches!(a.kind, ExprKind::This));
                homes.entry(class).or_default().push((&k.0, field, ctor, outer));
            }
        }
    }
    p.created.iter().find_map(|class| {
        // The constructors of its owner make it, and nothing else does.
        let all = homes.get(class.as_str())?;
        let (owner, field, ctor, outer) = all[0];
        let (outer, times) = (outer?, all.len());
        if made.get(class.as_str()) != Some(&times) || all.iter().any(|h| *h != all[0]) {
            return None;
        }
        let c = &p.classes[class];
        let below = |of: &str| p.created.iter().filter(|c| p.extends(c, of)).count();
        let names: BTreeSet<String> = p
            .all_supers(class)
            .into_iter()
            .filter(|s| p.classes.contains_key(*s) && below(s) == 1)
            .map(str::to_string)
            .collect();
        let plain = c.kind == ClassKind::Class
            && !c.absent
            && names.contains(class)
            && names.iter().all(|n| {
                (n == class || p.classes[n].kind == ClassKind::Interface) && !asked.contains(n.as_str())
            });
        if !plain {
            return None;
        }
        // What the library asks an object for, and what it has from a class that others extend too.
        let foreign = names.iter().any(|n| handed.contains(n.as_str()))
            || p.methods.iter().any(|(k, m)| {
                m.kind == MethodKind::Instance
                    && !names.contains(&k.0)
                    && !UNSAID.contains(&k.1.as_str())
                    && p.implementation(class, &k.1).as_ref() == Some(&k.0)
            });
        // Where another one can be, too, the owner cannot stand for it.
        let shared = p.all_supers(class).into_iter().any(|s| !names.contains(s) && places.contains(s));
        if foreign || shared {
            return None;
        }
        let o = &p.classes[owner];
        if names.contains(owner)
            || !matches!(o.kind, ClassKind::Class)
            || !o.fields.iter().any(|f| f.name == field && !f.is_static)
        {
            return None;
        }
        let once = |(_, m): &(&MethodKey, &Method)| {
            let body = m.body.as_deref().unwrap_or_default();
            let own = |s: &&Stmt| matches!(&s.kind, StmtKind::Construct { on: Type::Class(c, _), .. } if c == owner);
            straight(body).into_iter().filter(|s| makes(s).is_some_and(|m| m.0 == class)).count()
                + body.iter().filter(own).count()
                == 1
        };
        if !ctors(owner).iter().all(once) {
            return None;
        }
        // It keeps its owner in a field that nothing else is ever in.
        let [(_, m)] = ctors(class)[..] else { return None };
        let (own, body) = (&m.params.get(outer)?.name, m.body.as_deref()?);
        let _ = ctor;
        let mut leaves = false;
        walk(body, &mut |_| {}, &mut |s| {
            leaves |= matches!(s.kind, StmtKind::Return(_) | StmtKind::Construct { .. } | StmtKind::Fields);
        });
        let kept = body.iter().find_map(|s| {
            let StmtKind::Expr(e) = &s.kind else { return None };
            let ExprKind::Assign { target, value } = &e.kind else { return None };
            let ExprKind::Field { obj, name, .. } = &target.kind else { return None };
            let of = matches!(obj.kind, ExprKind::This) && matches!(&value.kind, ExprKind::Local(n) if n == own);
            of.then_some(name)
        })?;
        let mut given: HashMap<(&str, &str), usize> = HashMap::new();
        each_expr(p, &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Field { class, name, .. } = &target.kind
            {
                *given.entry((class, name)).or_default() += 1;
            }
        });
        let times_given = |class: &str, name: &str| given.get(&(class, name)).copied().unwrap_or(0);
        if leaves
            || assigns(body, own)
            || times_given(class, kept) != 1
            || times_given(owner, field) != times
        {
            return None;
        }
        Some(Part {
            class: class.clone(),
            owner: owner.to_string(),
            field: field.to_string(),
            names,
            outer: kept.clone(),
        })
    })
}

impl Part {
    fn ty(&self, ty: &Type) -> Type {
        match ty {
            Type::Class(c, _) if self.names.contains(c) => Type::Class(self.owner.clone(), Vec::new()),
            _ => ty.map(&mut |t| self.ty(t)),
        }
    }

    fn join(&self, p: &mut Closed) {
        let own = Type::Class(self.owner.clone(), Vec::new());
        // New names where the owner has the old ones.
        let long = |name: &str| {
            let mut letters = name.chars();
            let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
            format!("{}{first}{}", self.field, letters.as_str())
        };
        let family: Vec<String> = p
            .classes
            .keys()
            .filter(|c| p.extends(c, &self.owner) || p.extends(&self.owner, c))
            .cloned()
            .collect();
        let has = |name: &str| family.iter().any(|c| p.classes[c].fields.iter().any(|f| f.name == name));
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        for f in p.classes[&self.class].fields.iter().filter(|f| !f.is_static && f.name != self.outer) {
            fields.insert(f.name.clone(), if has(&f.name) { long(&f.name) } else { f.name.clone() });
        }
        let of_family = p.methods.keys().filter(|k| family.contains(&k.0));
        let taken: HashSet<String> =
            of_family.map(|k| k.1.split('/').next().unwrap_or_default().to_string()).collect();
        let mut methods: BTreeMap<String, String> = BTreeMap::new();
        for (k, m) in p.methods.iter().filter(|(k, _)| self.names.contains(&k.0)) {
            let name = k.1.split('/').next().unwrap_or_default();
            if m.kind == MethodKind::Instance && !UNSAID.contains(&k.1.as_str()) {
                let new = if taken.contains(name) { long(name) } else { name.to_string() };
                methods.insert(k.1.clone(), format!("{new}{}", &k.1[name.len()..]));
            }
        }
        let ctor = p.methods.iter().find(|(k, m)| k.0 == self.class && m.kind == MethodKind::Ctor);
        let ctor = ctor.map(|(k, m)| (k.clone(), m.clone())).expect("it has one");
        p.methods.remove(&ctor.0);
        let mut numbers = Numbers::take(p);
        // What the constructor of the owner does instead of making the object.
        for (_, m) in p.methods.iter_mut().filter(|(k, m)| k.0 == self.owner && m.kind == MethodKind::Ctor) {
            let Some(body) = &mut m.body else { continue };
            instead(body, &mut |s| {
                let (_, _, _, args) = makes(s).filter(|m| m.0 == self.class)?;
                let mut out = Vec::new();
                let mut body = ctor.1.body.clone().unwrap_or_default();
                let mut names: HashMap<String, ExprKind> = HashMap::new();
                for (q, a) in ctor.1.params.iter().zip(args) {
                    let name = numbers.name(&q.name);
                    names.insert(q.name.clone(), ExprKind::Local(name.clone()));
                    let kind = StmtKind::Let { name, ty: q.ty.clone(), init: Some(a.clone()) };
                    out.push(Stmt { line: s.line, kind });
                }
                for n in declared(&body) {
                    let new = numbers.name(&n);
                    names.insert(n, ExprKind::Local(new));
                }
                rename(&mut body, &names);
                rewrite_stmts(&mut body, &mut |e| {
                    let from = e.id;
                    e.id = numbers.id();
                    numbers.copy(from, e.id);
                });
                body.retain(|s| !self.keeps(s));
                out.extend(body);
                Some(out)
            });
        }
        numbers.give_back(p);
        let mut moved = Vec::new();
        for k in p.methods.keys().filter(|k| self.names.contains(&k.0)).cloned().collect::<Vec<_>>() {
            let mut m = p.methods.remove(&k).expect("a key");
            if let Some(name) = methods.get(&k.1)
                && m.body.is_some()
            {
                let short = name.split('/').next().unwrap_or(name);
                if !k.1.starts_with(&format!("{short}/")) {
                    m.short = long(&m.short);
                }
                moved.push(((self.owner.clone(), name.clone()), m));
            } else if m.kind != MethodKind::Instance {
                p.methods.insert(k, m);
            }
        }
        for (k, m) in moved {
            p.declared.insert(k.clone());
            p.methods.insert(k, m);
        }
        let mut class = p.classes.remove(&self.class).expect("it is there");
        let own_fields: Vec<Field> =
            class.fields.extract_if(.., |f| !f.is_static && f.name != self.outer).collect();
        class.fields.retain(|f| f.is_static);
        p.classes.insert(self.class.clone(), class);
        p.created.remove(&self.class);
        let o = p.classes.get_mut(&self.owner).expect("it is there");
        let at = o.fields.iter().position(|f| f.name == self.field).expect("it is there");
        o.fields.remove(at);
        for f in &own_fields {
            let old = (self.class.clone(), f.name.clone());
            let origin = p.joined.remove(&old).unwrap_or(old);
            p.joined.insert((self.owner.clone(), fields[&f.name].clone()), origin);
        }
        let own_fields = own_fields.into_iter().map(|f| Field { name: fields[&f.name].clone(), ..f });
        o.fields.splice(at..at, own_fields);
        // Everywhere else, the owner stands for it.
        let mut expr = |e: &mut Expr| {
            e.ty = self.ty(&e.ty);
            match &mut e.kind {
                ExprKind::Field { obj, class, name } => {
                    let inner = self.names.contains(class.as_str());
                    if inner && *name == self.outer || *class == self.owner && *name == self.field {
                        *e = (**obj).clone();
                    } else if inner && let Some(new) = fields.get(name) {
                        (*class, *name) = (self.owner.clone(), new.clone());
                    }
                }
                ExprKind::Call { class, on, method, recv, .. } => {
                    if recv.is_some() && self.names.contains(class.as_str()) {
                        *class = self.owner.clone();
                        *on = Some(own.clone());
                        if let Some(new) = methods.get(method) {
                            method.clone_from(new);
                        }
                    }
                }
                ExprKind::Lambda { params, .. } => params.iter_mut().for_each(|q| q.ty = self.ty(&q.ty)),
                _ => {}
            }
        };
        for m in p.methods.values_mut() {
            m.ret = self.ty(&m.ret);
            m.params.iter_mut().for_each(|q| q.ty = self.ty(&q.ty));
            if let Some(body) = &mut m.body {
                rewrite_stmts(body, &mut expr);
                crate::unrelated::every(body, &mut |s| match &mut s.kind {
                    StmtKind::Let { ty, .. } | StmtKind::Each { ty, .. } => *ty = self.ty(ty),
                    StmtKind::Try { resources, .. } => {
                        resources.iter_mut().for_each(|r| r.ty = self.ty(&r.ty));
                    }
                    _ => {}
                });
            }
        }
        for c in p.classes.values_mut() {
            c.fields.iter_mut().for_each(|f| f.ty = self.ty(&f.ty));
            c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut expr));
        }
        for s in &mut p.statics {
            s.ty = self.ty(&s.ty);
            s.init.iter_mut().for_each(|e| rewrite(e, &mut expr));
        }
        p.settle();
    }

    /// `this.outer = outer;`
    fn keeps(&self, s: &Stmt) -> bool {
        matches!(&s.kind, StmtKind::Expr(e) if matches!(&e.kind, ExprKind::Assign { target, .. }
            if matches!(&target.kind, ExprKind::Field { class, name, .. } if *class == self.class && *name == self.outer)))
    }
}
