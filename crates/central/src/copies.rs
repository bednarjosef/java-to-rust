//! Places that get a copy of what they are given: they hold a list, or a text, and are given a set, or
//! what builds a text. The copy does as well where nothing changes the original until the place has been
//! read for the last time.

use crate::collections::hands_on;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use crate::touches::Touches;
use hashbrown::{HashMap, HashSet};

/// What the places hold, and what else they are given.
pub struct Of<'a> {
    pub place: fn(&Type) -> bool,
    pub other: fn(&Type) -> bool,
    /// Whether the operation only reads its operand at the place, and has done so when it is over.
    pub reads: fn(&str, usize) -> bool,
    /// The type of the copy of a value of the type, and the operation that makes it.
    pub copied: fn(&Type) -> (Type, &'static str),
    /// Whether what the places hold can change, so that a copy of it is another thing.
    pub changes: bool,
    /// Whether there may be no value.
    pub missing: &'a dyn Fn(&Expr) -> bool,
}

fn arguments(e: &Expr) -> &[Expr] {
    match &e.kind {
        ExprKind::Call { args, .. } | ExprKind::New { args, .. } => args,
        _ => &[],
    }
}

struct Walks<'a> {
    p: &'a Closed,
    of: &'a Of<'a>,
    touches: Touches,
    /// Where iterators are made that are only asked for what comes next.
    iterators: HashSet<ExprId>,
    /// The parameters that the methods go over and do nothing else with.
    params: HashSet<(MethodKey, usize)>,
    /// Those that they may also give back.
    back: HashSet<(MethodKey, usize)>,
    /// Those that they also put into a field that nothing else is done with.
    kept: HashSet<(MethodKey, usize)>,
}

/// Gives such places a copy of what else they get, in `out`, which has been `p` so far.
pub fn copied(p: &Closed, of: &Of, out: &mut Closed) {
    let touches = Touches::find(p);
    let (params, back, kept) = Default::default();
    let mut w = Walks { p, of, touches, iterators: iterators(p), params, back, kept };
    w.find_params();
    w.find_back();
    w.find_kept();
    let mut read: HashSet<ExprId> = HashSet::new();
    let mut named: HashSet<ExprId> = HashSet::new();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        w.read_at_once(body, &mut read);
        w.read_soon(body, &mut read, &mut named);
    }
    // Which of its arguments each call gives as copies, and which methods give copies.
    let mut given: HashMap<ExprId, Vec<usize>> = HashMap::new();
    let nowhere = Vec::new();
    let caught = crate::simplify::caught(p, "Null");
    let mut give = |e: &Expr, body: &[Stmt]| {
        let to = targets(p, e);
        for (i, a) in arguments(e).iter().enumerate() {
            let place = |k: &MethodKey| {
                let takes = p.methods.get(k).and_then(|m| m.params.get(i));
                takes.is_some_and(|q| (of.place)(&q.ty))
            };
            if to.is_empty() || !to.iter().all(place) || !of.is_in(a) {
                continue;
            }
            // Copying one that is missing fails, and so does the method.
            let missing = parts(a).into_iter().any(of.missing);
            if missing && !to.iter().all(|k| w.needs(k, i, caught)) {
                continue;
            }
            let fits = |k: &MethodKey| {
                let at = (k.clone(), i);
                (w.params.contains(&at) || w.back.contains(&at) && read.contains(&e.id))
                    && (w.same_till_read(k, i, a) || w.is_apart(a, body))
                    || w.kept.contains(&at) && parts(a).into_iter().all(|a| w.stays(a, e.id, body))
            };
            if to.iter().all(fits) {
                given.entry(e.id).or_default().push(i);
                out.needed.extend(parts(a).into_iter().filter(|a| (of.missing)(a)).map(|a| a.id));
            }
        }
    };
    for m in p.methods.values() {
        let body = m.body.as_ref().unwrap_or(&nowhere);
        walk(body, &mut |e| give(e, body), &mut |_| {});
    }
    let seen_through = seen_through(p, &read);
    let mut gives: HashSet<MethodKey> = p
        .methods
        .iter()
        .filter(|(k, m)| {
            let mut others = false;
            let mut all = true;
            returned(m, &mut |e| {
                others |= of.is_in(e);
                all &= !parts(e).into_iter().any(of.missing);
            });
            (of.place)(&m.ret) && others && all && !seen_through.contains(*k)
        })
        .map(|(k, _)| k.clone())
        .collect();
    // Another method that the same call may run gives a copy too, and not what it has.
    let mut beside = Vec::new();
    crate::dissolve::each_expr(p, &mut |e| {
        let to = targets(p, e);
        if of.changes && to.len() > 1 && to.iter().any(|k| gives.contains(k)) {
            beside.extend(to.into_iter().filter(|k| !seen_through.contains(k)));
        }
    });
    beside.retain(|k| {
        let mut there = true;
        returned(&p.methods[k], &mut |e| there &= !parts(e).into_iter().any(of.missing));
        there
    });
    gives.extend(beside);
    let mut wrap = |e: &mut Expr| {
        if let Some(at) = given.get(&e.id)
            && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut e.kind
        {
            at.iter().for_each(|i| of.copy(&mut args[*i]));
        }
    };
    for (k, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut wrap);
        if gives.contains(k) {
            body.iter_mut().for_each(|s| of.copy_returned(s));
        }
        crate::unrelated::every(body, &mut |s| {
            if let StmtKind::Let { init: Some(e), .. } = &mut s.kind
                && named.contains(&e.id)
            {
                of.copy(e);
            }
        });
    }
}

