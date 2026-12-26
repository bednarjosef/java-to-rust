//! A value that a map works out where it has none yet, by a function that needs more than the map:
//! it fails, changes the program's objects, or asks the object that has the map. It cannot run
//! while the map waits for what it gives, so it runs ahead of the statement:
//!
//! ```text
//! if !self.known.contains_key(text) {
//!     let parsed = self.parse(text)?;
//!     self.known.insert(text, parsed);
//! }
//! ```

use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::touches::Touches;
use hashbrown::HashSet;
use std::collections::BTreeSet;

mod merges;
mod placed;
mod streams;
mod worked;

struct Ahead<'a> {
    p: &'a Closed,
    touches: Touches,
    /// The methods that fail or change something, other than an object that they make.
    busy: HashSet<MethodKey>,
    /// The methods that fail in a way that the program catches somewhere.
    failing: HashSet<MethodKey>,
    catches: BTreeSet<String>,
}

pub fn improve(p: &mut Closed) {
    let asks = |e: &Expr| {
        matches!(&e.kind, ExprKind::Op(name, _)
            if name == "array.copy" || name == "map.compute_if_absent" || name == "map.compute" || name == "map.merge" || name == "for_each" || name == "array.stream" || name.starts_with("stream"))
    };
    let mut some = Vec::new();
    for (k, m) in &p.methods {
        let mut found = false;
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| found |= asks(e), &mut |_| {});
        if found {
            some.push(k.clone());
        }
    }
    if some.is_empty() {
        return;
    }
    let mut bodies: Vec<Option<Vec<Stmt>>> = some.iter().map(|k| p.methods[k].body.clone()).collect();
    let mut numbers = Numbers::take(p);
    let mut catches = BTreeSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches: all, .. } = &s.kind {
                catches.extend(all.iter().flat_map(|c| c.classes.iter().cloned()));
            }
        });
    }
    let touches = Touches::find(p);
    let mut ahead = Ahead { p, busy: HashSet::new(), touches, failing: HashSet::new(), catches };
    ahead.busy = calling(p, |k, m| {
        let mut throws = false;
        let body = m.body.as_deref().unwrap_or_default();
        walk(body, &mut |_| {}, &mut |s| throws |= matches!(s.kind, StmtKind::Throw(_)));
        let acts = || ahead.touches.runs_given(k) || ahead.touches.of(k).is_some_and(|d| d.acts());
        throws || m.kind != MethodKind::Ctor && acts()
    });
    ahead.failing = calling(p, |_, m| ahead.raises(m.body.as_deref().unwrap_or_default()));
    for body in bodies.iter_mut().flatten() {
        ahead.list(body, &mut numbers);
    }
    for (k, body) in some.iter().zip(bodies) {
        if let Some(m) = p.methods.get_mut(k) {
            m.body = body;
        }
    }
    numbers.give_back(p);
}

/// The methods that say so, and all that call them.
fn calling(p: &Closed, is_one: impl Fn(&MethodKey, &Method) -> bool) -> HashSet<MethodKey> {
    let mut out: HashSet<MethodKey> =
        p.methods.iter().filter(|(k, m)| is_one(k, m)).map(|(k, _)| k.clone()).collect();
    let calls: Vec<(&MethodKey, HashSet<MethodKey>)> = p
        .methods
        .iter()
        .map(|(k, m)| (k, crate::touches::direct_calls(p, m.body.as_deref().unwrap_or_default())))
        .collect();
    loop {
        let n = out.len();
        for (k, to) in &calls {
            if !out.contains(*k) && to.iter().any(|c| out.contains(c)) {
                out.insert((*k).clone());
            }
        }
        if out.len() == n {
            return out;
        }
    }
}

/// What a chain of fields starts at.
fn root(e: &Expr) -> &ExprKind {
    match &e.kind {
        ExprKind::Field { obj, .. } => root(obj),
        kind => kind,
    }
}

fn same_root(a: &Expr, b: &Expr) -> bool {
    match (root(a), root(b)) {
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
        _ => false,
    }
}

/// Whether it is a number, maybe one that is put into a box.
fn is_prim(e: &Expr) -> bool {
    e.ty.is_prim() || matches!(&e.kind, ExprKind::Cast(inner) if is_prim(inner))
}

/// Whether it is a local, a static or a field of one, and no more.
fn is_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Field { obj, .. } => is_place(obj),
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
        _ => false,
    }
}

