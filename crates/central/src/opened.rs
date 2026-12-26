//! Functions that take an object apart, for two ways in which languages with classes do without.
//!
//! A visitor asks an object to call back the method for its class: `shape.accept(this)`, and there
//! `visitor.visitCircle(this)`. In Rust the one who asks looks at the object itself:
//! `match shape { Shape::Circle { .. } => self.visit_circle(..), .. }`. Where there is one such call,
//! the match takes its place; where there are more, it is a method of the visitor.
//!
//! And a function for one kind of object, which only asks it for its fields, gets the fields:
//! `visit_circle(center, radius)` instead of `visit_circle(circle)`.

use crate::among::can_be_alone;
use crate::dissolve::{Numbers, Targets, is_fixed};
use crate::generate::snake;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns, declared, rename};
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};

/// How many fields a function is given instead of their object.
const FEW: usize = 4;

/// Does both, as often as there is anything to do, and says whether there was.
pub fn open(p: &mut Closed) -> bool {
    let mut any = false;
    if visited(p) {
        any = true;
        crate::specialize::dissolved(p);
    }
    if apart(p) {
        any = true;
        crate::specialize::dissolved(p);
    }
    any
}

// ---- calls that come back

/// A method whose code depends on the class of its object, and which calls back one of its arguments.
struct Visit {
    /// The class whose objects it is asked of.
    of: String,
    method: String,
    /// Each class that objects are made of, and the class whose method runs then.
    members: Vec<(String, String)>,
    /// Which of the arguments is the visitor, and the class that its new method goes to.
    visitor: usize,
    host: String,
}

fn visited(p: &mut Closed) -> bool {
    let mut asked: BTreeSet<(String, String)> = BTreeSet::new();
    each_body(p, &mut |body| {
        walk(
            body,
            &mut |e| {
                if let ExprKind::Call { class, method, direct: false, recv: Some(_), .. } = &e.kind {
                    asked.insert((class.clone(), method.clone()));
                }
            },
            &mut |_| {},
        );
    });
    let found: Vec<Visit> = asked.iter().filter_map(|(class, method)| visit(p, class, method)).collect();
    // One implementation for two such calls: neither is all that there is to know of it.
    let mut seen: HashMap<MethodKey, usize> = HashMap::new();
    for v in &found {
        let owners: BTreeSet<&String> = v.members.iter().map(|m| &m.1).collect();
        for o in owners {
            *seen.entry((o.clone(), v.method.clone())).or_default() += 1;
        }
    }
    let found: Vec<Visit> = found
        .into_iter()
        .filter(|v| v.members.iter().all(|m| seen[&(m.1.clone(), v.method.clone())] == 1))
        .collect();
    if found.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    let mut names: HashMap<MethodKey, (usize, MethodKey)> = HashMap::new();
    for v in &found {
        let first = (v.members[0].1.clone(), v.method.clone());
        let arity = p.methods[&first].params.len();
        let mut name = "visit".to_string();
        while p.declared.contains(&(v.host.clone(), format!("{name}/{arity}")))
            || p.methods.keys().any(|k| k.1 == format!("{name}/{arity}"))
        {
            name = match name.as_str() {
                "visit" => format!("visit{}", simple(&v.of)),
                _ => format!("{name}Of"),
            };
        }
        let key = (v.host.clone(), format!("{name}/{arity}"));
        let method = dispatch(p, v, &name, &mut numbers);
        p.declared.insert(key.clone());
        p.methods.insert(key.clone(), method);
        names.insert((v.of.clone(), v.method.clone()), (v.visitor, key));
    }
    each_body_mut(p, &mut |body| {
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Call { class, method, recv, args, direct, .. } = &mut e.kind else { return };
            if *direct {
                return;
            }
            let Some((visitor, key)) = names.get(&(class.clone(), method.clone())) else { return };
            let object = recv.take().expect("asked of an object");
            let host = std::mem::replace(&mut args[*visitor], *object);
            e.kind = ExprKind::Call {
                class: key.0.clone(),
                on: None,
                method: key.1.clone(),
                recv: Some(Box::new(host)),
                args: std::mem::take(args),
                direct: false,
                targs: Vec::new(),
            };
        });
    });
    numbers.give_back(p);
    p.settle();
    true
}