/// Where iterators are made that a local has, and that are only asked for what comes next.
fn iterators(p: &Closed) -> HashSet<ExprId> {
    let mut out = HashSet::new();
    for body in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let mut made: HashMap<&str, ExprId> = HashMap::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
                && matches!(&e.kind, ExprKind::Op(op, _) if op == "iter")
            {
                made.insert(name, e.id);
            }
        });
        if made.is_empty() {
            continue;
        }
        let mut uses: HashMap<&str, usize> = HashMap::new();
        let mut asked: HashMap<&str, usize> = HashMap::new();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Local(n) => *uses.entry(n).or_default() += 1,
                ExprKind::Op(op, args) if op == "iter.next" || op == "iter.has_next" => {
                    if let ExprKind::Local(n) = &args[0].kind {
                        *asked.entry(n).or_default() += 1;
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        out.extend(made.into_iter().filter(|(n, _)| uses.get(n) == asked.get(n)).map(|(_, id)| id));
    }
    out
}

/// The methods whose value something else is done with than to go over it, there or where a method
/// that gives it on is called.
fn seen_through(p: &Closed, read: &HashSet<ExprId>) -> HashSet<MethodKey> {
    let mut on: HashMap<ExprId, &MethodKey> = HashMap::new();
    let mut given: HashMap<&MethodKey, Vec<MethodKey>> = HashMap::new();
    for (k, m) in &p.methods {
        returned(m, &mut |e| {
            for call in parts(e).into_iter().filter(|e| matches!(e.kind, ExprKind::Call { .. })) {
                on.insert(call.id, k);
                given.entry(k).or_default().extend(targets(p, call));
            }
        });
    }
    let mut open = Vec::new();
    crate::dissolve::each_expr(p, &mut |e| {
        if !read.contains(&e.id) && !on.contains_key(&e.id) {
            open.extend(targets(p, e));
        }
    });
    let mut out = HashSet::new();
    while let Some(k) = open.pop() {
        if !out.contains(&k) {
            open.extend(given.get(&k).into_iter().flatten().cloned());
            out.insert(k);
        }
    }
    out
}

/// The values that `e` is one of, but for `null`.
fn parts(e: &Expr) -> Vec<&Expr> {
    match &e.kind {
        ExprKind::Cond { t, e, .. } => [parts(t), parts(e)].concat(),
        ExprKind::Null => Vec::new(),
        _ => vec![e],
    }
}

/// What the method gives, but for what functions in it give.
pub fn returned(m: &Method, f: &mut dyn FnMut(&Expr)) {
    fn stmt(s: &Stmt, f: &mut dyn FnMut(&Expr)) {
        if let StmtKind::Return(Some(e)) = &s.kind {
            f(e);
        }
        let mut inner = Vec::new();
        stmt_children(s, &mut |_| {}, &mut |s| inner.push(s));
        inner.into_iter().for_each(|s| stmt(s, f));
    }
    m.body.iter().flatten().for_each(|s| stmt(s, f));
}

impl Of<'_> {
    /// Whether the value is of the other kind, or one of those that it is between is.
    fn is_in(&self, e: &Expr) -> bool {
        parts(e).into_iter().any(|e| (self.other)(&e.ty))
    }

    fn copy(&self, e: &mut Expr) {
        if let ExprKind::Cond { t, e: other, .. } = &mut e.kind {
            self.copy(t);
            self.copy(other);
        } else if (self.other)(&e.ty) {
            self.copy_of(e);
        }
    }

    fn copy_of(&self, e: &mut Expr) {
        let ((ty, op), line) = ((self.copied)(&e.ty), e.line);
        let from = std::mem::replace(e, Expr { id: 0, ty, line, kind: ExprKind::Null });
        e.kind = ExprKind::Op(op.into(), vec![from]);
    }

    /// Everything that the method gives is its own, as the copies are.
    fn copy_returned(&self, s: &mut Stmt) {
        if let StmtKind::Return(Some(e)) = &mut s.kind {
            self.copy(e);
            if self.changes && matches!(e.kind, ExprKind::Field { .. } | ExprKind::Static { .. }) {
                self.copy_of(e);
            }
        }
        own_bodies(s, &mut |body| body.iter_mut().for_each(|s| self.copy_returned(s)));
    }
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

