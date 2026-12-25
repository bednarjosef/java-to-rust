//! Numbers where -1 says that there is none, as positions that may be missing.
//!
//! A search gives the position of what it found, or -1. Where a number is only ever one of these,
//! and the program asks which before it works with it, it becomes an optional number: its type says
//! what the test said, and nothing below zero is left.

use crate::infer::pure;
use crate::ir::*;
use crate::positions::{self, Numbers, Positions};
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// Where a number stays.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    Local(MethodKey, String),
    Return(MethodKey),
    Field(String, String),
}

/// What gives the position of what it finds, or -1; and the same as an optional position.
const FINDS: [(&str, &str); 6] = [
    ("str.index_of", "str.find"),
    ("str.last_index_of", "str.rfind"),
    ("str.index_of_from", "str.find_from"),
    ("str.last_index_of_from", "str.rfind_from"),
    ("list.index_of", "list.position"),
    ("list.last_index_of", "list.rposition"),
];

/// The program with optional numbers, if it has any place for them. `known` says which numbers are
/// never negative.
pub fn improve(p: &Closed, known: impl FnOnce() -> Positions) -> Option<Closed> {
    let mut places = Flows::new(p).maybe();
    let mut asked = HashSet::new();
    let searches = p.methods.values().any(|m| {
        let mut found = false;
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| found |= matches!(&e.kind, ExprKind::Op(name, _) if finds(name).is_some()),
            &mut |_| {},
        );
        found
    });
    if places.is_empty() && !searches {
        return None;
    }
    let positions = known();
    let alone = alone(p);
    let caught = crate::tidy::caught(p);
    let ends = ["ArrayIndex", "Index", "TextIndex", "Null"].iter().all(|f| !caught.contains(f));
    loop {
        let mut out = p.clone();
        let mut w = Writer {
            p,
            places: &places,
            positions: &positions,
            alone: &alone,
            settled: settled(p),
            ends,
            method: MethodKey::default(),
            inner: false,
            known: HashSet::new(),
            bad: HashSet::new(),
            asked: &asked,
            demanded: HashSet::new(),
            next: p.exprs,
            needed: Vec::new(),
            changed: false,
        };
        for (k, m) in &mut out.methods {
            w.enter(k, m);
        }
        if !w.bad.is_empty() || !w.demanded.is_empty() {
            let (bad, demanded) = (std::mem::take(&mut w.bad), std::mem::take(&mut w.demanded));
            places.retain(|p| !bad.contains(p) && !demanded.contains(p));
            asked.extend(demanded);
            continue;
        }
        if !w.changed && places.is_empty() {
            return None;
        }
        let (next, needed) = (w.next, w.needed);
        for place in &places {
            if let Place::Field(class, name) = place
                && let Some(f) =
                    out.classes.get_mut(class).and_then(|c| c.fields.iter_mut().find(|f| f.name == *name))
            {
                f.ty = optional(&f.ty);
            }
        }
        out.exprs = next;
        out.needed.extend(needed);
        crate::simplify::simplify(&mut out);
        return Some(out);
    }
}

/// Whether the operation gives an optional position.
pub fn searches(op: &str) -> bool {
    FINDS.iter().any(|(_, name)| *name == op)
}

fn finds(op: &str) -> Option<&'static str> {
    FINDS.iter().find(|(name, _)| *name == op).map(|(_, to)| *to)
}

fn optional(t: &Type) -> Type {
    match t {
        Type::Boxed(_) => t.clone(),
        t => Type::Boxed(Box::new(t.clone())),
    }
}

fn whole(t: &Type) -> bool {
    matches!(t, Type::I32 | Type::I64)
}

/// The methods that no call can take for another: each name for one, with the method itself.
fn alone(p: &Closed) -> HashMap<MethodKey, MethodKey> {
    let groups = crate::passed::groups(p);
    let mut bodies: BTreeMap<&MethodKey, Vec<&MethodKey>> = BTreeMap::new();
    for (k, group) in &groups {
        if p.methods.contains_key(k) {
            bodies.entry(group).or_default().push(k);
        }
    }
    let one = |k: &MethodKey| {
        let [only] = bodies.get(groups.get(k)?)?[..] else { return None };
        (p.methods[only].body.is_some() && *only != p.entry && !crate::passed::known_name(&only.1))
            .then(|| only.clone())
    };
    groups.keys().filter_map(|k| Some((k.clone(), one(k)?))).collect()
}