/// The method as such a one, if it is.
fn visit(p: &Closed, class: &str, method: &str) -> Option<Visit> {
    let mut members = p.targets(class, method);
    members.sort_by_key(|m| p.classes[&m.0].order());
    let owners: BTreeSet<&String> = members.iter().map(|m| &m.1).collect();
    if owners.len() < 2 || crate::touches::UNSAID.contains(&method) {
        return None;
    }
    // All that can be there has to say what it does.
    if p.created.iter().filter(|c| p.extends(c, class)).count() != members.len() {
        return None;
    }
    let mut visitor = None;
    for o in &owners {
        let m = p.methods.get(&((*o).clone(), method.to_string()))?;
        let body = m.body.as_deref()?;
        let e = match body {
            [Stmt { kind: StmtKind::Return(Some(e)) | StmtKind::Expr(e), .. }] => e,
            [Stmt { kind: StmtKind::Expr(e), .. }, Stmt { kind: StmtKind::Return(None), .. }] => e,
            [] | [Stmt { kind: StmtKind::Return(None), .. }] => continue,
            _ => return None,
        };
        if m.params.iter().any(|q| assigns(body, &q.name)) {
            return None;
        }
        if let ExprKind::Call { recv: Some(r), args, .. } = &unwrapped(e).kind
            && let ExprKind::Local(n) = &r.kind
            && let Some(i) = m.params.iter().position(|q| q.name == *n)
            && args.iter().any(|a| matches!(a.kind, ExprKind::This))
        {
            if visitor.is_some_and(|v| v != i) {
                return None;
            }
            visitor = Some(i);
        } else if parts(e) > 8 {
            return None;
        }
    }
    let visitor = visitor?;
    // Those that another one extends would hide it in a match.
    let above = |c: &String| members.iter().any(|(m, _)| m != c && p.extends(m, c));
    if members.iter().any(|(c, _)| above(c)) {
        return None;
    }
    let Type::Class(host, _) = &p.methods[&(members[0].1.clone(), method.to_string())].params[visitor].ty
    else {
        return None;
    };
    let mut hosts = p.created.iter().filter(|c| p.extends(c, host));
    let host = match (hosts.next(), hosts.next()) {
        (Some(one), None) => one.clone(),
        (Some(_), Some(_)) => host.clone(),
        _ => return None,
    };
    if !p.classes.contains_key(&host) || p.classes[&host].kind == ClassKind::Exception {
        return None;
    }
    Some(Visit { of: class.to_string(), method: method.to_string(), members, visitor, host })
}

/// The method of the visitor: a match on the object, which takes the visitor's place among the
/// parameters.
fn dispatch(p: &Closed, v: &Visit, name: &str, numbers: &mut Numbers) -> Method {
    let first = &p.methods[&(v.members[0].1.clone(), v.method.clone())];
    let object = snake(simple(&v.of));
    let mut params: Vec<Param> = first.params.clone();
    for q in &mut params {
        q.name = numbers.name(&q.name);
    }
    params[v.visitor] = Param { name: numbers.name(&object), ty: Type::Class(v.of.clone(), Vec::new()) };
    let mut arms = Vec::new();
    for (member, owner) in &v.members {
        let m = &p.methods[&(owner.clone(), v.method.clone())];
        let bind = numbers.name(&snake(simple(member)));
        let mut body = m.body.clone().unwrap_or_default();
        rewrite_stmts(&mut body, &mut |e| {
            let id = e.id;
            e.id = numbers.id();
            numbers.copy(id, e.id);
        });
        let mut names: HashMap<String, ExprKind> =
            declared(&body).into_iter().map(|n| (n.clone(), ExprKind::Local(numbers.name(&n)))).collect();
        for (i, q) in m.params.iter().enumerate() {
            let now = if i == v.visitor { ExprKind::This } else { ExprKind::Local(params[i].name.clone()) };
            names.insert(q.name.clone(), now);
        }
        // The object first: the visitor is what `this` stands for afterwards.
        let ty = Type::Class(member.clone(), Vec::new());
        let mut used = false;
        rewrite_stmts(&mut body, &mut |e| {
            if matches!(e.kind, ExprKind::This) {
                used = true;
                e.kind = ExprKind::Local(bind.clone());
                e.ty = ty.clone();
            }
        });
        rename(&mut body, &names);
        body.retain(|s| !matches!(s.kind, StmtKind::Return(None)));
        let pats = vec![Pat::Type { class: ty, bind: used.then_some(bind) }];
        arms.push(Arm { pats, guard: None, body });
    }
    let line = first.line;
    let subject = Expr {
        id: numbers.id(),
        line,
        ty: params[v.visitor].ty.clone(),
        kind: ExprKind::Local(params[v.visitor].name.clone()),
    };
    let kind = ExprKind::Match { subject: Box::new(subject), arms };
    let whole = Expr { id: numbers.id(), line, ty: Type::Void, kind };
    Method {
        name: format!("{name}/{}", params.len()),
        short: name.to_string(),
        kind: MethodKind::Instance,
        params,
        ret: first.ret.clone(),
        body: Some(vec![Stmt { line, kind: StmtKind::Expr(whole) }]),
        tparams: Vec::new(),
        tests: Vec::new(),
        line,
    }
}