impl Walks<'_> {
    /// The parameters that nothing is done with but to go over them, there or in what is called.
    fn find_params(&mut self) {
        for (k, m) in self.p.methods.iter().filter(|(_, m)| m.body.is_some()) {
            let places = m.params.iter().enumerate().filter(|(_, x)| (self.of.place)(&x.ty));
            self.params.extend(places.map(|(i, _)| (k.clone(), i)));
        }
        loop {
            let bad: Vec<(MethodKey, usize)> = self
                .params
                .iter()
                .filter(|(k, i)| {
                    let m = &self.p.methods[k];
                    let lazy = matches!(m.ret, Type::Stream(_) | Type::Iter(_));
                    lazy || !self.only_walked(m.body.as_deref().unwrap_or_default(), &m.params[*i].name)
                })
                .cloned()
                .collect();
            if bad.is_empty() {
                return;
            }
            bad.iter().for_each(|b| _ = self.params.remove(b));
        }
    }

    /// The parameters that a method goes over, or gives to who called it.
    fn find_back(&mut self) {
        for (k, m) in self.p.methods.iter().filter(|(_, m)| m.body.is_some() && (self.of.place)(&m.ret)) {
            for (i, x) in m.params.iter().enumerate().filter(|(_, x)| (self.of.place)(&x.ty)) {
                let mut given = 0;
                returned(m, &mut |e| {
                    given += parts(e).into_iter().filter(|e| is_local(e, &x.name)).count();
                });
                let other = self.uses_but_walks(m.body.as_deref().unwrap_or_default(), &x.name);
                if given > 0 && other == given {
                    self.back.insert((k.clone(), i));
                }
            }
        }
    }

    /// The parameters of constructors that are kept in a field, where all that is done with what is in
    /// the field is to go over it.
    fn find_kept(&mut self) {
        type Place = (String, String);
        let place = |e: &Expr| match &e.kind {
            ExprKind::Field { class, name, .. } => Some((class.clone(), name.clone())),
            _ => None,
        };
        let mut reads: HashMap<Place, usize> = HashMap::new();
        let mut walked: HashMap<Place, usize> = HashMap::new();
        for body in self.p.methods.values().filter_map(|m| m.body.as_deref()) {
            let mut at_once = HashSet::new();
            self.read_at_once(body, &mut at_once);
            walk(
                body,
                &mut |e| {
                    if let Some(at) = place(e).filter(|_| (self.of.place)(&e.ty)) {
                        *walked.entry(at.clone()).or_default() += usize::from(at_once.contains(&e.id));
                        *reads.entry(at).or_default() += 1;
                    }
                },
                &mut |_| {},
            );
        }
        let mut kept = HashSet::new();
        for (k, m) in self.p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
            for (i, x) in m.params.iter().enumerate().filter(|(_, x)| (self.of.place)(&x.ty)) {
                let body = m.body.as_deref().unwrap_or_default();
                let put = body.iter().filter_map(|s| match &s.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
                        place(target).filter(|_| matches!(&value.kind, ExprKind::Local(n) if *n == x.name))
                    }
                    _ => None,
                });
                let put: Vec<Place> = put.collect();
                let [at] = &put[..] else { continue };
                // The constructor's assignment is the one use of the field that does not go over it.
                let only = reads.get(at).copied().unwrap_or(0) == walked.get(at).copied().unwrap_or(0) + 1;
                if only && self.uses_but_walks(body, &x.name) == 1 {
                    kept.insert((k.clone(), i));
                }
            }
        }
        self.kept = kept;
    }

    /// Whether nothing changes what is `given` from the expression `at` of the method on.
    fn stays(&self, given: &Expr, at: ExprId, body: &[Stmt]) -> bool {
        let ExprKind::Local(name) = &given.kind else { return !hands_on(given) };
        let has = |s: &Stmt| {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= e.id == at, &mut |_| {});
            found
        };
        let made = body.iter().position(|s| {
            matches!(&s.kind, StmtKind::Let { name: n, init: Some(init), .. } if n == name && !hands_on(init))
        });
        let Some(made) = made else {
            return body
                .iter()
                .filter(|s| has(s))
                .any(|s| crate::grown::blocks(s).into_iter().any(|body| self.stays(given, at, body)));
        };
        let from = body.iter().position(has).filter(|from| *from > made);
        from.is_some_and(|from| {
            let mut handed = 0;
            walk(
                &body[from..],
                &mut |e| {
                    let to = targets(self.p, e);
                    let keeps = |i| !to.is_empty() && to.iter().all(|k| self.kept.contains(&(k.clone(), i)));
                    let args = arguments(e).iter().enumerate();
                    handed += args.filter(|(i, a)| is_local(a, name) && keeps(*i)).count();
                },
                &mut |_| {},
            );
            !crate::specialize::assigns(body, name) && self.uses_but_walks(&body[from..], name) == handed
        })
    }

    /// Whether the call, or the operation, goes over its operand `i` and nothing else.
    fn walks(&self, e: &Expr, i: usize) -> bool {
        if let ExprKind::Op(op, _) = &e.kind {
            return (self.of.reads)(op, i) || self.iterators.contains(&e.id);
        }
        let to = targets(self.p, e);
        !to.is_empty() && to.iter().all(|k| self.params.contains(&(k.clone(), i)))
    }

    /// The operands that `e` goes over.
    fn walked<'b>(&self, e: &'b Expr) -> Vec<&'b Expr> {
        let of = match &e.kind {
            ExprKind::Op(_, args) => args,
            // What is in it is written there.
            ExprKind::Concat(parts) => return parts.iter().collect(),
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                return vec![l];
            }
            _ => arguments(e),
        };
        of.iter().enumerate().filter(|(i, _)| self.walks(e, *i)).map(|(_, a)| a).collect()
    }

    fn only_walked(&self, body: &[Stmt], name: &str) -> bool {
        self.uses_but_walks(body, name) == 0
    }

    /// How often the local is used for something else than to go over it.
    fn uses_but_walks(&self, body: &[Stmt], name: &str) -> usize {
        let is = |e: &Expr| is_local(e, name);
        let (mut all, mut walked, mut kept) = (0, 0, false);
        let read = std::cell::Cell::new(0);
        walk(
            body,
            &mut |e| {
                all += usize::from(is(e));
                read.set(read.get() + self.walked(e).into_iter().filter(|a| is(a)).count());
                if let ExprKind::Lambda { body, .. } = &e.kind {
                    kept |= crate::still::mentions(body, name);
                }
            },
            &mut |s| walked += usize::from(matches!(&s.kind, StmtKind::Each { over, .. } if is(over))),
        );
        if kept { usize::MAX } else { all - walked - read.get() }
    }

    /// Whether the method fails without the argument, and before it does anything else if that failure
    /// is `caught`.
    fn needs(&self, k: &MethodKey, i: usize, caught: bool) -> bool {
        let m = &self.p.methods[k];
        let name = &m.params[i].name;
        let Some((first, rest)) = m.body.as_deref().and_then(<[Stmt]>::split_first) else { return false };
        match &first.kind {
            StmtKind::Each { over, .. } if is_local(over, name) => true,
            StmtKind::Let { init, .. } if !caught && init.as_ref().is_none_or(crate::infer::pure) => {
                matches!(rest.first(), Some(Stmt { kind: StmtKind::Each { over, .. }, .. }) if is_local(over, name))
            }
            _ => false,
        }
    }

    /// Whether the value is a local's that the method has made for itself: what it is given to goes over
    /// it, and nobody else can change it meanwhile.
    fn is_apart(&self, given: &Expr, body: &[Stmt]) -> bool {
        let ExprKind::Local(name) = &given.kind else { return false };
        let is = |e: &Expr| is_local(e, name);
        let (mut made, mut own, mut kept) = (0, true, false);
        let (mut all, mut fine) = (0, 0);
        let (walked, inner) = (std::cell::Cell::new(0), std::cell::Cell::new(false));
        walk(
            body,
            &mut |e| {
                all += usize::from(is(e));
                walked.set(walked.get() + self.walked(e).into_iter().filter(|a| is(a)).count());
                match &e.kind {
                    ExprKind::Op(op, args) if args.first().is_some_and(is) && !(self.of.reads)(op, 0) => {
                        let itself = matches!(e.ty, Type::Iter(_) | Type::Stream(_)) || e.ty == args[0].ty;
                        fine += usize::from(!itself);
                    }
                    ExprKind::Assign { target, value } if is(target) => {
                        fine += 1;
                        own &= !hands_on(value);
                    }
                    ExprKind::Lambda { body, .. } => kept |= crate::still::mentions(body, name),
                    _ => {}
                }
            },
            &mut |s| match &s.kind {
                StmtKind::Each { over, .. } if is(over) => walked.set(walked.get() + 1),
                StmtKind::Let { name: n, init, .. } if n == name => {
                    made += 1;
                    inner.set(inner.get() || init.as_ref().is_some_and(hands_on));
                }
                _ => {}
            },
        );
        made == 1 && own && !kept && !inner.get() && all == fine + walked.get()
    }

    /// Whether what the method goes over is what it was when the method was called.
    fn same_till_read(&self, k: &MethodKey, i: usize, given: &Expr) -> bool {
        let m = &self.p.methods[k];
        let body = m.body.as_deref().unwrap_or_default();
        let name = &m.params[i].name;
        let mentions = |s: &Stmt| crate::still::mentions(std::slice::from_ref(s), name);
        // From where it is read for the only time, what changes the collection ends the program.
        let once = body.iter().filter(|s| mentions(s)).count() == 1;
        let first = body.iter().position(mentions).unwrap_or(0);
        let simple = |s: &Stmt| match &s.kind {
            StmtKind::Each { over, body, .. } => {
                matches!(over.kind, ExprKind::Local(_)) && !crate::still::mentions(body, name)
            }
            StmtKind::Let { .. } | StmtKind::Expr(_) | StmtKind::Return(_) => true,
            _ => false,
        };
        let before = if once && body.get(first).is_some_and(simple) { &body[..first] } else { body };
        !self.changed(given, before)
    }

    /// Whether the statements read what the call has given, and it is the same all along.
    fn read_from(&self, call: &Expr, name: &str, rest: &[Stmt]) -> bool {
        let used = crate::still::used(rest, name);
        let same = |given: &Expr| !hands_on(given) || !self.changed(given, used);
        !crate::specialize::assigns(rest, name)
            && self.only_walked(rest, name)
            && targets(self.p, call).iter().all(|k| {
                let mut all = true;
                returned(&self.p.methods[k], &mut |e| all &= parts(e).into_iter().all(same));
                all
            })
    }

    /// The same for a value that is no call.
    fn stays_the_same(&self, given: &Expr, name: &str, rest: &[Stmt]) -> bool {
        let used = crate::still::used(rest, name);
        let same = |e: &Expr| !(self.of.missing)(e) && (!hands_on(e) || !self.changed(e, used));
        !crate::specialize::assigns(rest, name)
            && self.only_walked(rest, name)
            && parts(given).into_iter().all(same)
    }

    /// Whether the statements may change what is in the value.
    fn changed(&self, given: &Expr, body: &[Stmt]) -> bool {
        let mut local = false;
        walk_expr(
            given,
            &mut |e| local |= matches!(e.kind, ExprKind::Local(_)) && !e.ty.is_prim(),
            &mut |_| {},
        );
        if local {
            return self.touches.changes_like(self.p, body, &given.ty);
        }
        let kind = ExprKind::Op("len".into(), vec![given.clone()]);
        self.touches.changes(self.p, body, &Expr { id: 0, ty: Type::I32, line: given.line, kind })
    }

    /// The calls whose value has a name that the statements after it go over.
    /// And the values that have a name in the same way, and are not of the kind that it is for.
    fn read_soon(&self, body: &[Stmt], calls: &mut HashSet<ExprId>, named: &mut HashSet<ExprId>) {
        for (i, s) in body.iter().enumerate() {
            if let StmtKind::Let { name, ty, init: Some(e) } = &s.kind {
                let rest = &body[i + 1..];
                if matches!(e.kind, ExprKind::Call { .. }) && self.read_from(e, name, rest) {
                    calls.insert(e.id);
                }
                if (self.of.place)(ty) && self.of.is_in(e) && self.stays_the_same(e, name, rest) {
                    named.insert(e.id);
                }
            }
            crate::grown::blocks(s).into_iter().for_each(|body| self.read_soon(body, calls, named));
        }
    }

    /// The calls whose value is gone over right where it is given, or that nothing is done with.
    fn read_at_once(&self, body: &[Stmt], out: &mut HashSet<ExprId>) {
        let read = std::cell::RefCell::new(out);
        walk(body, &mut |e| read.borrow_mut().extend(self.walked(e).into_iter().map(|a| a.id)), &mut |s| {
            if let StmtKind::Each { over: e, .. } | StmtKind::Expr(e) = &s.kind {
                read.borrow_mut().insert(e.id);
            }
        });
    }
}