/// The fields that only their own constructors write.
fn settled(p: &Closed) -> HashSet<(String, String)> {
    let mut out: HashSet<(String, String)> = p
        .classes
        .iter()
        .flat_map(|(c, class)| class.fields.iter().map(|f| (c.clone(), f.name.clone())))
        .collect();
    for (k, m) in &p.methods {
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Field { class, name, .. } = &target.kind
                && !(m.kind == MethodKind::Ctor && k.0 == *class)
            {
                out.remove(&(class.clone(), name.clone()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    out
}

/// What each place gets, in the program as it is.
struct Flows<'a> {
    p: &'a Closed,
    alone: HashMap<MethodKey, MethodKey>,
    values: HashMap<Place, Vec<(MethodKey, &'a Expr)>>,
    /// Places that get something that is not seen here.
    open: HashSet<Place>,
}

impl<'a> Flows<'a> {
    fn new(p: &'a Closed) -> Flows<'a> {
        let mut f = Flows { p, alone: alone(p), values: HashMap::new(), open: HashSet::new() };
        for (k, m) in &p.methods {
            f.stmts(k, m.body.as_deref().unwrap_or_default(), false);
        }
        let mut outside = |e: &Expr| {
            walk_expr(
                e,
                &mut |e| {
                    if let Some(k) = called(e).and_then(|k| f.alone.get(&k)) {
                        f.open.extend(
                            p.methods[k].params.iter().map(|x| Place::Local(k.clone(), x.name.clone())),
                        );
                        f.open.insert(Place::Return(k.clone()));
                    }
                },
                &mut |_| {},
            );
        };
        p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(&mut outside);
        p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args).for_each(&mut outside);
        for (name, c) in &p.classes {
            for k in &c.constants {
                let ctor = (name.clone(), k.ctor.clone());
                if let Some(m) = p.methods.get(&ctor) {
                    f.open.extend(m.params.iter().map(|x| Place::Local(ctor.clone(), x.name.clone())));
                }
            }
        }
        f
    }

    fn stmts(&mut self, k: &MethodKey, body: &'a [Stmt], inner: bool) {
        for s in body {
            self.stmt(k, s, inner);
        }
    }

    fn stmt(&mut self, k: &MethodKey, s: &'a Stmt, inner: bool) {
        match &s.kind {
            StmtKind::Let { name, ty, init } if whole(ty) => {
                let values = self.values.entry(Place::Local(k.clone(), name.clone())).or_default();
                values.extend(init.iter().map(|e| (k.clone(), e)));
            }
            StmtKind::Return(Some(e)) if !inner && whole(&self.p.methods[k].ret) => {
                self.values.entry(Place::Return(k.clone())).or_default().push((k.clone(), e));
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                self.given(k, &(c.clone(), ctor.clone()), args);
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(k, e, inner));
        stmts.into_iter().for_each(|s| self.stmt(k, s, inner));
    }

    fn expr(&mut self, k: &MethodKey, e: &'a Expr, inner: bool) {
        match &e.kind {
            ExprKind::Assign { target, value } if whole(&target.ty) => match place(k, target) {
                Some(p @ Place::Field(..)) => self.values.entry(p).or_default().push((k.clone(), value)),
                // One without a declaration here gets values that are not seen.
                Some(p) => _ = self.values.get_mut(&p).map(|v| v.push((k.clone(), value))),
                None => {}
            },
            ExprKind::Update { target, .. } => self.open.extend(place(k, target)),
            _ => {
                if let Some(to) = called(e)
                    && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &e.kind
                {
                    self.given(k, &to, args);
                }
            }
        }
        let inner = inner || matches!(e.kind, ExprKind::Lambda { .. });
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(k, e, inner));
        stmts.into_iter().for_each(|s| self.stmt(k, s, inner));
    }

    fn given(&mut self, k: &MethodKey, to: &MethodKey, args: &'a [Expr]) {
        let Some(to) = self.alone.get(to) else { return };
        for (a, p) in args.iter().zip(&self.p.methods[to].params) {
            if whole(&p.ty) {
                let place = Place::Local(to.clone(), p.name.clone());
                self.values.entry(place).or_default().push((k.clone(), a));
            }
        }
    }

    /// The places that -1 comes to, besides other numbers.
    fn maybe(&self) -> HashSet<Place> {
        let mut found: HashSet<Place> = HashSet::new();
        loop {
            let more: Vec<Place> = self
                .values
                .iter()
                .filter(|(p, _)| !found.contains(*p) && !self.open.contains(*p) && self.is_set(p))
                .filter(|(_, values)| values.iter().any(|(k, e)| self.can_miss(k, e, &found)))
                .map(|(p, _)| p.clone())
                .collect();
            if more.is_empty() {
                return self.counting(&found);
            }
            found.extend(more);
        }
    }

    /// Those of the places that hold more than some numbers that the program names, or that hand
    /// their number to one that does, or have it from there.
    fn counting(&self, places: &HashSet<Place>) -> HashSet<Place> {
        let mut out: HashSet<Place> = HashSet::new();
        loop {
            let before = out.len();
            for p in places {
                for (k, e) in &self.values[p] {
                    let from = self.source(k, e).filter(|p| places.contains(p));
                    let counts = match &from {
                        Some(from) => out.contains(from),
                        None => !constant(e),
                    };
                    if counts {
                        out.insert(p.clone());
                    }
                    if out.contains(p) {
                        out.extend(from);
                    }
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    /// The place that `e` reads: that of what a call gives, too.
    fn source(&self, k: &MethodKey, e: &Expr) -> Option<Place> {
        match called(e) {
            Some(to) => self.alone.get(&to).cloned().map(Place::Return),
            None => place(k, e),
        }
    }

    fn can_miss(&self, k: &MethodKey, e: &Expr, found: &HashSet<Place>) -> bool {
        match &e.kind {
            ExprKind::Int(n) => *n == -1,
            ExprKind::Cond { t, e, .. } => self.can_miss(k, t, found) || self.can_miss(k, e, found),
            ExprKind::Op(name, _) => finds(name).is_some(),
            ExprKind::Assign { value, .. } => self.can_miss(k, value, found),
            _ => self.source(k, e).is_some_and(|p| found.contains(&p)),
        }
    }

    /// Whether the program itself gives the place its first value: a number is 0 without one.
    fn is_set(&self, place: &Place) -> bool {
        let (class, name) = match place {
            Place::Field(class, name) => (class, name),
            // Others can give their own instead.
            Place::Return(k) => return self.alone.get(k) == Some(k),
            Place::Local(..) => return true,
        };
        let sets = |s: &Stmt| {
            matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. })
                if matches!(&target.kind, ExprKind::Field { obj, name: n, .. }
                    if n == name && matches!(obj.kind, ExprKind::This)))
        };
        let mut makes = self.p.methods.iter().filter(|(k, m)| k.0 == *class && m.kind == MethodKind::Ctor);
        makes.all(|(_, m)| m.body.as_ref().is_some_and(|b| b.iter().any(sets)))
    }
}

/// `x < 0`, `x == -1`, `x >= 0` and the like: whether it says that there is a number.
fn asks(op: BinOp, than: &Expr) -> Option<bool> {
    let ExprKind::Int(n) = than.kind else { return None };
    match (op, n) {
        (BinOp::Lt, 0) | (BinOp::Le | BinOp::Eq, -1) => Some(false),
        (BinOp::Ge, 0) | (BinOp::Gt | BinOp::Ne, -1) => Some(true),
        _ => None,
    }
}

/// The operation that asks what the comparison of a search with a number does, and whether the
/// answer is the same.
fn asks_for(search: &str, op: BinOp, than: &Expr) -> Option<(&'static str, bool)> {
    let test = match search {
        "str.index_of" | "str.last_index_of" => "str.contains",
        "list.index_of" | "list.last_index_of" => "has",
        _ => return None,
    };
    if let Some(there) = asks(op, than) {
        return Some((test, there));
    }
    match (search, op, &than.kind) {
        ("str.index_of", BinOp::Eq, ExprKind::Int(0)) => Some(("str.starts_with", true)),
        ("str.index_of", BinOp::Ne, ExprKind::Int(0)) => Some(("str.starts_with", false)),
        _ => None,
    }
}

/// Whether `e` is one of the numbers that the program names.
fn constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) => true,
        ExprKind::Cond { t, e, .. } => constant(t) && constant(e),
        ExprKind::Cast(e) => constant(e),
        _ => false,
    }
}

/// The method that an expression names.
fn called(e: &Expr) -> Option<MethodKey> {
    match (&e.kind, &e.ty) {
        (ExprKind::Call { class, method, .. }, _) => Some((class.clone(), method.clone())),
        (ExprKind::New { ctor, .. }, Type::Class(c, _)) => Some((c.clone(), ctor.clone())),
        _ => None,
    }
}

fn place(k: &MethodKey, e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Local(n) => Some(Place::Local(k.clone(), n.clone())),
        ExprKind::Field { class, name, .. } => Some(Place::Field(class.clone(), name.clone())),
        _ => None,
    }
}

/// A name for what `e` reads, where nothing has to run to find it.
fn key(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Local(n) => Some(n.clone()),
        ExprKind::This => Some("this".into()),
        ExprKind::Field { obj, name, .. } => Some(format!("{}.{name}", key(obj)?)),
        ExprKind::Assign { target, .. } => key(target),
        _ => None,
    }
}