/// The class's own name, without those around it and what it holds.
fn simple(class: &str) -> &str {
    let name = class.split('<').next().unwrap_or(class);
    name.rsplit(['.', '$']).next().unwrap_or(name)
}

fn unwrapped(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(inner) => unwrapped(inner),
        _ => e,
    }
}

fn parts(e: &Expr) -> usize {
    let mut n = 0;
    walk_expr(e, &mut |_| n += 1, &mut |_| {});
    n
}

// ---- fields instead of their object

fn apart(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    // Fields that get another value after the object is made.
    let mut changed: HashSet<(String, String)> = HashSet::new();
    for (k, m) in &p.methods {
        let makes = m.kind == MethodKind::Ctor;
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { obj, class, name } = &target.kind
                    && !(makes && *class == k.0 && matches!(obj.kind, ExprKind::This))
                {
                    changed.insert((class.clone(), name.clone()));
                }
            },
            &mut |_| {},
        );
    }
    // The methods that a call which can run others, too, runs.
    let mut shared: HashSet<MethodKey> = HashSet::new();
    let mut given: HashMap<MethodKey, Vec<bool>> = HashMap::new();
    each_body(p, &mut |body| {
        walk(
            body,
            &mut |e| {
                let to = targets.of(e);
                if let ([k], ExprKind::Call { args, .. }) = (&to[..], &e.kind) {
                    let simple = |a: &Expr| {
                        matches!(unwrapped(a).kind, ExprKind::Local(_) | ExprKind::This) && a.ty != Type::Null
                    };
                    let all = given.entry(k.clone()).or_insert_with(|| vec![true; args.len()]);
                    all.iter_mut().zip(args).for_each(|(all, a)| *all &= simple(a));
                } else {
                    shared.extend(to);
                }
            },
            &mut |_| {},
        );
    });
    for s in &p.statics {
        if let Some(init) = &s.init {
            walk_expr(init, &mut |e| shared.extend(targets.of(e)), &mut |_| {});
        }
    }
    let mut plans: BTreeMap<MethodKey, Vec<(usize, Vec<Read>, bool)>> = BTreeMap::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let Some(given) = given.get(k) else { continue };
        if m.kind == MethodKind::Ctor || is_fixed(p, k) || shared.contains(k) {
            continue;
        }
        let plan: Vec<(usize, Vec<Read>, bool)> = (0..m.params.len())
            .filter(|i| given[*i])
            .filter_map(|i| read_apart(p, body, &m.params[i], &changed).map(|(r, whole)| (i, r, whole)))
            .collect();
        if !plan.is_empty() {
            plans.insert(k.clone(), plan);
        }
    }
    if plans.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    for (k, plan) in &plans {
        let m = p.methods.get_mut(k).expect("a key");
        let mut params = Vec::new();
        let mut names: HashMap<(String, Read), String> = HashMap::new();
        for (i, q) in m.params.iter().enumerate() {
            let Some((_, reads, whole)) = plan.iter().find(|x| x.0 == i) else {
                params.push(q.clone());
                continue;
            };
            for r in reads {
                let name = numbers.name(&r.1);
                names.insert((q.name.clone(), r.clone()), name.clone());
                let field = p.classes[&r.0].fields.iter().find(|f| f.name == r.1).expect("it is read");
                params.push(Param { name, ty: field.ty.clone() });
            }
            if *whole {
                params.push(q.clone());
            }
        }
        m.params = params;
        rewrite_stmts(m.body.as_mut().expect("it has code"), &mut |e| {
            if let ExprKind::Field { obj, class, name } = &e.kind
                && let ExprKind::Local(n) = &unwrapped(obj).kind
                && let Some(name) = names.get(&(n.clone(), (class.clone(), name.clone())))
            {
                e.kind = ExprKind::Local(name.clone());
            }
        });
    }
    let types: HashMap<Read, Type> = p
        .classes
        .iter()
        .flat_map(|(c, class)| class.fields.iter().map(|f| ((c.clone(), f.name.clone()), f.ty.clone())))
        .collect();
    each_body_mut(p, &mut |body| {
        rewrite_stmts(body, &mut |e| {
            let to = targets.of(e);
            let [k] = &to[..] else { return };
            let Some(plan) = plans.get(k) else { return };
            let ExprKind::Call { args, .. } = &mut e.kind else { return };
            let mut out = Vec::new();
            for (i, a) in std::mem::take(args).into_iter().enumerate() {
                let Some((_, reads, whole)) = plan.iter().find(|x| x.0 == i) else {
                    out.push(a);
                    continue;
                };
                for r in reads {
                    let mut obj = a.clone();
                    numbers.renew(&mut obj);
                    let (class, name) = r.clone();
                    let kind = ExprKind::Field { obj: Box::new(obj), class, name };
                    out.push(Expr { id: numbers.id(), line: a.line, ty: types[r].clone(), kind });
                }
                if *whole {
                    out.push(a);
                }
            }
            *args = out;
        });
    });
    numbers.give_back(p);
    true
}

