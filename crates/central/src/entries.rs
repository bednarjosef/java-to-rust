//! What a program does at one key of a map in several steps, as the one step that the library has
//! for it: `list = map.get(k); if (list == null) { list = new ArrayList(); map.put(k, list); }` is
//! `map.computeIfAbsent(k, ..)`, and `map.put(k, map.containsKey(k) ? map.get(k) + 1 : 1)` is
//! `map.merge(k, 1, ..)`. What the map holds then has one name less, and Rust looks it up once.

use crate::generate::same_value;
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches::Touches;
use hashbrown::HashSet;
use std::collections::BTreeSet;

pub fn entries(p: &mut Closed) {
    let quiet = quiet(p);
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let mut looks = false;
        walk(
            body,
            &mut |e| looks |= matches!(&e.kind, ExprKind::Op(n, _) if n == "has" || n.starts_with("map.")),
            &mut |_| {},
        );
        if !looks {
            continue;
        }
        asked_first(body);
        let mut names = crate::tidy::names(&m.params, body);
        // What is under a key can be nothing at all, but a number is needed here.
        let number = |_: &Expr, e: &Expr| e.ty.is_prim();
        name_keys(body, &quiet);
        rewrite_stmts(body, &mut |e| _ = or_else(e, &number));
        Entries { quiet: &quiet }.list(body, &mut names);
        make_keys(body);
    }
}

/// The classes whose objects are made without anything that fails, calls something or changes another one.
fn quiet(p: &Closed) -> HashSet<(String, String)> {
    let mut out = HashSet::new();
    for (key, m) in &p.methods {
        if m.kind != MethodKind::Ctor {
            continue;
        }
        let loud = std::cell::Cell::new(false);
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::Call { .. } | ExprKind::Match { .. } => loud.set(true),
                // `made++` tells how many there are.
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    let own = match &target.kind {
                        ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::This),
                        ExprKind::Local(_) => true,
                        _ => false,
                    };
                    loud.set(loud.get() || !own);
                }
                _ => {}
            },
            &mut |s| {
                if matches!(
                    s.kind,
                    StmtKind::Throw(_)
                        | StmtKind::Construct { .. }
                        | StmtKind::Loop { .. }
                        | StmtKind::Try { .. }
                ) {
                    loud.set(true);
                }
            },
        );
        if !loud.get() {
            out.insert(key.clone());
        }
    }
    out
}

/// `new Point(x, y)`, where it only is a key: another one that is made of the same is the same key.
const KEY: &str = "key.new";

/// Calls `f` on what is a key in the expression.
fn key(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
    if let ExprKind::Op(name, args) = &mut e.kind
        && (name.starts_with("map.") || matches!(name.as_str(), "has" | "set.add" | "set.remove"))
        && args.len() > 1
    {
        f(&mut args[1]);
    }
}

fn name_keys(body: &mut Vec<Stmt>, quiet: &HashSet<(String, String)>) {
    rewrite_stmts(body, &mut |e| {
        key(e, &mut |e| {
            if let (ExprKind::New { ctor, args }, Type::Class(class, _)) = (&mut e.kind, &e.ty)
                && quiet.contains(&(class.clone(), ctor.clone()))
                && args.iter().all(|a| same_value(a, a))
            {
                e.kind = ExprKind::Op(format!("{KEY} {class} {ctor}"), std::mem::take(args));
            }
        });
    });
}

fn make_keys(body: &mut Vec<Stmt>) {
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Op(name, args) = &mut e.kind
            && name.starts_with(KEY)
        {
            let ctor = name.rsplit(' ').next().unwrap_or_default().to_string();
            e.kind = ExprKind::New { ctor, args: std::mem::take(args) };
        }
    });
}

struct Entries<'a> {
    quiet: &'a HashSet<(String, String)>,
}

/// A map and a key, which both stay what they are while they are read.
type Entry<'a> = (&'a Expr, &'a Expr);