impl Ahead<'_> {
    fn list(&self, body: &mut Vec<Stmt>, numbers: &mut Numbers) {
        let mut i = 0;
        while i < body.len() {
            match &mut body[i].kind {
                StmtKind::If { t, e, .. } => {
                    self.list(t, numbers);
                    self.list(e, numbers);
                }
                StmtKind::Loop { body, .. }
                | StmtKind::Each { body, .. }
                | StmtKind::Block(body)
                | StmtKind::Labeled { body, .. } => self.list(body, numbers),
                StmtKind::Try { body, catches, last, .. } => {
                    self.list(body, numbers);
                    catches.iter_mut().for_each(|c| self.list(&mut c.body, numbers));
                    self.list(last, numbers);
                }
                _ => {}
            }
            inner_bodies(&mut body[i], &mut |b| self.list(b, numbers));
            let places = self.placed(&mut body[i], numbers);
            let n = places.len();
            body.splice(i..i, places);
            i += n;
            if let Some(merged) = self.merged(&body[i], numbers) {
                let n = merged.len();
                body.splice(i..=i, merged);
                i += n;
                continue;
            }
            while let Some(id) = self.first(&body[i]) {
                let (before, whole) = self.taken(&mut body[i], id, numbers);
                let n = before.len();
                if n == 0 {
                    break;
                }
                body.splice(if whole { i..i + 1 } else { i..i }, before);
                i += n;
                if whole {
                    i -= 1;
                    break;
                }
            }
            i += 1;
        }
    }

    /// The first such value in the statement, if nothing that is worked out before it can tell that
    /// it comes first.
    fn first(&self, s: &Stmt) -> Option<ExprId> {
        let own = match &s.kind {
            StmtKind::Let { init: Some(e), .. }
            | StmtKind::Expr(e)
            | StmtKind::Return(Some(e))
            | StmtKind::Throw(e)
            | StmtKind::Yield(e)
            | StmtKind::If { c: e, .. }
            | StmtKind::Each { over: e, .. } => e,
            _ => return None,
        };
        let mut before = Vec::new();
        let found = self.seek(own, &mut before)?;
        before.iter().all(|b| !self.touches.ordered(self.p, b, found)).then_some(found.id)
    }

    fn seek<'e>(&self, e: &'e Expr, before: &mut Vec<&'e Expr>) -> Option<&'e Expr> {
        if self.wants_loop(e)
            && let Some(over) = streams::source(e)
            && self.seek(over, &mut Vec::new()).is_none()
        {
            return Some(e);
        }
        let parts: Vec<&Expr> = match &e.kind {
            ExprKind::Lambda { .. } => Vec::new(),
            ExprKind::Logic { l, .. } => vec![l],
            ExprKind::Cond { c, .. } => vec![c],
            ExprKind::Match { subject, .. } => vec![subject],
            _ => {
                let mut parts = Vec::new();
                children(e, &mut |x| parts.push(x), &mut |_| {});
                parts
            }
        };
        for x in parts {
            if let Some(found) = self.seek(x, before) {
                return Some(found);
            }
            before.push(x);
        }
        if self.wants(e) || self.wants_loop(e) {
            // Its own parts are worked out with it.
            before.retain(|b| !within(e, b));
            return Some(e);
        }
        None
    }

    /// Whether the value is one that a map cannot wait for.
    fn wants(&self, e: &Expr) -> bool {
        let ExprKind::Op(name, args) = &e.kind else { return false };
        let [map, key, made] = &args[..] else { return false };
        let ExprKind::Lambda { params, body, method: None } = &made.kind else { return false };
        let count = match name.as_str() {
            "map.compute_if_absent" => 1,
            // Anything but a number could stand for nothing, which takes the key away.
            "map.compute" if worked::returns(body) && worked::gives(body, &is_prim) => 2,
            _ => return false,
        };
        let (mut throws, mut needs) = (false, false);
        walk(
            body,
            &mut |x| match &x.kind {
                ExprKind::Call { recv, .. } => {
                    needs |= recv.as_deref().is_some_and(|r| same_root(r, map)) || self.is_busy(x);
                }
                ExprKind::New { .. } => needs |= self.is_busy(x),
                _ => {}
            },
            &mut |s| throws |= matches!(s.kind, StmtKind::Throw(_)),
        );
        (needs || throws)
            && worked::gives(body, &|e| !matches!(e.kind, ExprKind::Null))
            && params.len() == count
            && is_place(map)
            && !key.ty.vague()
    }

    /// Whether the statements raise something that the program catches somewhere.
    fn raises(&self, body: &[Stmt]) -> bool {
        let seen = |class: &str| crate::failures::observes(self.p, class, &self.catches);
        let (mut throws, mut fails) = (false, false);
        walk(
            body,
            &mut |e| {
                if let ExprKind::Op(name, _) = &e.kind
                    && let Some(kind) = crate::failures::raised_by(name)
                {
                    fails |= self.p.failures.get(kind).is_some_and(|c| seen(c));
                }
            },
            &mut |s| {
                if let StmtKind::Throw(Expr { ty: Type::Class(c, _), .. }) = &s.kind {
                    throws |= seen(c);
                }
            },
        );
        throws || fails
    }

    /// The same, with what they call.
    fn fails(&self, body: &[Stmt]) -> bool {
        self.raises(body)
            || crate::touches::direct_calls(self.p, body).iter().any(|k| self.failing.contains(k))
    }

    fn is_busy(&self, call: &Expr) -> bool {
        let of = [Stmt { line: call.line, kind: StmtKind::Expr(call.clone()) }];
        crate::touches::direct_calls(self.p, &of).iter().any(|k| self.busy.contains(k))
    }

    /// The statements that make the value, or see to it that the map has it, and whether they are all that the
    /// statement was. What is left of it asks the map.
    fn taken(&self, s: &mut Stmt, id: ExprId, numbers: &mut Numbers) -> (Vec<Stmt>, bool) {
        let line = s.line;
        if let StmtKind::Let { name, ty, init: Some(e) } = &s.kind
            && e.id == id
            && *ty == e.ty
            && self.wants_loop(e)
            && let Some((mut before, Some(Expr { kind: ExprKind::Local(out), .. }))) = self.looped(e, numbers)
        {
            // What is made has a name of its own.
            rename(&mut before, &out, name);
            return (before, true);
        }
        let whole = matches!(&s.kind, StmtKind::Expr(e) if e.id == id);
        let mut out = Vec::new();
        own_exprs(s, &mut |e| {
            rewrite(e, &mut |e| {
                if e.id != id || !out.is_empty() {
                    return;
                }
                if self.wants_loop(e) {
                    if let Some((before, value)) = self.looped(e, numbers) {
                        out = before;
                        value.into_iter().for_each(|v| *e = v);
                    }
                    return;
                }
                let ExprKind::Op(op, args) = &mut e.kind else { return };
                let always = op == "map.compute";
                let Some(Expr { kind: ExprKind::Lambda { params, mut body, .. }, .. }) = args.pop() else {
                    return;
                };
                let mut key = args.pop().expect("a key");
                let map = args.pop().expect("a map");
                let name = params[0].name.clone();
                if !matches!(key.kind, ExprKind::Local(_) | ExprKind::Str(_) | ExprKind::Int(_)) {
                    let fresh = numbers.name(&name);
                    let ty = key.ty.clone();
                    let local =
                        Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(fresh.clone()) };
                    let init = Some(std::mem::replace(&mut key, local));
                    out.push(Stmt { line, kind: StmtKind::Let { name: fresh, ty, init } });
                }
                let again = |e: &Expr, numbers: &mut Numbers| {
                    let mut e = e.clone();
                    numbers.renew(&mut e);
                    e
                };
                rewrite_stmts(&mut body, &mut |x| {
                    if matches!(&x.kind, ExprKind::Local(n) if *n == name) {
                        *x = Expr { ty: x.ty.clone(), ..again(&key, numbers) };
                    }
                });
                if let Some(old) = params.get(1) {
                    let ty = old.ty.clone();
                    let args = vec![again(&map, numbers), again(&key, numbers)];
                    let get = ExprKind::Op("map.get".into(), args);
                    let init = Some(Expr { id: numbers.id(), ty: ty.clone(), line, kind: get });
                    out.push(Stmt { line, kind: StmtKind::Let { name: old.name.clone(), ty, init } });
                }
                let made = worked::value(&mut body, &e.ty, numbers);
                if always {
                    let Some(made) = made else { return };
                    let name = numbers.name("value");
                    let local = |numbers: &mut Numbers| Expr {
                        id: numbers.id(),
                        ty: e.ty.clone(),
                        line,
                        kind: ExprKind::Local(name.clone()),
                    };
                    out.append(&mut body);
                    let init = StmtKind::Let { name: name.clone(), ty: e.ty.clone(), init: Some(made) };
                    out.push(Stmt { line, kind: init });
                    let args = vec![again(&map, numbers), again(&key, numbers), local(numbers)];
                    let kind = ExprKind::Op("map.put".into(), args);
                    let put = Expr { id: numbers.id(), ty: e.ty.clone(), line, kind };
                    out.push(Stmt { line, kind: StmtKind::Expr(put) });
                    *e = local(numbers);
                    return;
                }
                let mut op = |name: &str, ty: Type, more: Option<Expr>| {
                    let mut args = vec![again(&map, numbers), again(&key, numbers)];
                    args.extend(more);
                    Expr { id: numbers.id(), ty, line, kind: ExprKind::Op(name.into(), args) }
                };
                let has = op("map.has", Type::Bool, None);
                let put = made.map(|made| op("map.put", e.ty.clone(), Some(made)));
                let at = op("map.at", e.ty.clone(), None);
                let not = ExprKind::Unary { op: UnOp::Not, e: Box::new(has) };
                let c = Expr { id: numbers.id(), ty: Type::Bool, line, kind: not };
                body.extend(put.map(|put| Stmt { line, kind: StmtKind::Expr(put) }));
                out.push(Stmt { line, kind: StmtKind::If { c, t: body, e: Vec::new() } });
                *e = at;
            });
        });
        (out, whole)
    }
}

/// Gives the local that the statements declare another name.
fn rename(body: &mut Vec<Stmt>, from: &str, to: &str) {
    for s in body.iter_mut() {
        if let StmtKind::Let { name, .. } = &mut s.kind
            && name == from
        {
            *name = to.to_string();
        }
    }
    rewrite_stmts(body, &mut |e| match &mut e.kind {
        ExprKind::Local(n) if n == from => *n = to.to_string(),
        _ => {}
    });
}

fn within(e: &Expr, part: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= std::ptr::eq(x, part), &mut |_| {});
    found
}
