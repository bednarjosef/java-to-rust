//! Parameters that say nothing new. Where each call hands over `order` and `order.customer`, the
//! method can ask the order: one parameter less, and the order can own what is only its own. A method
//! that has a name for the part first, `let customer = order.customer;`, hands over the same.

use crate::dissolve::Made;
use crate::generate::{same_value, unwrapped};
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::through::{places, say, ways};
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// The field of another argument that has the value: the place of that argument, or `None` for the
/// receiver, and the field's class and name.
type Source = (Option<usize>, String, String);

/// The program without such parameters, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut out = p.clone();
    let mut found = false;
    loop {
        let all = needless(&out, f);
        if all.is_empty() {
            break;
        }
        all.iter().for_each(|n| remove(&mut out, n));
        found = true;
    }
    if !found {
        return None;
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// A call of a method or a constructor.
struct Site<'a> {
    from: &'a MethodKey,
    recv: Option<&'a Expr>,
    args: &'a [Expr],
}

/// The method that an expression names.
fn called(e: &Expr) -> Option<Made<'_>> {
    match (&e.kind, &e.ty) {
        (ExprKind::Call { class, method, .. }, _) => Some(Made(class, method)),
        (ExprKind::New { ctor, .. }, Type::Class(c, _)) => Some(Made(c, ctor)),
        _ => None,
    }
}

fn key(Made(class, method): Made) -> MethodKey {
    (class.to_string(), method.to_string())
}

/// The methods that calls cannot tell apart, by the one that stands for them.
pub fn groups(p: &Closed) -> BTreeMap<MethodKey, MethodKey> {
    let mut parent: BTreeMap<MethodKey, MethodKey> = BTreeMap::new();
    fn root(parent: &BTreeMap<MethodKey, MethodKey>, k: &MethodKey) -> MethodKey {
        let mut k = k;
        while let Some(up) = parent.get(k) {
            k = up;
        }
        k.clone()
    }
    // A call can name a class that only says that there is such a method.
    let mut seen: HashSet<MethodKey> = p.methods.keys().cloned().collect();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        walk(
            body,
            &mut |e| {
                if let Some(k) = called(e).filter(|k| !seen.contains(k)) {
                    seen.insert(key(k));
                }
            },
            &mut |_| {},
        );
    }
    let named: BTreeSet<MethodKey> = seen.into_iter().collect();
    for key in &named {
        let (class, method) = key;
        if p.methods.get(key).is_some_and(|m| m.kind == MethodKind::Ctor) {
            // A constructor runs for its own class only, also where the one above looks the same.
            continue;
        }
        for (_, owner) in p.targets(class, method).into_iter().chain(own_body(p, class, method)) {
            let (a, b) = (root(&parent, key), root(&parent, &(owner, method.clone())));
            if a != b {
                parent.insert(a, b);
            }
        }
    }
    named.iter().map(|k| (k.clone(), root(&parent, k))).collect()
}

/// The body that a call of exactly this class's method runs.
fn own_body(p: &Closed, class: &str, method: &str) -> Option<(String, String)> {
    p.implementation(class, method).map(|owner| (class.to_string(), owner))
}

/// The fields that methods give other values, and the methods that they call. What a constructor gives
/// the new object is none of that.
#[derive(Default)]
pub struct Writes<'a> {
    fields: HashMap<&'a MethodKey, HashSet<(String, String)>>,
    calls: HashMap<&'a MethodKey, HashSet<&'a MethodKey>>,
    /// What was asked for before.
    known: RefCell<HashMap<MethodKey, HashSet<(String, String)>>>,
}

/// Whose are the changes that can happen at any time.
static ANYONE: MethodKey = (String::new(), String::new());