fn entry<'a>(name: &str, e: &'a Expr) -> Option<Entry<'a>> {
    match &e.kind {
        ExprKind::Op(op, args) if op == name && args[..2].iter().all(|a| same_value(a, a)) => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

fn same(a: Entry, b: Entry) -> bool {
    same_value(a.0, b.0) && same_value(a.1, b.1)
}

/// `map.put(k, v);`
fn put(s: &Stmt) -> Option<(Entry<'_>, &Expr)> {
    let StmtKind::Expr(e) = &s.kind else { return None };
    let ExprKind::Op(_, args) = &e.kind else { return None };
    Some((entry("map.put", e)?, &args[2]))
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// The local that is missing where the test holds.
fn missing(c: &Expr) -> Option<&str> {
    let ExprKind::Binary { op: BinOp::Eq, l, r } = &c.kind else { return None };
    match (&l.kind, &r.kind) {
        (ExprKind::Local(n), ExprKind::Null) | (ExprKind::Null, ExprKind::Local(n)) => Some(n),
        _ => None,
    }
}

/// The entry that a test asks for, and whether it is there where the test holds.
fn asked(c: &Expr) -> Option<(Entry<'_>, bool)> {
    match &c.kind {
        ExprKind::Unary { op: UnOp::Not, e } => asked(e).map(|(at, there)| (at, !there)),
        _ => entry("map.has", c).map(|at| (at, true)),
    }
}

/// Puts something under a key where the test whether there was anything has gone:
/// `if (map.putIfAbsent(k, v) != null) { throw .. }` is `if (map.containsKey(k)) { throw .. }`, and
/// `map.put(k, v);` after it.
fn asked_first(body: &mut Vec<Stmt>) {
    crate::dissolve::each_list(body, &mut |list| {
        let mut i = 0;
        while i < list.len() {
            i += 1;
            let s = &mut list[i - 1];
            let StmtKind::If { c, t, e } = &mut s.kind else { continue };
            let (is_new, asks) = match &c.kind {
                ExprKind::Binary { op: BinOp::Eq, l, r } if matches!(r.kind, ExprKind::Null) => (true, l),
                ExprKind::Binary { op: BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => (false, l),
                _ => continue,
            };
            let ExprKind::Op(_, args) = &asks.kind else { continue };
            let Some(found) = entry("map.put_if_absent", asks).filter(|_| pure(&args[2])) else { continue };
            let has = Expr { ty: Type::Bool, ..op("map.has", vec![anew(found.0), anew(found.1)], c) };
            let put = op("map.put", vec![anew(found.0), anew(found.1), anew(&args[2])], asks);
            let put = Stmt { line: s.line, kind: StmtKind::Expr(put) };
            if is_new {
                let kind = ExprKind::Unary { op: UnOp::Not, e: Box::new(has.clone()) };
                *c = Expr { kind, ..has };
                t.insert(0, put);
            } else {
                *c = has;
                match e.is_empty() && crate::simplify::leaves(t) {
                    true => list.insert(i, put),
                    false => e.insert(0, put),
                }
            }
        }
    });
}

/// What a statement gives a local that it declares or assigns.
fn given(s: &Stmt) -> Option<(&str, &Expr)> {
    match &s.kind {
        StmtKind::Let { name, init: Some(e), .. } => Some((name, e)),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => match &target.kind {
            ExprKind::Local(n) => Some((n, value)),
            _ => None,
        },
        _ => None,
    }
}

fn given_mut(s: &mut Stmt) -> Option<&mut Expr> {
    match &mut s.kind {
        StmtKind::Let { init, .. } => init.as_mut(),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => Some(value),
        _ => None,
    }
}

/// The expression anew, to stand beside the one it is taken from.
fn anew(e: &Expr) -> Expr {
    let mut e = e.clone();
    rewrite(&mut e, &mut |e| e.id = 0);
    e
}

fn op(name: &str, args: Vec<Expr>, like: &Expr) -> Expr {
    Expr { id: 0, ty: like.ty.clone(), line: like.line, kind: ExprKind::Op(name.into(), args) }
}

/// Whether the two are written the same.
fn alike(a: &Expr, b: &Expr) -> bool {
    let bare = |e: &Expr| {
        let mut e = e.clone();
        rewrite(&mut e, &mut |e| (e.id, e.line) = (0, 0));
        format!("{e:?}")
    };
    bare(a) == bare(b)
}

/// The number without what puts it in a box.
fn unboxed(e: &Expr) -> &Expr {
    let bare = |t: &Type| if let Type::Boxed(t) = t { (**t).clone() } else { t.clone() };
    match &e.kind {
        ExprKind::Cast(inner) if bare(&e.ty) == bare(&inner.ty) => unboxed(inner),
        _ => e,
    }
}

/// How often the statement looks up the entry.
fn looks(s: &Stmt, at: Entry) -> usize {
    let mut found = 0;
    walk_stmt(
        s,
        &mut |e| found += usize::from(entry("map.get", e).is_some_and(|x| same(x, at))),
        &mut |_| {},
    );
    found
}

/// The part of the expression that is worked out before all others.
fn first(e: &mut Expr) -> &mut Expr {
    let goes_on = match &e.kind {
        ExprKind::Op(name, args) => !name.starts_with("map.") && !args.is_empty(),
        ExprKind::Cast(_) | ExprKind::Binary { .. } | ExprKind::Field { .. } => true,
        ExprKind::Call { recv, .. } => recv.is_some(),
        ExprKind::Update { target, .. } => matches!(target.kind, ExprKind::Field { .. }),
        _ => false,
    };
    if !goes_on {
        return e;
    }
    match &mut e.kind {
        ExprKind::Op(_, args) => first(&mut args[0]),
        ExprKind::Cast(e) | ExprKind::Binary { l: e, .. } | ExprKind::Field { obj: e, .. } => first(e),
        ExprKind::Call { recv: Some(e), .. } | ExprKind::Update { target: e, .. } => first(e),
        _ => unreachable!("goes on"),
    }
}

/// `map.containsKey(k) ? map.get(k) : 0`, if `sure` says that what is there is something.
fn or_else(e: &mut Expr, sure: &dyn Fn(&Expr, &Expr) -> bool) -> bool {
    let ExprKind::Cond { c, t, e: other } = &e.kind else { return false };
    let Some((at, there)) = asked(c) else { return false };
    let (get, or) = if there { (t, other) } else { (other, t) };
    if entry("map.get", unboxed(get)).is_none_or(|x| !same(x, at)) || !pure(or) || !sure(at.0, e) {
        return false;
    }
    let get = unboxed(get);
    let mut value = anew(or);
    if value.ty != get.ty {
        value = Expr { id: 0, ty: get.ty.clone(), line: e.line, kind: ExprKind::Cast(Box::new(value)) };
    }
    let mut found = op("map.get_or", vec![anew(at.0), anew(at.1), value], get);
    if found.ty != e.ty {
        found = Expr { id: 0, ty: e.ty.clone(), line: e.line, kind: ExprKind::Cast(Box::new(found)) };
    }
    *e = found;
    true
}

impl Entries<'_> {
    /// Whether the value can as well be made while its entry is looked up.
    fn calm(&self, e: &Expr) -> bool {
        match &e.kind {
            _ if pure(e) => true,
            ExprKind::New { ctor, args } => {
                matches!(&e.ty, Type::Class(c, _) if self.quiet.contains(&(c.clone(), ctor.clone())))
                    && args.iter().all(|a| self.calm(a))
            }
            ExprKind::Op(name, args) => {
                (name.contains(".new") || name.ends_with(".of") && name != "big.of")
                    && args.iter().all(|a| self.calm(a))
            }
            ExprKind::Items(items) => items.iter().all(|a| self.calm(a)),
            ExprKind::NewArray(dims) => dims.iter().all(|d| matches!(d.kind, ExprKind::Int(0..))),
            ExprKind::Cast(inner) => inner.ty.is_prim() && self.calm(inner),
            _ => false,
        }
    }

    fn list(&self, body: &mut Vec<Stmt>, names: &mut BTreeSet<String>) {
        let mut at = 0;
        let number = |_: &Expr, e: &Expr| e.ty.is_prim();
        while at < body.len() {
            while self.made(body, at, names)
                || self.or(body, at)
                || self.both_ways(body, at, names)
                || self.filled(body, at, names)
                || self.told(body, at, names)
                || self.seen(body, at)
                || once(body, at)
                || or_return(body, at, &number)
            {}
            at += 1;
        }
        for s in body {
            own_bodies(s, &mut |b| self.list(b, names));
            inner_bodies(s, &mut |b| self.list(b, names));
        }
    }

    /// `map.computeIfAbsent(k, _ -> value)`.
    fn or_made(&self, at: Entry, value: Expr, names: &mut BTreeSet<String>) -> Expr {
        let name = (2..).map(|n| format!("key#{n}")).find(|n| !names.contains(n)).expect("there is one");
        names.insert(name.clone());
        let ty = value.ty.clone();
        let line = value.line;
        let made = Stmt { line, kind: StmtKind::Return(Some(value)) };
        let kind = ExprKind::Lambda {
            params: vec![Param { name, ty: at.1.ty.clone() }],
            body: vec![made],
            method: None,
        };
        let make = Expr { id: 0, ty: Type::Fn(vec![at.1.ty.clone()], Box::new(ty.clone())), line, kind };
        let kind = ExprKind::Op("map.compute_if_absent".into(), vec![anew(at.0), anew(at.1), make]);
        Expr { id: 0, ty, line, kind }
    }

    /// `x = map.get(k); if (x == null) { x = new ..; map.put(k, x); }`
    fn made(&self, body: &mut Vec<Stmt>, at: usize, names: &mut BTreeSet<String>) -> bool {
        let Some((x, get)) = given(&body[at]) else { return false };
        let Some(found) = entry("map.get", get) else { return false };
        let Some(Stmt { kind: StmtKind::If { c, t, e }, .. }) = body.get(at + 1) else { return false };
        if missing(c) != Some(x) || !e.is_empty() || is_local(found.1, x) {
            return false;
        }
        let gives = |s: &'_ Stmt| given(s).filter(|(n, _)| *n == x).map(|(_, v)| v.clone());
        let puts = |s: &Stmt| put(s).filter(|(to, _)| same(*to, found)).map(|(_, v)| v.clone());
        let value = match &t[..] {
            [one] => puts(one).and_then(|v| match v.kind {
                ExprKind::Assign { target, value } if is_local(&target, x) => Some(*value),
                _ => None,
            }),
            [one, two] => match (gives(one), puts(two)) {
                (Some(value), Some(v)) if is_local(&v, x) => Some(value),
                _ => match (puts(one), gives(two)) {
                    (Some(value), Some(v)) if entry("map.get", &v).is_some_and(|at| same(at, found)) => {
                        Some(value)
                    }
                    _ => None,
                },
            },
            [one, two, three] => match (given(one), puts(two), gives(three)) {
                (Some((y, value)), Some(a), Some(b))
                    if is_local(&a, y)
                        && is_local(&b, y)
                        && matches!(&one.kind, StmtKind::Let { .. })
                        && y != x =>
                {
                    Some(value.clone())
                }
                _ => None,
            },
            _ => None,
        };
        let Some(value) = value.filter(|v| self.calm(v) && !names_it(v, x)) else { return false };
        let made = Expr { ty: get.ty.clone(), ..self.or_made(found, value, names) };
        *given_mut(&mut body[at]).expect("it gives a local something") = made;
        body.remove(at + 1);
        true
    }

    /// `x = map.get(k); if (x == null) { x = 0; }`
    fn or(&self, body: &mut Vec<Stmt>, at: usize) -> bool {
        let Some((x, get)) = given(&body[at]) else { return false };
        let Some(found) = entry("map.get", get) else { return false };
        let Some(Stmt { kind: StmtKind::If { c, t, e }, .. }) = body.get(at + 1) else { return false };
        let value = match &t[..] {
            [one] if missing(c) == Some(x) && e.is_empty() => given(one).filter(|(n, _)| *n == x),
            _ => None,
        };
        let Some((_, value)) = value.filter(|(_, v)| pure(v) && !names_it(v, x)) else { return false };
        let args = vec![anew(found.0), anew(found.1), value.clone()];
        let or = op("map.get_or", args, get);
        *given_mut(&mut body[at]).expect("it gives a local something") = or;
        body.remove(at + 1);
        true
    }

    /// `if (map.containsKey(k)) { map.put(k, map.get(k) + 1); } else { map.put(k, 1); }`, and the
    /// same with a list that gets one more element.
    fn both_ways(&self, body: &mut [Stmt], at: usize, names: &mut BTreeSet<String>) -> bool {
        let StmtKind::If { c, t, e } = &body[at].kind else { return false };
        let Some((found, there)) = asked(c) else { return false };
        let (t, e) = if there { (t, e) } else { (e, t) };
        let [once] = &t[..] else { return false };
        let is_it = |e: &Expr| entry("map.get", e).is_some_and(|x| same(x, found));
        // Both put a number there.
        if let ([other], Some((to, new))) = (&e[..], put(once))
            && same(to, found)
            && let Some((to, start)) = put(other)
            && same(to, found)
        {
            let Some(merged) = self.merged(found, new, start, &is_it, names) else { return false };
            body[at].kind = StmtKind::Expr(merged);
            return true;
        }
        if looks(once, found) != 1 {
            return false;
        }
        let (value, rest, name) = match &e[..] {
            // `map.put(k, new ..); map.get(k).add(x);`
            [one, two] if put(one).is_some_and(|(to, _)| same(to, found)) => {
                (put(one).expect("it puts").1, two, None)
            }
            // `list = new ..; list.add(x); map.put(k, list);`
            [one, two, three]
                if put(three).is_some_and(|(to, v)| {
                    same(to, found) && given(one).is_some_and(|(n, _)| is_local(v, n))
                }) && matches!(one.kind, StmtKind::Let { .. }) =>
            {
                let (name, value) = given(one).expect("it has a value");
                (value, two, Some(name))
            }
            _ => return false,
        };
        let (StmtKind::Expr(a), StmtKind::Expr(b)) = (&once.kind, &rest.kind) else { return false };
        let mut a = a.clone();
        if !is_it(first(&mut a)) || !self.calm(value) {
            return false;
        }
        let mut same_there = a.clone();
        if let Some(name) = name {
            let held = first(&mut same_there);
            held.kind = ExprKind::Local(name.to_string());
        }
        let (mut x, mut y) = (same_there, b.clone());
        // The types of the two ways to name it can differ.
        first(&mut x).ty = Type::Void;
        first(&mut y).ty = Type::Void;
        if !alike(&x, &y) {
            return false;
        }
        let held = first(&mut a);
        *held = Expr { ty: held.ty.clone(), ..self.or_made(found, value.clone(), names) };
        body[at].kind = StmtKind::Expr(a);
        true
    }

    /// `map.merge(k, start, (old, new) -> old + new)`, if `new` is what is there and `start` more.
    fn merged(
        &self,
        at: Entry,
        new: &Expr,
        start: &Expr,
        is_it: &dyn Fn(&Expr) -> bool,
        names: &mut BTreeSet<String>,
    ) -> Option<Expr> {
        let ExprKind::Binary { op: how, l, r } = &unboxed(new).kind else { return None };
        let commutes = matches!(how, BinOp::Add | BinOp::Mul);
        let more = if is_it(unboxed(l)) {
            r
        } else if commutes && is_it(unboxed(r)) {
            l
        } else {
            return None;
        };
        if !alike(unboxed(more), unboxed(start)) || !pure(more) || l.ty != r.ty {
            return None;
        }
        let mut names = ["old", "new"].map(|base| {
            let n = (2..).map(|n| format!("{base}#{n}")).find(|n| !names.contains(n)).expect("there is one");
            names.insert(n.clone());
            n
        });
        let ty = start.ty.clone();
        let local = |n: &str| {
            let held = Expr { id: 0, ty: ty.clone(), line: new.line, kind: ExprKind::Local(n.to_string()) };
            if ty == l.ty {
                held
            } else {
                Expr { id: 0, ty: l.ty.clone(), line: new.line, kind: ExprKind::Cast(Box::new(held)) }
            }
        };
        let (a, b) = (Box::new(local(&names[0])), Box::new(local(&names[1])));
        let mut sum = Expr { kind: ExprKind::Binary { op: *how, l: a, r: b }, id: 0, ..unboxed(new).clone() };
        if sum.ty != ty {
            sum = Expr { id: 0, ty: ty.clone(), line: new.line, kind: ExprKind::Cast(Box::new(sum)) };
        }
        let join = Expr {
            id: 0,
            ty: Type::Fn(vec![ty.clone(), ty.clone()], Box::new(ty.clone())),
            line: new.line,
            kind: ExprKind::Lambda {
                params: names.iter_mut().map(|n| Param { name: std::mem::take(n), ty: ty.clone() }).collect(),
                body: vec![Stmt { line: new.line, kind: StmtKind::Return(Some(sum)) }],
                method: None,
            },
        };
        let args = vec![anew(at.0), anew(at.1), anew(start), join];
        Some(Expr { id: 0, ty, line: new.line, kind: ExprKind::Op("map.merge".into(), args) })
    }

    /// `if (!map.containsKey(k)) { map.put(k, new ..); } map.get(k).add(x);`
    fn filled(&self, body: &mut Vec<Stmt>, at: usize, names: &mut BTreeSet<String>) -> bool {
        let (found, value) = match &body[at].kind {
            StmtKind::If { c, t, e } if e.is_empty() && t.len() == 1 => {
                let found = match asked(c) {
                    Some((found, false)) => found,
                    _ => match &c.kind {
                        ExprKind::Binary { op: BinOp::Eq, l, r } if matches!(r.kind, ExprKind::Null) => {
                            let Some(found) = entry("map.get", l) else { return false };
                            found
                        }
                        _ => return false,
                    },
                };
                let Some((to, value)) = put(&t[0]) else { return false };
                if !same(to, found) {
                    return false;
                }
                (found, value)
            }
            StmtKind::Expr(e) => {
                let ExprKind::Op(_, args) = &e.kind else { return false };
                let Some(found) = entry("map.put_if_absent", e) else { return false };
                (found, &args[2])
            }
            _ => return false,
        };
        let (Some(next), true) = (body.get(at + 1), self.calm(value)) else { return false };
        if looks(next, found) != 1 {
            return false;
        }
        let is_it = |e: &Expr| entry("map.get", e).is_some_and(|x| same(x, found));
        let mut new = next.clone();
        // A new value takes the place of the first one at once.
        let over = put(next).is_some_and(|(to, _)| same(to, found)) && pure(value);
        let held = match &mut new.kind {
            StmtKind::Expr(e) => match &mut e.kind {
                ExprKind::Op(_, args) if over => first(&mut args[2]),
                ExprKind::Assign { target, value } if matches!(target.kind, ExprKind::Local(_)) => {
                    first(value)
                }
                _ if over => return false,
                _ => first(e),
            },
            StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => first(e),
            StmtKind::Each { over, .. } => first(over),
            _ => return false,
        };
        if !is_it(held) {
            return false;
        }
        *held = if over {
            op("map.get_or", vec![anew(found.0), anew(found.1), value.clone()], held)
        } else {
            Expr { ty: held.ty.clone(), ..self.or_made(found, value.clone(), names) }
        };
        body[at] = new;
        body.remove(at + 1);
        true
    }

    /// `n = map.get(k); map.put(k, n == null ? 1 : n + 1);`, and the same with an `if`.
    fn told(&self, body: &mut Vec<Stmt>, at: usize, names: &mut BTreeSet<String>) -> bool {
        let StmtKind::Let { name, init: Some(get), .. } = &body[at].kind else { return false };
        let Some(found) = entry("map.get", get) else { return false };
        let Some(next) = body.get(at + 1) else { return false };
        let (c, there, other) = match &next.kind {
            StmtKind::If { c, t, e } => match (&t[..], &e[..]) {
                ([t], [e]) => match (put(t), put(e)) {
                    (Some((a, t)), Some((b, e))) if same(a, found) && same(b, found) => (c, t, e),
                    _ => return false,
                },
                _ => return false,
            },
            _ => match put(next) {
                Some((to, value)) if same(to, found) => match &unboxed(value).kind {
                    ExprKind::Cond { c, t, e } => (&**c, &**t, &**e),
                    _ => return false,
                },
                _ => return false,
            },
        };
        let (there, other) = match &c.kind {
            _ if missing(c) == Some(name) => (other, there),
            ExprKind::Binary { op: BinOp::Ne, l, r }
                if is_local(l, name) && matches!(r.kind, ExprKind::Null) =>
            {
                (there, other)
            }
            _ => return false,
        };
        let later = body[at + 2..].iter().any(|s| {
            let mut found = assigns(std::slice::from_ref(s), name);
            walk_stmt(s, &mut |e| found |= is_local(e, name), &mut |_| {});
            found
        });
        let is_it = |e: &Expr| is_local(e, name);
        let ty = get.ty.clone();
        let start = if other.ty == ty {
            other.clone()
        } else {
            Expr { id: 0, ty, line: other.line, kind: ExprKind::Cast(Box::new(other.clone())) }
        };
        if later {
            return false;
        }
        let Some(merged) = self.merged(found, there, &start, &is_it, names) else { return false };
        body[at].kind = StmtKind::Expr(merged);
        body.remove(at + 1);
        true
    }

    /// `if (!set.contains(x)) { set.add(x); .. }`, `if (set.contains(x)) { return; } set.add(x);`, and
    /// `if (set.contains(x)) { set.remove(x); .. }`.
    fn seen(&self, body: &mut Vec<Stmt>, at: usize) -> bool {
        let StmtKind::If { c, t, e } = &body[at].kind else { return false };
        let (test, new): (&Expr, bool) = match &c.kind {
            ExprKind::Unary { op: UnOp::Not, e } => (e, true),
            _ => (c, false),
        };
        let Some(found) = entry("has", test).filter(|at| matches!(at.0.ty, Type::Set(_))) else {
            return false;
        };
        let does = |s: &Stmt, what: &str| match &s.kind {
            StmtKind::Expr(e) => entry(what, e).is_some_and(|x| same(x, found)),
            _ => false,
        };
        let adds = |s: &Stmt| does(s, "set.add");
        if !new && t.first().is_some_and(|s| does(s, "set.remove")) {
            let StmtKind::If { c, t, e } = &mut body[at].kind else { unreachable!("an if") };
            let StmtKind::Expr(remove) = t.remove(0).kind else { unreachable!("it removes") };
            let remove = Expr { ty: Type::Bool, ..remove };
            if t.is_empty() && e.is_empty() {
                body[at].kind = StmtKind::Expr(remove);
            } else {
                *c = remove;
            }
            return true;
        }
        let add = if new && t.first().is_some_and(adds) && e.is_empty() {
            t[0].clone()
        } else if !new && e.is_empty() && diverges(t) && body.get(at + 1).is_some_and(adds) {
            body[at + 1].clone()
        } else {
            return false;
        };
        let StmtKind::Expr(add) = add.kind else { unreachable!("it adds") };
        // To look for a text costs nothing, to put it there a copy of it.
        if matches!(add.kind, ExprKind::Op(_, ref args) if matches!(args[1].ty, Type::Str)) {
            return false;
        }
        let add = Expr { ty: Type::Bool, ..add };
        if new && t.len() == 1 {
            body[at].kind = StmtKind::Expr(add);
            return true;
        }
        let StmtKind::If { c, t, .. } = &mut body[at].kind else { unreachable!("an if") };
        if new {
            *c = add;
            t.remove(0);
        } else {
            let line = c.line;
            *c = Expr {
                id: 0,
                ty: Type::Bool,
                line,
                kind: ExprKind::Unary { op: UnOp::Not, e: Box::new(add) },
            };
            body.remove(at + 1);
        }
        true
    }
}

/// `n = map.getOrDefault(k, 0); map.put(k, n + 1);`, where `n` is used only there.
fn once(body: &mut Vec<Stmt>, at: usize) -> bool {
    let StmtKind::Let { name, init: Some(value), .. } = &body[at].kind else { return false };
    let (or, made) = (entry("map.get_or", value), entry("map.compute_if_absent", value));
    let (Some(found), Some(_)) = (or.or(made), body.get(at + 1)) else { return false };
    let mut uses = 0;
    walk(&body[at + 1..], &mut |e| uses += usize::from(is_local(e, name)), &mut |_| {});
    if uses != 1 {
        return false;
    }
    let mut next = body[at + 1].clone();
    let over = or.is_some();
    if over && put(&next).is_none_or(|(to, _)| !same(to, found)) {
        return false;
    }
    let StmtKind::Expr(e) = &mut next.kind else { return false };
    let held = match &mut e.kind {
        ExprKind::Op(_, args) if over => first(&mut args[2]),
        _ if over => return false,
        _ => first(e),
    };
    if !is_local(held, name) {
        return false;
    }
    *held = value.clone();
    body[at] = next;
    body.remove(at + 1);
    true
}

/// `if (map.containsKey(k)) { return map.get(k); } return -1;`
fn or_return(body: &mut Vec<Stmt>, at: usize, sure: &dyn Fn(&Expr, &Expr) -> bool) -> bool {
    let StmtKind::If { c, t, e } = &body[at].kind else { return false };
    let other = match (&e[..], body.get(at + 1)) {
        ([other], _) => other,
        ([], Some(other)) => other,
        _ => return false,
    };
    let [Stmt { kind: StmtKind::Return(Some(t)), .. }] = &t[..] else { return false };
    let StmtKind::Return(Some(other)) = &other.kind else { return false };
    if asked(c).is_none() {
        return false;
    }
    let kind = ExprKind::Cond { c: Box::new(c.clone()), t: Box::new(t.clone()), e: Box::new(other.clone()) };
    let mut value = Expr { id: 0, ty: t.ty.clone(), line: t.line, kind };
    if t.ty != other.ty {
        return false;
    }
    or_else(&mut value, sure);
    if matches!(value.kind, ExprKind::Cond { .. }) {
        return false;
    }
    body[at].kind = StmtKind::Return(Some(value));
    body.truncate(at + 1);
    true
}

/// The program with `x = map.get(k); if (x != null) { .. }` for `if (map.containsKey(k)) { .. }`
/// that goes on to look up the same key, where all that the map holds is there.
pub fn looked_up(p: &Closed, f: &Facts) -> Option<Closed> {
    let quiet = quiet(p);
    let asks = |m: &&MethodKey| {
        let mut found = false;
        let body = p.methods[*m].body.as_deref().unwrap_or_default();
        let has = |e: &Expr| matches!(&e.kind, ExprKind::Op(name, _) if name == "map.has");
        let mut asks = |e: &Expr| found |= has(e) || Seen::of(e).is_some();
        walk(body, &mut asks, &mut |_| {});
        found
    };
    let methods: Vec<MethodKey> = p.methods.keys().filter(asks).cloned().collect();
    if methods.is_empty() {
        return None;
    }
    let touches = Touches::find(p);
    let mut out = p.clone();
    let mut changed = false;
    for k in &methods {
        let m = out.methods.get_mut(k).expect("a key");
        let body = m.body.as_mut().expect("it asks for something");
        let mut names = crate::tidy::names(&m.params, body);
        let full = |map: &Expr, _: &Expr| map.id != 0 && !f.null(f.arg(f.of(map), 1));
        name_keys(body, &quiet);
        rewrite_stmts(body, &mut |e| changed |= or_else(e, &full));
        LookUps { p, f, touches: &touches, names: &mut names, changed: &mut changed }.list(body);
        make_keys(body);
    }
    changed.then(|| {
        crate::simplify::simplify(&mut out);
        out
    })
}

struct LookUps<'a> {
    p: &'a Closed,
    f: &'a Facts,
    touches: &'a Touches,
    names: &'a mut BTreeSet<String>,
    changed: &'a mut bool,
}

impl LookUps<'_> {
    fn list(&mut self, body: &mut Vec<Stmt>) {
        let mut at = 0;
        while at < body.len() {
            let full = |map: &Expr, _: &Expr| self.full(map);
            let done = or_return(body, at, &full)
                || self.known(body, at)
                || self.taken(body, at)
                || self.taken_out(body, at);
            *self.changed |= done;
            at += 1;
        }
        for s in body {
            own_bodies(s, &mut |b| self.list(b));
            inner_bodies(s, &mut |b| self.list(b));
        }
    }

    /// Whether something is under each key of the map.
    fn full(&self, map: &Expr) -> bool {
        // One that is new here has no facts.
        map.id != 0 && !self.f.null(self.f.arg(self.f.of(map), 1))
    }

    /// `if (map.containsKey(k)) { map.remove(k); .. }`
    fn taken(&self, body: &mut [Stmt], at: usize) -> bool {
        let StmtKind::If { c, t, .. } = &body[at].kind else { return false };
        let Some((found, true)) = asked(c) else { return false };
        let Some(Stmt { kind: StmtKind::Expr(remove), .. }) = t.first() else { return false };
        if entry("map.remove", remove).is_none_or(|x| !same(x, found)) || !self.full(found.0) {
            return false;
        }
        let Type::Map(_, held) = &found.0.ty else { return false };
        let removed = Expr { ty: (**held).clone(), ..remove.clone() };
        let StmtKind::If { c, t, e } = &mut body[at].kind else { unreachable!("an if") };
        if t.len() == 1 && e.is_empty() {
            body[at].kind = StmtKind::Expr(removed);
            return true;
        }
        let null = Expr { id: 0, ty: Type::Null, line: c.line, kind: ExprKind::Null };
        let kind = ExprKind::Binary { op: BinOp::Ne, l: Box::new(removed), r: Box::new(null) };
        *c = Expr { id: 0, ty: Type::Bool, line: c.line, kind };
        t.remove(0);
        true
    }

    /// `if (map.containsKey(k)) { map.put(other, map.remove(k)); .. }`
    fn taken_out(&mut self, body: &mut Vec<Stmt>, at: usize) -> bool {
        let StmtKind::If { c, t, .. } = &body[at].kind else { return false };
        let Some((found, true)) = asked(c) else { return false };
        let takes = |e: &Expr| entry("map.remove", e).is_some_and(|x| same(x, found));
        // Nothing comes before that could tell.
        let still =
            |e: &Expr| matches!(e.kind, ExprKind::Local(_) | ExprKind::Str(_)) || same_value(e, found.0);
        let named = match t.first().map(|s| &s.kind) {
            Some(StmtKind::Let { name, init: Some(e), .. }) if takes(e) => Some(name.clone()),
            Some(StmtKind::Expr(Expr { kind: ExprKind::Op(_, args), .. }))
                if args.iter().position(takes).is_some_and(|i| args[..i].iter().all(still)) =>
            {
                None
            }
            _ => return false,
        };
        let Type::Map(_, held) = &found.0.ty else { return false };
        if !self.full(found.0) || named.as_ref().is_some_and(|n| assigns(t, n)) {
            return false;
        }
        let (map, held) = (found.0.clone(), (**held).clone());
        let key = found.1.clone();
        let line = c.line;
        let name = named.clone().unwrap_or_else(|| self.new_name());
        let StmtKind::If { c, t, .. } = &mut body[at].kind else { unreachable!("an if") };
        let new = |ty: Type, kind: ExprKind| Expr { id: 0, ty, line, kind };
        let one = new(held.clone(), ExprKind::Local(name.clone()));
        if named.is_some() {
            t.remove(0);
        } else {
            rewrite_stmt(&mut t[0], &mut |e| {
                if entry("map.remove", e).is_some_and(|x| same(x, (&map, &key))) {
                    *e = one.clone();
                }
            });
        }
        let null = new(Type::Null, ExprKind::Null);
        *c = new(Type::Bool, ExprKind::Binary { op: BinOp::Ne, l: Box::new(one), r: Box::new(null) });
        let taken = new(held.clone(), ExprKind::Op("map.remove".into(), vec![anew(&map), anew(&key)]));
        body.insert(at, Stmt { line, kind: StmtKind::Let { name, ty: held, init: Some(taken) } });
        true
    }

    /// The first read of what is there, if all of the statements read what the test has seen.
    fn get(&self, at: &Seen, body: &[Stmt]) -> Option<Expr> {
        // A function that runs later can find something else there.
        if crate::touches::in_later(body, &|e| at.reads(e)) {
            return None;
        }
        if let Seen::Key(at) = at
            && !self.full(&at.0)
        {
            return None;
        }
        let last = body.iter().rposition(|s| at.reads_in(std::slice::from_ref(s)) > 0)?;
        let mut get = None;
        walk(
            &body[..=last],
            &mut |e| {
                if get.is_none() && at.reads(e) {
                    get = Some(e.clone());
                }
            },
            &mut |_| {},
        );
        let get = get?;
        let parts = |s: &Stmt| -> Vec<Stmt> {
            let part = |e: &Expr| Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) };
            match &s.kind {
                // What it does itself comes after its operands.
                StmtKind::Expr(Expr { kind: ExprKind::Op(_, args), .. }) => args.iter().map(part).collect(),
                StmtKind::If { c, t, e } if at.reads_in(t) + at.reads_in(e) == 0 => vec![part(c)],
                _ => vec![s.clone()],
            }
        };
        let mut before = body[..last].to_vec();
        before.extend(parts(&body[last]));
        let mut locals = HashSet::new();
        walk_expr(
            &get,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind {
                    locals.insert(n.clone());
                }
            },
            &mut |_| {},
        );
        (!self.touches.changes(self.p, &before, &get) && !locals.iter().any(|n| assigns(&before, n)))
            .then_some(get)
    }

    /// `if (map.containsKey(k)) { .. map.get(k) .. } else { .. }`, `if (map.get(k) == null) { return; }
    /// .. map.get(k) ..`, and the same with more tests after the first.
    fn known(&mut self, body: &mut Vec<Stmt>, at: usize) -> bool {
        let StmtKind::If { c, t, e } = &body[at].kind else { return false };
        let (test, chain) = first_test(c);
        let Some((seen, there)) = Seen::of(test) else { return false };
        if chain == Some(!there) {
            return false;
        }
        // Where the value is there.
        let after = !there && e.is_empty() && diverges(t);
        let mut within = if there { t.clone() } else { e.clone() };
        if after {
            within = body[at + 1..].to_vec();
        }
        let mut all = Vec::new();
        if chain.is_some() {
            all.push(Stmt { line: c.line, kind: StmtKind::Expr(c.clone()) });
        }
        let own = usize::from(matches!(seen, Seen::Value(_)));
        let more = if chain.is_some() { seen.reads_in(&all) - own } else { 0 };
        all.extend(within.iter().cloned());
        if more + seen.reads_in(&within) == 0 {
            return false;
        }
        let Some(get) = self.get(&seen, &all) else { return false };
        let (name, numbers) = self.name_for(&seen, &get, &mut within);
        let x = Expr { id: 0, ty: get.ty.clone(), line: get.line, kind: ExprKind::Local(name.clone()) };
        let null = Expr { id: 0, ty: Type::Null, line: get.line, kind: ExprKind::Null };
        let op = if there { BinOp::Ne } else { BinOp::Eq };
        let kind = ExprKind::Binary { op, l: Box::new(x.clone()), r: Box::new(null) };
        let now = Expr { id: 0, ty: Type::Bool, line: test.line, kind };
        let mut c = c.clone();
        *first_test_mut(&mut c) = now;
        let mut name_it = |e: &mut Expr| {
            if seen.reads(e) {
                *e = Expr { ty: e.ty.clone(), line: e.line, ..x.clone() };
            } else if let Some(ty) = &numbers
                && is_local(e, &name)
                && e.id != 0
            {
                // The number itself is what is in the box.
                let held = Expr { id: 0, ty: x.ty.clone(), line: e.line, kind: e.kind.clone() };
                *e = Expr { ty: ty.clone(), kind: ExprKind::Cast(Box::new(held)), ..*e };
            }
        };
        rewrite(&mut c, &mut name_it);
        rewrite_stmts(&mut within, &mut name_it);
        let (t, e) = match (there, after) {
            (true, _) => (within, e.clone()),
            (false, false) => (t.clone(), within),
            (false, true) => {
                let t = t.clone();
                body.truncate(at + 1);
                body.extend(within);
                (t, Vec::new())
            }
        };
        body[at].kind = StmtKind::If { c, t, e };
        let kind = StmtKind::Let { name, ty: get.ty.clone(), init: Some(anew(&get)) };
        body.insert(at, Stmt { line: get.line, kind });
        true
    }

    /// The name that the statements give to what they read first, or a new one; and the type of the
    /// number, if the name stood for what is in the box.
    fn name_for(&mut self, seen: &Seen, get: &Expr, body: &mut Vec<Stmt>) -> (String, Option<Type>) {
        if let Some(Stmt { kind: StmtKind::Let { name, ty, init: Some(e) }, .. }) = body.first()
            && !assigns(body, name)
        {
            let numbers = ty.is_prim() && !get.ty.is_prim();
            if seen.reads(if numbers { unboxed(e) } else { e }) {
                let found = (name.clone(), numbers.then(|| ty.clone()));
                body.remove(0);
                return found;
            }
        }
        (self.new_name(), None)
    }

    fn new_name(&mut self) -> String {
        let name = std::iter::once("found".to_string())
            .chain((2..).map(|n| format!("found#{n}")))
            .find(|n| !self.names.contains(n))
            .expect("there is one");
        self.names.insert(name.clone());
        name
    }
}