/// Whether the statements end the program, whatever happens, where the local is -1, and never ask
/// whether it is.
fn needs(body: &[Stmt], name: &str) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let mut other = false;
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Binary { op, l, r } if !matches!(op, BinOp::Add | BinOp::Sub) => {
                other |= is_it(l) || is_it(r);
            }
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => other |= is_it(target),
            _ => {}
        },
        &mut |_| {},
    );
    if other {
        return false;
    }
    for s in body {
        let mut leaves = false;
        walk_stmt(s, &mut |_| {}, &mut |s| {
            leaves |= matches!(
                s.kind,
                StmtKind::Return(_) | StmtKind::Throw(_) | StmtKind::Break(_) | StmtKind::Continue(_)
            );
        });
        let e = match &s.kind {
            StmtKind::Let { init: Some(e), .. }
            | StmtKind::Expr(e)
            | StmtKind::Return(Some(e))
            | StmtKind::Throw(e)
            | StmtKind::If { c: e, .. }
            | StmtKind::Each { over: e, .. } => Some(e),
            _ => None,
        };
        if e.is_some_and(|e| ends_at(e, &is_it)) {
            return true;
        }
        if leaves {
            return false;
        }
    }
    false
}

/// Whether `e` indexes something with the number in any case.
fn ends_at(e: &Expr, is_it: &impl Fn(&Expr) -> bool) -> bool {
    let index = |e: &Expr| match &e.kind {
        ExprKind::Binary { op: BinOp::Sub, l, r } => is_it(l) && matches!(r.kind, ExprKind::Int(0..)),
        _ => is_it(e),
    };
    match &e.kind {
        ExprKind::Logic { l, .. } => ends_at(l, is_it),
        ExprKind::Cond { c, .. } => ends_at(c, is_it),
        ExprKind::Match { subject, .. } => ends_at(subject, is_it),
        ExprKind::Lambda { .. } => false,
        ExprKind::Index { index: i, .. } if index(i) => true,
        ExprKind::Op(name, args)
            if positions::indexes_of(name).iter().any(|i| args.get(*i).is_some_and(index)) =>
        {
            true
        }
        _ => {
            let mut found = false;
            children(e, &mut |e| found |= ends_at(e, is_it), &mut |_| {});
            found
        }
    }
}