/// Whether the objects of the class are one of the kinds of objects that a wider class has: to ask
/// one of them for a field, Rust has to look which kind it is.
pub fn is_kind(p: &Closed, class: &str) -> bool {
    let kinds = |s: &str| p.created.iter().filter(|c| p.extends(c, s)).count();
    p.created.contains(class) && kinds(class) == 1 && p.all_supers(class).iter().any(|s| kinds(s) > 1)
}

/// A field, by the class that has it and its name.
type Read = (String, String);

/// The fields that the code asks the parameter for, and whether it needs the object as well; if it is
/// one of several kinds of objects, and none of the fields changes.
fn read_apart(
    p: &Closed,
    body: &[Stmt],
    q: &Param,
    changed: &HashSet<(String, String)>,
) -> Option<(Vec<Read>, bool)> {
    let Type::Class(class, _) = &q.ty else { return None };
    let c = p.classes.get(class)?;
    if c.kind == ClassKind::Exception || c.kind == ClassKind::Enum || assigns(body, &q.name) {
        return None;
    }
    if !is_kind(p, class) {
        return None;
    }
    let mut reads: Vec<Read> = Vec::new();
    let (mut all, mut through) = (0, 0);
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Field { obj, class, name } if matches!(&unwrapped(obj).kind, ExprKind::Local(n) if *n == q.name) =>
            {
                through += 1;
                let r = (class.clone(), name.clone());
                if !reads.contains(&r) {
                    reads.push(r);
                }
            }
            ExprKind::Local(n) if *n == q.name => all += 1,
            _ => {}
        },
        &mut |_| {},
    );
    let whole = all != through;
    // One that is a struct of its own has the fields with it.
    if whole && can_be_alone(p, class) {
        return None;
    }
    if reads.is_empty() || reads.len() > FEW || reads.iter().any(|r| changed.contains(r)) {
        return None;
    }
    // In the order in which the class has them.
    let at = |r: &Read| {
        let c = &p.classes[&r.0];
        (c.order(), c.fields.iter().position(|f| f.name == r.1))
    };
    reads.sort_by_key(at);
    Some((reads, whole))
}

fn each_body(p: &Closed, f: &mut dyn FnMut(&[Stmt])) {
    p.methods.values().filter_map(|m| m.body.as_deref()).for_each(f);
}

fn each_body_mut(p: &mut Closed, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    p.methods.values_mut().filter_map(|m| m.body.as_mut()).for_each(f);
}