/// What a test says to be there: the entry of a key, or what an operation gives.
enum Seen {
    Key(Box<(Expr, Expr)>),
    Value(Box<Expr>),
}

impl Seen {
    /// What the test asks for, and whether it is there where the test holds.
    fn of(test: &Expr) -> Option<(Seen, bool)> {
        if let Some((at, there)) = asked(test) {
            return Some((Seen::Key(Box::new((at.0.clone(), at.1.clone()))), there));
        }
        let ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } = &test.kind else { return None };
        let value = if matches!(r.kind, ExprKind::Null) { l } else { r };
        let null = matches!(r.kind, ExprKind::Null) || matches!(l.kind, ExprKind::Null);
        let looks = entry("map.get", value).is_some() || entry("match.maybe", value).is_some();
        (null && looks).then(|| (Seen::Value(value.clone()), *op == BinOp::Ne))
    }

    fn reads(&self, e: &Expr) -> bool {
        match self {
            Seen::Key(at) => entry("map.get", e).is_some_and(|x| same(x, (&at.0, &at.1))),
            Seen::Value(value) => ["map.get", "match.maybe"]
                .into_iter()
                .any(|op| entry(op, e).is_some_and(|x| entry(op, value).is_some_and(|y| same(x, y)))),
        }
    }

    fn reads_in(&self, body: &[Stmt]) -> usize {
        let mut found = 0;
        walk(body, &mut |e| found += usize::from(self.reads(e)), &mut |_| {});
        found
    }
}

/// The test that is made first, and whether all the others have to hold as well, or one is enough.
fn first_test(c: &Expr) -> (&Expr, Option<bool>) {
    let ExprKind::Logic { and, .. } = &c.kind else { return (c, None) };
    let mut test = c;
    while let ExprKind::Logic { and: other, l, .. } = &test.kind
        && other == and
    {
        test = l;
    }
    (test, Some(*and))
}

fn first_test_mut(c: &mut Expr) -> &mut Expr {
    let ExprKind::Logic { and, .. } = c.kind else { return c };
    let mut test = c;
    while matches!(&test.kind, ExprKind::Logic { and: other, .. } if *other == and) {
        let ExprKind::Logic { l, .. } = &mut test.kind else { unreachable!("tested") };
        test = l;
    }
    test
}

pub fn diverges(body: &[Stmt]) -> bool {
    matches!(
        body.last().map(|s| &s.kind),
        Some(StmtKind::Return(_) | StmtKind::Throw(_) | StmtKind::Break(_) | StmtKind::Continue(_))
    )
}

fn names_it(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= is_local(e, name), &mut |_| {});
    found
}