struct Known<'a> {
    positions: &'a Positions,
    method: &'a MethodKey,
}

impl Numbers for Known<'_> {
    fn is_size(&self, _: &Expr) -> bool {
        false
    }

    fn is_natural(&self, e: &Expr) -> bool {
        self.positions.natural(self.method, e)
    }

    fn is_short(&self, e: &Expr) -> bool {
        self.positions.short(self.method, e)
    }

    fn proved(&self, e: &Expr) -> Option<bool> {
        self.positions.proved(e)
    }
}

/// Writes the optional numbers, and notes where a place cannot be one.
struct Writer<'a> {
    p: &'a Closed,
    places: &'a HashSet<Place>,
    positions: &'a Positions,
    alone: &'a HashMap<MethodKey, MethodKey>,
    settled: HashSet<(String, String)>,
    /// A position outside of what it is one of ends the program.
    ends: bool,
    method: MethodKey,
    inner: bool,
    /// What holds a number here, by `key`.
    known: HashSet<String>,
    bad: HashSet<Place>,
    /// Locals whose number has to be there where they get it.
    asked: &'a HashSet<Place>,
    /// More of them.
    demanded: HashSet<Place>,
    next: ExprId,
    needed: Vec<ExprId>,
    changed: bool,
}

impl Writer<'_> {
    fn enter(&mut self, k: &MethodKey, m: &mut Method) {
        self.method = k.clone();
        self.known.clear();
        self.inner = false;
        for p in &mut m.params {
            if self.places.contains(&Place::Local(k.clone(), p.name.clone())) {
                p.ty = optional(&p.ty);
            }
        }
        if self.places.contains(&Place::Return(k.clone())) {
            m.ret = optional(&m.ret);
        }
        if let Some(body) = &mut m.body {
            self.stmts(body);
        }
    }

    fn new(&mut self, kind: ExprKind, ty: Type, line: u32) -> Expr {
        let id = self.next;
        self.next += 1;
        Expr { id, ty, line, kind }
    }

    fn natural(&self, e: &Expr) -> bool {
        Known { positions: self.positions, method: &self.method }.natural(e)
    }

    /// The place of the optional number that `e` reads.
    fn place(&self, e: &Expr) -> Option<Place> {
        let p = match &e.kind {
            ExprKind::Call { .. } => Place::Return(self.alone.get(&called(e)?)?.clone()),
            _ => place(&self.method, e)?,
        };
        self.places.contains(&p).then_some(p)
    }

    /// Whether `e` can be missing: it reads such a place, or looks for something.
    fn misses(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Op(name, _) => finds(name).is_some(),
            ExprKind::Assign { target, .. } => self.place(target).is_some(),
            _ => self.place(e).is_some(),
        }
    }

    fn is_known(&self, e: &Expr) -> bool {
        key(e).is_some_and(|k| self.known.contains(&k))
    }

    /// What can be missing, as an optional number.
    fn read(&mut self, e: &mut Expr) {
        let ty = optional(&e.ty);
        self.parts(e);
        e.ty = ty;
        if let ExprKind::Op(name, _) = &mut e.kind
            && let Some(to) = finds(name)
        {
            *name = to.into();
            self.changed = true;
        }
    }

    /// The number itself, where it is there.
    fn number(&mut self, e: &mut Expr) {
        let ty = e.ty.clone();
        self.read(e);
        self.needed.push(e.id);
        let inner = std::mem::replace(e, Expr { id: 0, ty: Type::Void, line: 0, kind: ExprKind::Null });
        let line = inner.line;
        *e = self.new(ExprKind::Cast(Box::new(inner)), ty, line);
    }

    /// `e` for a place that holds an optional number. Says whether there is one for sure.
    fn into(&mut self, e: &mut Expr, to: &Place) -> bool {
        match &mut e.kind {
            ExprKind::Int(-1) => {
                (e.kind, e.ty) = (ExprKind::Null, Type::Null);
                return false;
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn(c, true);
                let a = self.into(t, to);
                self.known.clone_from(&before);
                self.learn(c, false);
                let b = self.into(other, to);
                self.known = before;
                e.ty = optional(&e.ty);
                return a && b;
            }
            _ => {}
        }
        if self.misses(e) {
            let known = self.is_known(e);
            self.read(e);
            return known;
        }
        if !whole(&e.ty) || !self.natural(e) {
            self.bad.insert(to.clone());
        }
        self.expr(e);
        let inner = e.clone();
        *e = self.new(ExprKind::Cast(Box::new(inner)), optional(&e.ty), e.line);
        true
    }

    /// What the test tells where it comes out as `truth`.
    fn learn(&mut self, test: &Expr, truth: bool) {
        match &test.kind {
            ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r }
                if matches!(r.kind, ExprKind::Null) && (*op == BinOp::Ne) == truth =>
            {
                self.known.extend(key(l));
            }
            ExprKind::Logic { and, l, r } if *and == truth => {
                self.learn(l, truth);
                self.learn(r, truth);
            }
            ExprKind::Unary { op: UnOp::Not, e } => self.learn(e, !truth),
            _ => {}
        }
    }

    /// Forgets what is known of the local or the field, and of what is found by it.
    fn forget(&mut self, target: &Expr) {
        match &target.kind {
            ExprKind::Local(n) => {
                self.known.retain(|k| k != n && !k.strip_prefix(&**n).is_some_and(|k| k.starts_with('.')));
            }
            ExprKind::Field { name, .. } => {
                self.known.retain(|k| !k.split('.').skip(1).any(|part| part == name));
            }
            _ => {}
        }
    }

    /// Forgets what other code can change.
    fn forget_fields(&mut self) {
        let settled = &self.settled;
        let stays = |name: &str| settled.iter().any(|(_, n)| n == name);
        self.known.retain(|k| k.split('.').skip(1).all(stays));
    }

    /// Forgets what the statements can change.
    fn forget_all(&mut self, body: &[Stmt]) {
        let (mut targets, mut calls) = (Vec::new(), false);
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => targets.push(&**target),
                ExprKind::Call { .. } | ExprKind::New { .. } => calls = true,
                _ => {}
            },
            &mut |_| {},
        );
        targets.into_iter().for_each(|t| self.forget(t));
        if calls {
            self.forget_fields();
        }
    }

    /// A comparison with a number that can be missing. Says whether it was one.
    fn compared(&mut self, e: &mut Expr) -> bool {
        let line = e.line;
        let ExprKind::Binary { op, l, r } = &mut e.kind else { return false };
        let turned = match op {
            BinOp::Lt => BinOp::Gt,
            BinOp::Le => BinOp::Ge,
            BinOp::Gt => BinOp::Lt,
            BinOp::Ge => BinOp::Le,
            BinOp::Eq | BinOp::Ne => *op,
            _ => return false,
        };
        if !self.misses(l) {
            if !self.misses(r) || !matches!(l.kind, ExprKind::Int(_)) && !pure(l) {
                return false;
            }
            std::mem::swap(l, r);
            *op = turned;
        }
        // `s.indexOf(x) >= 0` asks whether it is in there, and `== 0` whether it is at the start.
        if let ExprKind::Op(name, args) = &mut l.kind
            && let Some(asks) = asks_for(name, *op, r)
        {
            self.changed = true;
            args.iter_mut().for_each(|a| self.expr(a));
            let test = ExprKind::Op(asks.0.into(), std::mem::take(args));
            e.kind = if asks.1 {
                test
            } else {
                ExprKind::Unary { op: UnOp::Not, e: Box::new(self.new(test, Type::Bool, line)) }
            };
            return true;
        }
        if let Some(there) = asks(*op, r) {
            self.read(l);
            *op = if there { BinOp::Ne } else { BinOp::Eq };
            (r.kind, r.ty) = (ExprKind::Null, Type::Null);
            return true;
        }
        if self.is_known(l) || key(l).is_none() || !pure(l) || self.misses(r) || !self.natural(r) {
            return false;
        }
        // Next to a number that is never negative, -1 is less, and another one.
        let and = matches!(op, BinOp::Gt | BinOp::Ge | BinOp::Eq);
        let mut there = (**l).clone();
        rewrite(&mut there, &mut |x| {
            x.id = self.next;
            self.next += 1;
        });
        self.read(&mut there);
        let null = self.new(ExprKind::Null, Type::Null, line);
        let test = if and { BinOp::Ne } else { BinOp::Eq };
        let test = ExprKind::Binary { op: test, l: Box::new(there), r: Box::new(null) };
        let test = self.new(test, Type::Bool, line);
        self.number(l);
        self.expr(r);
        let kind = std::mem::replace(&mut e.kind, ExprKind::Null);
        let rest = self.new(kind, Type::Bool, line);
        e.kind = ExprKind::Logic { and, l: Box::new(test), r: Box::new(rest) };
        true
    }

    fn expr(&mut self, e: &mut Expr) {
        if self.compared(e) {
            return;
        }
        if self.misses(e) {
            let known = self.is_known(e);
            match self.place(if let ExprKind::Assign { target, .. } = &e.kind { target } else { e }) {
                _ if known => self.number(e),
                Some(p) => _ = self.bad.insert(p),
                // It is what it was, -1 and all.
                None => self.parts(e),
            }
            return;
        }
        // `s.lastIndexOf('/') + 1`: the start where there is none.
        if let ExprKind::Binary { op: BinOp::Add, l, r } = &mut e.kind
            && let ExprKind::Int(1..) = r.kind
            && self.misses(l)
            && !self.is_known(l)
        {
            self.read(l);
            let args = vec![(**l).clone(), (**r).clone()];
            e.kind = ExprKind::Op("opt.past".into(), args);
            return;
        }
        self.parts(e);
    }

    /// What indexes something: there is one, or the program ends here.
    fn position(&mut self, e: &mut Expr) {
        if self.ends && self.misses(e) && !matches!(e.kind, ExprKind::Assign { .. }) {
            return self.number(e);
        }
        self.expr(e);
    }

    /// The parts of `e`, in the order in which they run.
    fn parts(&mut self, e: &mut Expr) {
        let callee = called(e).and_then(|k| self.alone.get(&k)).cloned();
        match &mut e.kind {
            ExprKind::Logic { and, l, r } => {
                self.expr(l);
                let before = self.known.clone();
                self.learn(l, *and);
                self.expr(r);
                self.known.retain(|k| before.contains(k));
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn(c, true);
                self.expr(t);
                let there = std::mem::replace(&mut self.known, before.clone());
                self.learn(c, false);
                self.expr(other);
                self.known.retain(|k| there.contains(k) && before.contains(k));
            }
            ExprKind::Lambda { body, .. } => {
                // It runs when all this can be different.
                let before = std::mem::take(&mut self.known);
                let inner = std::mem::replace(&mut self.inner, true);
                self.stmts(body);
                self.inner = inner;
                self.known = before;
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject);
                let before = self.known.clone();
                let mut after = before.clone();
                for a in arms {
                    self.known.clone_from(&before);
                    a.guard.iter_mut().for_each(|g| self.expr(g));
                    if self.stmts(&mut a.body) {
                        after.retain(|k| self.known.contains(k));
                    }
                }
                self.known = after;
            }
            ExprKind::Assign { target, value } => {
                if let ExprKind::Field { obj, .. } = &mut target.kind {
                    self.expr(obj);
                } else if !matches!(target.kind, ExprKind::Local(_)) {
                    self.parts(target);
                }
                if let Some(p) = self.place(target) {
                    let there = self.into(value, &p);
                    target.ty = optional(&target.ty);
                    self.forget(target);
                    if there {
                        self.known.extend(key(target));
                    }
                } else {
                    self.expr(value);
                    self.forget(target);
                }
            }
            ExprKind::Update { target, value, .. } => {
                if let Some(p) = self.place(target) {
                    self.bad.insert(p);
                }
                self.parts(target);
                self.expr(value);
                self.forget(target);
            }
            ExprKind::Index { array, index } => {
                self.expr(array);
                self.position(index);
            }
            ExprKind::Call { recv, args, .. } => {
                recv.iter_mut().for_each(|r| self.expr(r));
                self.given(callee.as_ref(), args);
                self.forget_fields();
            }
            ExprKind::New { args, .. } => {
                self.given(callee.as_ref(), args);
                self.forget_fields();
            }
            ExprKind::Op(name, args) => {
                let at = positions::indexes_of(name);
                for (i, a) in args.iter_mut().enumerate() {
                    if at.contains(&i) { self.position(a) } else { self.expr(a) }
                }
                if args.iter().any(|a| matches!(a.ty, Type::Fn(..))) {
                    self.forget_fields();
                }
            }
            _ => {
                children_mut(e, &mut |x| self.expr(x), &mut |_| {});
            }
        }
    }

    fn given(&mut self, to: Option<&MethodKey>, args: &mut [Expr]) {
        for (i, a) in args.iter_mut().enumerate() {
            let place = to.and_then(|to| {
                let param = self.p.methods[to].params.get(i)?;
                Some(Place::Local(to.clone(), param.name.clone())).filter(|p| self.places.contains(p))
            });
            match place {
                Some(p) => _ = self.into(a, &p),
                None => self.expr(a),
            }
        }
    }

    /// Goes through the statements. Says whether the code after them is reached.
    fn stmts(&mut self, body: &mut [Stmt]) -> bool {
        for i in 0..body.len() {
            let (s, rest) = body[i..].split_first_mut().expect("one more");
            if let StmtKind::Let { name, init: Some(init), .. } = &s.kind
                && self.ends
                && matches!(&init.kind, ExprKind::Op(op, _) if finds(op).is_some())
                && needs(rest, name)
            {
                let p = Place::Local(self.method.clone(), name.clone());
                if self.places.contains(&p) {
                    self.demanded.insert(p);
                }
            }
            self.stmt(s);
        }
        !crate::generate::diverges(body)
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                let p = Place::Local(self.method.clone(), name.clone());
                self.known.remove(name);
                if self.places.contains(&p) {
                    *ty = optional(ty);
                    if let Some(e) = init
                        && self.into(e, &p)
                    {
                        self.known.insert(name.clone());
                    }
                } else if self.asked.contains(&p) {
                    init.iter_mut().for_each(|e| self.number(e));
                } else {
                    init.iter_mut().for_each(|e| self.expr(e));
                }
            }
            StmtKind::Expr(e) => {
                if matches!(e.kind, ExprKind::Assign { .. }) && self.misses(e) {
                    self.parts(e);
                    e.ty = optional(&e.ty);
                } else if self.misses(e) {
                    self.read(e);
                } else {
                    self.expr(e);
                }
            }
            StmtKind::Return(Some(e)) => {
                let p = Place::Return(self.method.clone());
                if !self.inner && self.places.contains(&p) {
                    self.into(e, &p);
                } else {
                    self.expr(e);
                }
            }
            StmtKind::Throw(e) | StmtKind::Yield(e) => self.expr(e),
            StmtKind::If { c, t, e } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn(c, true);
                let on = self.stmts(t);
                let there = std::mem::replace(&mut self.known, before);
                self.learn(c, false);
                let other = self.stmts(e);
                match (on, other) {
                    (true, true) => self.known.retain(|k| there.contains(k)),
                    (true, false) => self.known = there,
                    _ => {}
                }
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                self.forget_all(body);
                self.forget_all(update);
                let before = self.known.clone();
                if *after {
                    self.stmts(body);
                    self.known.clone_from(&before);
                    self.stmts(update);
                    cond.iter_mut().for_each(|c| self.expr(c));
                    self.known = before;
                    return;
                }
                cond.iter_mut().for_each(|c| self.expr(c));
                let tested = self.known.clone();
                if let Some(c) = cond {
                    self.learn(c, true);
                }
                self.stmts(body);
                self.known.retain(|k| tested.contains(k));
                self.stmts(update);
                self.known = tested;
                if let Some(c) = cond
                    && !crate::infer::breaks(body)
                {
                    self.learn(c, false);
                }
            }
            StmtKind::Each { over, body, .. } => {
                self.expr(over);
                self.forget_all(body);
                let before = self.known.clone();
                self.stmts(body);
                self.known = before;
            }
            StmtKind::Block(body) => _ = self.stmts(body),
            StmtKind::Labeled { body, .. } => {
                let mut after = self.known.clone();
                self.stmts(body);
                std::mem::swap(&mut self.known, &mut after);
                self.forget_all(body);
                self.known.retain(|k| after.contains(k));
            }
            StmtKind::Try { resources, body, catches, last } => {
                resources.iter_mut().for_each(|r| self.expr(&mut r.init));
                let before = self.known.clone();
                self.stmts(body);
                self.known.retain(|k| before.contains(k));
                let after = self.known.clone();
                for c in catches {
                    self.known.clone_from(&after);
                    self.stmts(&mut c.body);
                    self.forget_all(&c.body);
                }
                self.known = after;
                self.stmts(last);
                self.forget_all(last);
            }
            StmtKind::Construct { on, ctor, args } => {
                let to = match on {
                    Type::Class(c, _) => self.alone.get(&(c.clone(), ctor.clone())).cloned(),
                    _ => None,
                };
                self.given(to.as_ref(), args);
            }
            StmtKind::Return(None) | StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
        }
    }
}