impl<'a> Writes<'a> {
    /// `group` gives the one that stands for all that a call cannot tell from a method.
    pub fn of(p: &'a Closed, group: &dyn Fn(Made) -> Option<&'a MethodKey>) -> Writes<'a> {
        let mut writes = Writes::default();
        // The library calls methods of the classes that extend or implement something of its own.
        let library = |c: &&str| p.supers(c).any(|s| !p.classes.contains_key(s));
        let known: HashSet<&str> = p.classes.keys().map(String::as_str).filter(library).collect();
        let known: HashSet<&str> = known.iter().flat_map(|c| [vec![*c], p.all_supers(c)].concat()).collect();
        for (from, m) in &p.methods {
            let around = group(Made(&from.0, &from.1)).unwrap_or(from);
            if known_name(&from.1) || known.contains(from.0.as_str()) {
                writes.calls.entry(&ANYONE).or_default().insert(around);
            }
            let mut see = |e: &Expr| {
                // Nobody has seen the object yet that a constructor makes, but a function of it can run
                // at any time after.
                let mut write = |e: &Expr, by, new: bool| {
                    if let Some(g) = called(e).and_then(group) {
                        writes.calls.entry(by).or_default().insert(g);
                    }
                    if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                        && let ExprKind::Field { obj, class, name } = &target.kind
                        && !(new && matches!(obj.kind, ExprKind::This))
                    {
                        writes.fields.entry(by).or_default().insert((class.clone(), name.clone()));
                    }
                };
                write(e, around, m.kind == MethodKind::Ctor);
                // Who runs a function, and when, is not known.
                if let ExprKind::Lambda { body, .. } = &e.kind {
                    walk(body, &mut |e| write(e, &ANYONE, false), &mut |_| {});
                }
            };
            let body = m.body.as_deref().unwrap_or_default();
            walk(body, &mut see, &mut |_| {});
            let mut above = |s: &Stmt| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind
                    && let Some(g) = group(Made(c, ctor))
                {
                    writes.calls.entry(around).or_default().insert(g);
                }
            };
            walk(body, &mut |_| {}, &mut above);
        }
        writes
    }

    /// Whether one of the fields can get another value while the method runs. `None` is one that is not
    /// the program's.
    pub fn change(&self, method: Option<&MethodKey>, fields: &HashSet<(String, String)>) -> bool {
        let method = method.unwrap_or(&ANYONE);
        if let Some(known) = self.known.borrow().get(method) {
            return !known.is_disjoint(fields);
        }
        let all = self.while_running(method);
        let change = !all.is_disjoint(fields);
        self.known.borrow_mut().insert(method.clone(), all);
        change
    }

    /// The fields that can get another value while the method runs.
    pub fn while_running(&self, method: &MethodKey) -> HashSet<(String, String)> {
        let mut seen: HashSet<&MethodKey> = [method, &ANYONE].into_iter().collect();
        let mut left = vec![method, &ANYONE];
        let mut out = HashSet::new();
        while let Some(k) = left.pop() {
            out.extend(self.fields.get(k).into_iter().flatten().cloned());
            left.extend(self.calls.get(k).into_iter().flatten().filter(|k| seen.insert(k)));
        }
        out
    }
}

/// A parameter of the methods that a field of another argument has.
struct Needless {
    group: HashSet<MethodKey>,
    at: usize,
    source: Source,
    /// Whether the field keeps its value while the methods run.
    stays: bool,
    /// The names that calls have for the part, and the methods that these are in.
    names: Vec<(MethodKey, String)>,
}

/// The names that a method has for a part of something else, as in `let customer = order.customer;`,
/// and what each is one of: nothing ever gives the order another customer.
type Names<'a> = HashMap<&'a MethodKey, HashMap<&'a str, &'a Expr>>;

fn names<'a>(p: &'a Closed, writes: &Writes) -> Names<'a> {
    let changed: HashSet<(String, String)> = writes.fields.values().flatten().cloned().collect();
    let mut out = Names::new();
    for (k, m) in &p.methods {
        // The parts of an object that is still being made can be missing yet.
        let Some(body) = m.body.as_deref().filter(|_| m.kind != MethodKind::Ctor) else { continue };
        let ways = ways(m, body, &|t| matches!(t, Type::Class(..)));
        out.insert(k, ways.into_iter().filter(|w| places(w.1).all(|p| !changed.contains(&p))).collect());
    }
    out
}

/// What an argument says, where a name for a part is the part.
fn meant<'a>(s: &Site<'a>, e: &'a Expr, names: &Names<'a>) -> &'a Expr {
    match &e.kind {
        ExprKind::Local(n) => names.get(s.from).and_then(|of| of.get(n.as_str())).copied().unwrap_or(e),
        _ => e,
    }
}

/// The first parameter that each call takes from a field of another argument.
fn needless(p: &Closed, f: &Facts) -> Vec<Needless> {
    let mut out = Vec::new();
    let groups: HashMap<MethodKey, MethodKey> = groups(p).into_iter().collect();
    let group = |Made(class, method): Made| {
        groups.get(&Made(class, method)).or_else(|| {
            let owner = p.implementation(class, method)?;
            groups.get(&Made(&owner, method))
        })
    };
    let writes = Writes::of(p, &group);
    let mut of_group: HashMap<&MethodKey, Vec<&MethodKey>> = HashMap::new();
    groups.iter().for_each(|(k, g)| of_group.entry(g).or_default().push(k));
    let change = |k: Made, fields: &HashSet<(String, String)>| writes.change(group(k), fields);
    let bodies = |g: &MethodKey| -> BTreeSet<MethodKey> {
        of_group[g].iter().filter(|k| p.methods.contains_key::<MethodKey>(*k)).map(|k| (*k).clone()).collect()
    };
    let mut sites: BTreeMap<&MethodKey, Vec<Site>> = BTreeMap::new();
    // What is not only called from the bodies of methods keeps its parameters.
    let mut open: BTreeSet<&MethodKey> = BTreeSet::new();
    for (from, m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let Some(g) = called(e).and_then(group) {
                    match &e.kind {
                        ExprKind::Call { recv, args, .. } => {
                            sites.entry(g).or_default().push(Site { from, recv: recv.as_deref(), args });
                        }
                        ExprKind::New { args, .. } => {
                            sites.entry(g).or_default().push(Site { from, recv: None, args });
                        }
                        _ => {}
                    }
                }
            },
            &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                    open.extend(group(Made(c, ctor)));
                }
            },
        );
    }
    let names = names(p, &writes);
    let mut outside = |e: &Expr| {
        walk_expr(e, &mut |e| open.extend(called(e).and_then(group)), &mut |_| {});
    };
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(&mut outside);
    p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args).for_each(&mut outside);
    for (name, c) in &p.classes {
        open.extend(c.constants.iter().filter_map(|k| group(Made(name, &k.ctor))));
    }
    for (g, sites) in &sites {
        if open.contains(g) || **g == p.entry || known_name(&g.1) {
            continue;
        }
        let args = 0..sites[0].args.len();
        // The library's own constructors share a name, whatever they are given.
        if sites.iter().any(|s| s.args.len() != args.len()) {
            continue;
        }
        // Most methods get nothing at all that a field of another argument has.
        if !args.clone().any(|i| sites.iter().any(|s| !sources(f, s, i, &names, &change).is_empty())) {
            continue;
        }
        let members = bodies(g);
        let written = writes.while_running(g);
        for i in args {
            // A method that hands on what it was given itself says nothing about the source.
            let given: Vec<&Site> =
                sites.iter().filter(|s| !(members.contains(s.from) && own(p, s, i))).collect();
            let Some(first) = given.first() else { continue };
            // A number of its own is as good as one that the method notes down.
            let plain =
                |k: &MethodKey| p.methods[k].params[i].ty.is_prim() || p.methods[k].params[i].ty == Type::Str;
            let plain = members.iter().any(plain);
            let source = sources(f, first, i, &names, &change).into_iter().find(|source| {
                given.iter().all(|s| sources(f, s, i, &names, &change).contains(source))
                    && (given.len() == sites.len() && !plain
                        || !written.contains(&(source.1.clone(), source.2.clone())))
                    && sites.iter().all(|s| {
                        !(members.contains(s.from) && own(p, s, i))
                            || match source.0 {
                                Some(j) => own(p, s, j),
                                None => s.recv.is_some_and(|e| matches!(e.kind, ExprKind::This)),
                            }
                    })
                    && members.iter().all(|k| can_ask(p, k, i, source))
            });
            if let Some(source) = source {
                let all = of_group[g].iter().map(|k| (*k).clone()).collect();
                let stays = !written.contains(&(source.1.clone(), source.2.clone()));
                let named = given.iter().filter_map(|s| match &s.args[i].kind {
                    ExprKind::Local(n) => Some((s.from.clone(), n.clone())),
                    _ => None,
                });
                out.push(Needless { group: all, at: i, source, stays, names: named.collect() });
                break;
            }
        }
    }
    out
}

/// Whether the argument is the caller's own parameter at the same place.
fn own(p: &Closed, s: &Site, i: usize) -> bool {
    let param = p.methods[s.from].params.get(i).map(|p| &p.name);
    matches!(&s.args[i].kind, ExprKind::Local(n) if Some(n) == param)
}

/// The other arguments of a call that have the argument `i` in a field, one that is there and still has
/// it when the call is made.
fn sources<'a>(f: &Facts, s: &Site<'a>, i: usize, names: &Names<'a>, change: &Change) -> Vec<Source> {
    let given = meant(s, unwrapped(&s.args[i]), names);
    let ExprKind::Field { obj, class, name } = &given.kind else { return Vec::new() };
    let key = (class.clone(), name.clone());
    if !pure(obj) || f.fields.get(&key).is_none_or(|t| f.null(*t)) {
        return Vec::new();
    }
    let same = |e: &Expr| same_value(e, obj);
    let recv = s.recv.is_some_and(same).then_some(None);
    let args = s.args.iter().enumerate().filter(|(j, a)| *j != i && same(a)).map(|(j, _)| Some(j));
    let found: Vec<Source> =
        recv.into_iter().chain(args).map(|j| (j, key.0.clone(), key.1.clone())).collect();
    if found.is_empty() || stays(given, &s.args[i + 1..], change) {
        found
    } else {
        Vec::new()
    }
}

/// Whether one of the fields can get another value while a method or a constructor runs.
pub type Change<'a> = dyn Fn(Made, &HashSet<(String, String)>) -> bool + 'a;

/// Whether the field keeps its value while the others are worked out.
pub fn stays(field: &Expr, others: &[Expr], change: &Change) -> bool {
    let mut path = HashSet::new();
    let mut now = field;
    let known = loop {
        match &now.kind {
            ExprKind::Field { obj, class, name } => {
                path.insert((class.clone(), name.clone()));
                now = obj;
            }
            ExprKind::This | ExprKind::Local(_) => break true,
            _ => break false,
        }
    };
    let mut stays = true;
    for other in others {
        walk_expr(
            other,
            &mut |e| {
                stays &= match &e.kind {
                    ExprKind::Call { .. } | ExprKind::New { .. } => {
                        // The library makes objects without a look at the program's.
                        let Some(k) = called(e) else { return };
                        known && !change(k, &path)
                    }
                    ExprKind::Assign { .. } | ExprKind::Update { .. } => false,
                    ExprKind::Op(op, _) => crate::touches::reads(op),
                    _ => true,
                };
            },
            &mut |_| {},
        );
    }
    stays
}

/// Methods that the library calls.
pub fn known_name(method: &str) -> bool {
    matches!(method.split('/').next(), Some("toString" | "equals" | "hashCode" | "compareTo" | "compare"))
}

/// Whether the method can take the value of its parameter `i` from where the other argument has it.
fn can_ask(p: &Closed, k: &MethodKey, i: usize, (j, class, name): &Source) -> bool {
    let m = &p.methods[k];
    let holder = match j {
        Some(j) => m.params[*j].ty.clone(),
        None => Type::Class(k.0.clone(), Vec::new()),
    };
    if !matches!(&holder, Type::Class(c, _) if p.declaring(c, name) == Some(class)
        && (j.is_none() || !crate::opened::is_kind(p, c)))
    {
        return false;
    }
    let param = &m.params[i].name;
    let is = |e: &Expr, n: &str| matches!(&e.kind, ExprKind::Local(m) if m == n);
    let mut can = true;
    walk(
        m.body.as_deref().unwrap_or_default(),
        &mut |e| match &e.kind {
            ExprKind::Assign { target, value } => {
                can &= !is(target, param) && j.is_none_or(|j| !is(target, &m.params[j].name));
                // An object that keeps what its constructor is given has it from the constructor.
                can &= m.kind != MethodKind::Ctor || !is(value, param);
            }
            ExprKind::Update { target, .. } => can &= !is(target, param),
            ExprKind::Lambda { body, .. } => walk(body, &mut |e| can &= !is(e, param), &mut |_| {}),
            _ => {}
        },
        &mut |_| {},
    );
    can
}

/// Takes the parameter from the methods and from every call that names one of them. Where the field
/// can get another value, a local has the one that it had at first.
fn remove(p: &mut Closed, Needless { group, at, source: (j, class, name), stays, names }: &Needless) {
    let at = *at;
    for (k, n) in names {
        say(p.methods.get_mut(k).and_then(|m| m.body.as_mut()).expect("the method of a call"), n);
    }
    for (k, m) in &mut p.methods {
        let Some(body) = &mut m.body else { continue };
        if group.contains(k) {
            let Param { name: param, ty } = m.params[at].clone();
            let (kind, of) = match j.map(|j| m.params[j].clone()) {
                Some(holder) => (ExprKind::Local(holder.name), holder.ty),
                None => (ExprKind::This, Type::Class(k.0.clone(), Vec::new())),
            };
            let field = |line: u32| {
                let obj = Box::new(Expr { id: 0, ty: of.clone(), line, kind: kind.clone() });
                let kind = ExprKind::Field { obj, class: class.clone(), name: name.clone() };
                Expr { id: 0, ty: ty.clone(), line, kind }
            };
            if *stays {
                rewrite_stmts(body, &mut |e| {
                    if matches!(&e.kind, ExprKind::Local(n) if *n == param) {
                        *e = field(e.line);
                    }
                });
            } else {
                let kind = StmtKind::Let { name: param, ty: ty.clone(), init: Some(field(m.line)) };
                body.insert(0, Stmt { line: m.line, kind });
            }
        }
        rewrite_stmts(body, &mut |e| {
            if called(e).is_some_and(|k| group.contains(&k))
                && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut e.kind
            {
                args.remove(at);
            }
        });
    }
    for k in group {
        if let Some(m) = p.methods.get_mut(k) {
            m.params.remove(at);
        }
    }
}
