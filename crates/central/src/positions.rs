//! Which whole numbers are positions and counts: never negative, and used where Rust wants a
//! `usize`. A program that keeps them all in one signed type leaves that open; Rust code that reads
//! `xs[i]` instead of `xs[i as usize]` needs `i` to be a `usize` wherever it goes.
//!
//! A place (a local, a parameter, a field, what a method gives) starts as a candidate and stays one
//! while everything that flows into it is known not to be negative. Of those that stay, the ones
//! are `usize` for which that leaves the fewest conversions.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What is known about whole numbers by their form, given what is known about places.
///
/// *Natural*: never negative. *Short*: natural and no more than the length of something, or a small
/// constant, so that adding two of them stays in range.
pub trait Numbers {
    /// Whether the local is a `usize`.
    fn is_size(&self, local: &str) -> bool;
    fn is_natural(&self, place: &Expr) -> bool;
    fn is_short(&self, place: &Expr) -> bool;

    /// Whether `e` is known not to be negative where it stands, whatever its form says.
    fn proven(&self, _e: &Expr) -> bool {
        false
    }

    /// Whether a sum with `e` in it proves anything.
    fn adds(&self, _e: &Expr) -> bool {
        true
    }

    fn natural(&self, e: &Expr) -> bool {
        self.proven(e)
            || match &e.kind {
                ExprKind::Int(n) => *n >= 0,
                ExprKind::Local(_)
                | ExprKind::Field { .. }
                | ExprKind::Static { .. }
                | ExprKind::Call { .. } => self.is_natural(e),
                ExprKind::Cast(inner) => {
                    let wide = matches!(e.ty, Type::I32 | Type::I64);
                    wide && inner.ty == Type::Char
                        || (inner.ty == e.ty || wide && inner.ty == Type::I32) && self.natural(inner)
                }
                ExprKind::Cond { t, e, .. } => self.natural(t) && self.natural(e),
                ExprKind::Op(name, args) => match name.as_str() {
                    "len" | "array.len" | "str.len" => true,
                    "math.max" => args.iter().any(|a| self.natural(a)),
                    "math.min" => args.iter().all(|a| self.natural(a)),
                    _ => false,
                },
                ExprKind::Binary { op: BinOp::And, l, r } => self.natural(l) || self.natural(r),
                // What is left of a division has the sign of what was divided.
                ExprKind::Binary { op: BinOp::Rem | BinOp::Shr | BinOp::UShr, l, .. } => self.natural(l),
                ExprKind::Binary { op: BinOp::Div, l, r } => self.natural(l) && self.natural(r),
                ExprKind::Binary { op: BinOp::Add, l, r } => self.sum_is_short(l, r),
                _ => false,
            }
    }

    fn short(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(n) => (0..=1 << 24).contains(n),
            ExprKind::Local(_) | ExprKind::Field { .. } | ExprKind::Static { .. } | ExprKind::Call { .. } => {
                self.is_short(e)
            }
            ExprKind::Cast(inner) => {
                let wide = matches!(e.ty, Type::I32 | Type::I64);
                wide && inner.ty == Type::Char
                    || (inner.ty == e.ty || wide && inner.ty == Type::I32) && self.short(inner)
            }
            ExprKind::Cond { t, e, .. } => self.short(t) && self.short(e),
            ExprKind::Op(name, args) => match name.as_str() {
                "len" | "array.len" | "str.len" => true,
                "math.max" => args.iter().all(|a| self.short(a)),
                "math.min" => self.natural(e) && args.iter().any(|a| self.short(a)),
                _ => false,
            },
            ExprKind::Binary { op: BinOp::And, l, r } => self.short(l) || self.short(r),
            ExprKind::Binary { op: BinOp::Rem, l, r } => self.natural(l) && (self.short(l) || self.short(r)),
            ExprKind::Binary { op: BinOp::Div, l, r } => self.short(l) && self.natural(r),
            ExprKind::Binary { op: BinOp::Shr | BinOp::UShr, l, .. } => self.short(l),
            ExprKind::Binary { op: BinOp::Add, l, r } => self.sum_is_short(l, r),
            _ => false,
        }
    }

    /// Whether `e` is no more than something short, though it may be negative.
    fn bounded(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Binary { op: BinOp::Sub, l, r } => self.bounded(l) && self.natural(r),
            _ => self.short(e),
        }
    }

    fn sum_is_short(&self, l: &Expr, r: &Expr) -> bool {
        self.short(l) && self.short(r) && self.adds(l) && self.adds(r)
    }

    /// Whether `e`, worked out in `usize` with what is not one made one, is the number that the
    /// program works out in 32 bits.
    fn fits(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(n) => (0..1 << 31).contains(n),
            ExprKind::Local(n) => self.is_size(n) || self.natural(e),
            ExprKind::Cond { t, e, .. } => self.fits(t) && self.fits(e),
            ExprKind::Op(name, args) if name == "math.min" || name == "math.max" => {
                args.iter().all(|a| self.fits(a))
            }
            ExprKind::Binary { op: BinOp::Rem | BinOp::Div | BinOp::And, l, r } => {
                self.fits(l) && self.fits(r)
            }
            ExprKind::Binary { op: BinOp::Shr, l, r } => {
                self.fits(l) && matches!(r.kind, ExprKind::Int(0..32))
            }
            ExprKind::Binary { op: BinOp::Add, l, r } => {
                self.fits(l) && self.fits(r) && self.short(l) && self.short(r)
            }
            ExprKind::Binary { .. } => false,
            _ => self.natural(e),
        }
    }

    /// Whether `e` as an index can be worked out in `usize`: where that gives another number than 32
    /// bits do, neither is an index of anything.
    fn indexes(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Binary { op: BinOp::Add | BinOp::Sub, l, r } => self.indexes(l) && self.indexes(r),
            ExprKind::Binary { op: BinOp::Mul, l, r } => {
                self.indexes(l) && self.indexes(r) && self.short(l) && self.short(r)
            }
            _ => self.fits(e),
        }
    }

    /// `e` as `plus - minus + by`, if all of its terms are short.
    fn sum<'e>(&self, e: &'e Expr) -> Option<Sum<'e>> {
        match &e.kind {
            ExprKind::Int(n) if n.abs() <= 1 << 24 => Some(Sum { by: *n, ..Sum::default() }),
            ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub), l, r } => {
                let mut a = self.sum(l)?;
                let b = self.sum(r)?;
                if *op == BinOp::Add {
                    a.plus.extend(b.plus);
                    a.minus.extend(b.minus);
                    a.by += b.by;
                } else {
                    a.plus.extend(b.minus);
                    a.minus.extend(b.plus);
                    a.by -= b.by;
                }
                Some(a)
            }
            _ if self.fits(e) && self.short(e) => Some(Sum { plus: vec![e], ..Sum::default() }),
            _ => None,
        }
    }
}

/// `plus - minus + by`.
#[derive(Default, Debug, Clone)]
pub struct Sum<'e> {
    pub plus: Vec<&'e Expr>,
    pub minus: Vec<&'e Expr>,
    pub by: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Place {
    Local(MethodKey, String),
    Field(String, String),
    Static(String, String),
    Return(MethodKey),
}

/// How a local that a loop counts with stays in range.
#[derive(Clone, Copy)]
enum Guard<'a> {
    /// It is less than this (or equal, if the flag is set) before the step.
    Below(&'a Expr, bool),
    Above(&'a Expr),
    /// The step is in an index, which something has the position before it.
    Indexed,
    /// It counts down in a `for` that becomes a range, from the first to the second.
    Range(&'a Expr, &'a Expr),
}

enum Flow<'a> {
    Value(MethodKey, &'a Expr),
    /// It moves by so much, up or down.
    Step(MethodKey, Guard<'a>, i64),
    Unknown,
}

#[derive(Default)]
pub struct Positions {
    natural: HashSet<Place>,
    short: HashSet<Place>,
    size: HashSet<Place>,
    /// Expressions that are not negative where they stand.
    proven: HashSet<ExprId>,
}

impl Positions {
    pub fn proven(&self, e: &Expr) -> bool {
        self.proven.contains(&e.id)
    }

    /// Whether the local or parameter is a `usize`.
    pub fn size(&self, method: &MethodKey, local: &str) -> bool {
        self.size.contains(&Place::Local(method.clone(), local.to_string()))
    }

    pub fn natural(&self, method: &MethodKey, e: &Expr) -> bool {
        place(method, e).is_some_and(|p| self.natural.contains(&p))
    }

    pub fn short(&self, method: &MethodKey, e: &Expr) -> bool {
        place(method, e).is_some_and(|p| self.short.contains(&p))
    }
}

fn place(method: &MethodKey, e: &Expr) -> Option<Place> {
    Some(match &e.kind {
        ExprKind::Local(n) => Place::Local(method.clone(), n.clone()),
        ExprKind::Field { class, name, .. } => Place::Field(class.clone(), name.clone()),
        ExprKind::Static { class, name } => Place::Static(class.clone(), name.clone()),
        _ => return None,
    })
}

struct Find<'a> {
    p: &'a Closed,
    flows: BTreeMap<Place, Vec<Flow<'a>>>,
    /// Places of 64 bits, which are never a `usize`.
    wide: HashSet<Place>,
    /// The parameters that some call gives a value.
    given: HashSet<Place>,
    /// Places that something other than their first value flows into, and what these flow into: a
    /// sum with one of them can grow with each round of a loop.
    grown: HashSet<Place>,
    /// Steps that a loop's condition or an index keeps in range.
    guards: HashMap<ExprId, Guard<'a>>,
    known: Positions,
}

/// The view of one method while places are still being ruled out.
struct Scope<'f, 'a> {
    find: &'f Find<'a>,
    method: &'f MethodKey,
}

impl Scope<'_, '_> {
    fn all(&self, e: &Expr, set: &HashSet<Place>) -> bool {
        if let ExprKind::Call { class, method, direct, .. } = &e.kind {
            let targets = self.find.targets(class, method, *direct);
            return !targets.is_empty() && targets.into_iter().all(|k| set.contains(&Place::Return(k)));
        }
        place(self.method, e).is_some_and(|p| set.contains(&p))
    }
}

impl Numbers for Scope<'_, '_> {
    fn is_size(&self, local: &str) -> bool {
        self.find.known.size(self.method, local)
    }

    fn is_natural(&self, e: &Expr) -> bool {
        self.all(e, &self.find.known.natural)
    }

    fn proven(&self, e: &Expr) -> bool {
        self.find.known.proven(e)
    }

    fn is_short(&self, e: &Expr) -> bool {
        self.all(e, &self.find.known.short)
    }

    fn adds(&self, e: &Expr) -> bool {
        !self.find.grows(self.method, e)
    }
}

pub fn find(p: &Closed) -> Positions {
    let mut f = Find {
        p,
        flows: BTreeMap::new(),
        wide: HashSet::new(),
        given: HashSet::new(),
        grown: HashSet::new(),
        guards: HashMap::new(),
        known: Positions::default(),
    };
    for s in &p.statics {
        if let Some(e) = &s.init {
            f.value(&(s.class.clone(), format!("static {}", s.name)), e);
            f.flow(
                Place::Static(s.class.clone(), s.name.clone()),
                &s.ty,
                Flow::Value(MethodKey::default(), e),
            );
        }
    }
    for (name, c) in &p.classes {
        for k in &c.constants {
            let from = (name.clone(), format!("constant {}", k.name));
            f.arguments(&from, &(name.clone(), k.ctor.clone()), &k.args);
            k.args.iter().for_each(|a| f.value(&from, a));
        }
    }
    for (k, m) in &p.methods {
        f.stmts(k, m.body.as_deref().unwrap_or_default(), false);
    }
    // What a function value or the library calls gets anything.
    for (k, m) in &p.methods {
        for x in &m.params {
            let place = Place::Local(k.clone(), x.name.clone());
            if !f.given.contains(&place) {
                f.flow(place, &x.ty, Flow::Unknown);
            }
        }
    }
    f.known.proven = crate::bounds::find(p);
    f.settle();
    f.choose();
    f.known
}

impl<'a> Find<'a> {
    fn targets(&self, class: &str, method: &str, direct: bool) -> Vec<MethodKey> {
        if direct {
            return vec![(class.to_string(), method.to_string())];
        }
        self.p.targets(class, method).into_iter().map(|(_, owner)| (owner, method.to_string())).collect()
    }

    fn flow(&mut self, to: Place, ty: &Type, flow: Flow<'a>) {
        if matches!(ty, Type::I32 | Type::I64) {
            if *ty == Type::I64 {
                self.wide.insert(to.clone());
            }
            self.flows.entry(to).or_default().push(flow);
        }
    }

    /// A local that gets its value in a way that says nothing about it.
    fn unknown(&mut self, m: &MethodKey, name: &str, ty: &Type) {
        self.flow(Place::Local(m.clone(), name.to_string()), ty, Flow::Unknown);
    }

    fn pattern(&mut self, m: &MethodKey, p: &Pat) {
        match p {
            Pat::Type { class, bind: Some(n) } => {
                self.unknown(m, n, class);
                self.unknown(m, n, &Type::I32);
            }
            Pat::Record { subs, .. } => subs.iter().for_each(|p| self.pattern(m, p)),
            _ => {}
        }
    }

    fn arguments(&mut self, from: &MethodKey, to: &MethodKey, args: &'a [Expr]) {
        let Some(m) = self.p.methods.get(to) else { return };
        for (a, p) in args.iter().zip(&m.params) {
            let place = Place::Local(to.clone(), p.name.clone());
            self.given.insert(place.clone());
            self.flow(place, &p.ty, Flow::Value(from.clone(), a));
        }
    }

    // ---- what flows where

    fn stmts(&mut self, m: &MethodKey, body: &'a [Stmt], inner: bool) {
        for s in body {
            self.stmt(m, s, inner);
        }
    }

    /// `inner`: in the body of a function value, whose `return` is not the method's.
    fn stmt(&mut self, m: &MethodKey, s: &'a Stmt, inner: bool) {
        match &s.kind {
            StmtKind::Let { name, ty, init: Some(e) } => {
                self.flow(Place::Local(m.clone(), name.clone()), ty, Flow::Value(m.clone(), e));
            }
            StmtKind::Return(Some(e)) if !inner => {
                let ty = self.p.methods[m].ret.clone();
                self.flow(Place::Return(m.clone()), &ty, Flow::Value(m.clone(), e));
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                self.arguments(m, &(c.clone(), ctor.clone()), args);
            }
            StmtKind::Each { name, ty, .. } => self.unknown(m, name, ty),
            StmtKind::Block(b) => {
                if self.range(b) {
                    let StmtKind::Let { init: Some(start), .. } = &b[0].kind else {
                        unreachable!("it counts")
                    };
                    self.expr(m, start, inner);
                    return b[1..].iter().for_each(|s| self.stmt(m, s, inner));
                }
            }
            StmtKind::Loop { cond, update, body, after: false, .. } => {
                self.guarded(cond.as_ref(), update, body);
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(m, e, inner));
        stmts.into_iter().for_each(|s| self.stmt(m, s, inner));
    }

    fn value(&mut self, m: &MethodKey, e: &'a Expr) {
        self.expr(m, e, true);
    }

    fn expr(&mut self, m: &MethodKey, e: &'a Expr, inner: bool) {
        match &e.kind {
            ExprKind::Assign { target, value } => {
                if let Some(to) = place(m, target) {
                    self.grown.insert(to.clone());
                    self.flow(to, &target.ty, Flow::Value(m.clone(), value));
                }
            }
            ExprKind::Update { target, value, .. } => {
                if let Some(to) = place(m, target) {
                    let guard = self.guards.get(&e.id).copied();
                    let flow = match (&value.kind, guard) {
                        (ExprKind::Int(by), Some(g)) => Flow::Step(m.clone(), g, *by),
                        _ => Flow::Unknown,
                    };
                    self.flow(to, &target.ty, flow);
                }
            }
            ExprKind::Index { index, .. } => self.indexed(index),
            ExprKind::Op(name, args) if matches!(name.as_str(), "list.get" | "list.set" | "str.char_at") => {
                self.indexed(&args[1]);
            }
            ExprKind::Call { class, method, args, direct, .. } => {
                for to in self.targets(class, method, *direct) {
                    self.arguments(m, &to, args);
                }
            }
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    self.arguments(m, &(c.clone(), ctor.clone()), args);
                }
            }
            ExprKind::Lambda { params, .. } => {
                params.iter().for_each(|p| self.unknown(m, &p.name, &p.ty));
            }
            ExprKind::Match { arms, .. } => {
                arms.iter().flat_map(|a| &a.pats).for_each(|p| self.pattern(m, p));
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        let function = matches!(e.kind, ExprKind::Lambda { .. });
        exprs.into_iter().for_each(|e| self.expr(m, e, inner));
        stmts.into_iter().for_each(|s| self.stmt(m, s, inner || function));
    }

    /// `a[n++]`: past the end of `a` there is no next step.
    fn indexed(&mut self, index: &'a Expr) {
        if let ExprKind::Update { target, op: BinOp::Add, .. } = &index.kind
            && matches!(target.kind, ExprKind::Local(_))
        {
            self.guards.insert(index.id, Guard::Indexed);
        }
    }

    /// `for (int i = a; i >= 0; i--)`, which becomes a range: all that is seen of `i` is in it.
    fn range(&mut self, body: &'a [Stmt]) -> bool {
        let Some(c) = counted(body) else { return false };
        let fixed = match &c.bound.kind {
            ExprKind::Int(_) => true,
            ExprKind::Local(n) => !crate::specialize::assigns(c.body, n),
            _ => false,
        };
        if !c.up && fixed {
            self.guards.insert(c.step, Guard::Range(c.start, c.bound));
        }
        !c.up && fixed
    }

    /// The steps of a loop that its condition keeps in range: each is the only change that a round
    /// makes to the local, so that the condition still holds before it.
    fn guarded(&mut self, cond: Option<&'a Expr>, update: &'a [Stmt], body: &'a [Stmt]) {
        let mut tests = Vec::new();
        let mut work: Vec<&Expr> = cond.into_iter().collect();
        while let Some(c) = work.pop() {
            match &c.kind {
                ExprKind::Logic { and: true, l, r } => work.extend([&**l, r]),
                ExprKind::Binary { op, l, r } if l.ty == Type::I32 => tests.push((*op, &**l, &**r)),
                _ => {}
            }
        }
        if tests.is_empty() {
            return;
        }
        let mut changes: HashMap<&str, usize> = HashMap::new();
        let mut count = |e: &'a Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Local(n) = &target.kind
            {
                *changes.entry(n).or_default() += 1;
            }
        };
        cond.into_iter().for_each(|c| walk_expr(c, &mut count, &mut |_| {}));
        for part in [body, update] {
            walk(part, &mut count, &mut |_| {});
        }
        let mut steps: Vec<(ExprId, &str, BinOp)> = Vec::new();
        for part in [body, update] {
            own_steps(part, &mut steps);
        }
        for (id, name, op) in steps {
            let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
            if changes[name] != 1 || self.guards.contains_key(&id) {
                continue;
            }
            for (test, l, r) in &tests {
                let guard = match (op, test) {
                    (BinOp::Add, BinOp::Lt | BinOp::Le) if is_it(l) => Guard::Below(r, *test == BinOp::Le),
                    (BinOp::Add, BinOp::Gt | BinOp::Ge) if is_it(r) => Guard::Below(l, *test == BinOp::Ge),
                    (BinOp::Sub, BinOp::Gt) if is_it(l) => Guard::Above(r),
                    (BinOp::Sub, BinOp::Lt) if is_it(r) => Guard::Above(l),
                    _ => continue,
                };
                self.guards.insert(id, guard);
            }
        }
    }

    // ---- what holds

    fn grows(&self, m: &MethodKey, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Call { .. } | ExprKind::Field { .. } | ExprKind::Static { .. } => true,
            ExprKind::Local(n) => self.grown.contains(&Place::Local(m.clone(), n.clone())),
            // A length is what it is, whatever the thing is kept in.
            ExprKind::Op(name, _) if matches!(name.as_str(), "len" | "array.len" | "str.len") => false,
            _ => {
                let mut found = false;
                children(e, &mut |x| found |= self.grows(m, x), &mut |_| {});
                found
            }
        }
    }

    /// Values that go round, from a method to itself: with a sum of two of them on the way, they
    /// can double each time. A small constant added each time is no more than the stack is deep.
    fn circles(&self) -> HashSet<Place> {
        let mut to: HashMap<&Place, HashSet<Place>> = HashMap::new();
        for (p, flows) in &self.flows {
            for f in flows {
                let (m, exprs) = match f {
                    Flow::Value(m, e) => (m, vec![*e]),
                    Flow::Step(m, Guard::Below(e, _) | Guard::Above(e), _) => (m, vec![*e]),
                    Flow::Step(m, Guard::Range(a, b), _) => (m, vec![*a, *b]),
                    _ => continue,
                };
                for e in exprs {
                    walk_expr(e, &mut |x| to.entry(p).or_default().extend(place(m, x)), &mut |_| {});
                }
            }
        }
        let reaches = |from: &Place, goal: &Place| {
            let mut seen: HashSet<&Place> = HashSet::new();
            let mut work = vec![from];
            while let Some(p) = work.pop() {
                for next in to.get(p).into_iter().flatten() {
                    if next == goal {
                        return true;
                    }
                    if seen.insert(next) {
                        work.push(next);
                    }
                }
            }
            false
        };
        let mut out = HashSet::new();
        for (p, flows) in &self.flows {
            for f in flows {
                let Flow::Value(m, e) = f else { continue };
                if sums(e) {
                    walk_expr(
                        e,
                        &mut |x| out.extend(place(m, x).filter(|q| q == p || reaches(q, p))),
                        &mut |_| {},
                    );
                }
            }
        }
        out
    }

    fn settle(&mut self) {
        self.grown.extend(self.circles());
        loop {
            let more: Vec<Place> = self
                .flows
                .iter()
                .filter(|(p, flows)| {
                    !self.grown.contains(*p)
                        && flows.iter().any(|f| matches!(f, Flow::Value(m, e) if self.grows(m, e)))
                })
                .map(|(p, _)| p.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            self.grown.extend(more);
        }
        self.known.natural = self.flows.keys().cloned().collect();
        self.known.short = self.known.natural.clone();
        loop {
            let holds = |place: &Place, short: bool| {
                self.flows[place].iter().all(|f| match f {
                    Flow::Unknown => false,
                    Flow::Value(m, e) => {
                        let s = Scope { find: self, method: m };
                        if short { s.short(e) } else { s.natural(e) }
                    }
                    Flow::Step(m, guard, by) => {
                        let s = Scope { find: self, method: m };
                        let by = (1..=1 << 20).contains(by).then_some(*by);
                        match (guard, by) {
                            (_, None) => false,
                            (Guard::Below(e, _), _) if short => s.short(e),
                            (Guard::Below(e, or_equal), Some(by)) => by == 1 && !or_equal || s.short(e),
                            (Guard::Above(e), Some(by)) => by == 1 && s.natural(e),
                            (Guard::Indexed, Some(by)) => by == 1,
                            (Guard::Range(from, _), _) if short => s.bounded(from),
                            (Guard::Range(_, to), _) => s.natural(to),
                        }
                    }
                })
            };
            let natural: HashSet<Place> =
                self.known.natural.iter().filter(|p| holds(p, false)).cloned().collect();
            let short: HashSet<Place> =
                self.known.short.iter().filter(|p| natural.contains(p) && holds(p, true)).cloned().collect();
            if natural.len() == self.known.natural.len() && short.len() == self.known.short.len() {
                break;
            }
            self.known.natural = natural;
            self.known.short = short;
        }
    }

    // ---- which are `usize`

    /// The parameters that every implementation of a method has alike, under one name.
    fn alike(&self) -> HashMap<Place, Place> {
        let mut root: HashMap<&str, &str> = HashMap::new();
        fn top<'n>(root: &HashMap<&'n str, &'n str>, mut n: &'n str) -> &'n str {
            while let Some(up) = root.get(n) {
                n = up;
            }
            n
        }
        for n in self.p.classes.keys() {
            for s in self.p.supers(n) {
                let (a, b) = (top(&root, n), top(&root, s));
                if a != b {
                    root.insert(a, b);
                }
            }
        }
        let mut out = HashMap::new();
        for ((class, name), m) in &self.p.methods {
            for (i, p) in m.params.iter().enumerate() {
                let own = Place::Local((class.clone(), name.clone()), p.name.clone());
                let class = if m.kind == MethodKind::Instance { top(&root, class) } else { class };
                out.insert(own, Place::Local((class.to_string(), name.clone()), format!("parameter {i}")));
            }
        }
        out
    }

    fn choose(&mut self) {
        let alike = self.alike();
        let group = |p: &Place| alike.get(p).unwrap_or(p).clone();
        let unset = self.unset();
        let mut possible: HashSet<Place> = HashSet::new();
        let mut never: HashSet<Place> = HashSet::new();
        for p in self.flows.keys() {
            let Place::Local(m, n) = p else { continue };
            let constructor = self
                .p
                .methods
                .get(m)
                .is_some_and(|x| x.kind == MethodKind::Ctor && x.params.iter().any(|p| p.name == *n));
            if self.known.natural.contains(p) && !self.wide.contains(p) && !constructor && !unset.contains(p)
            {
                possible.insert(p.clone());
            } else {
                never.insert(group(p));
            }
        }
        for (k, m) in &self.p.methods {
            for x in &m.params {
                let own = Place::Local(k.clone(), x.name.clone());
                if !possible.contains(&own) {
                    never.insert(group(&own));
                }
            }
        }
        possible.retain(|p| !never.contains(&group(p)));
        self.known.size = possible.clone();
        for round in 0..12 {
            let mut costs = Costs { find: self, possible: &possible, costs: HashMap::new() };
            for (k, m) in &self.p.methods {
                costs.stmts(k, m.body.as_deref().unwrap_or_default());
            }
            let mut sums: HashMap<Place, (u32, u32)> = HashMap::new();
            for (p, (a, b)) in costs.costs {
                let sum = sums.entry(group(&p)).or_default();
                sum.0 += a;
                sum.1 += b;
            }
            let size: HashSet<Place> = possible
                .iter()
                .filter(|p| {
                    let (as_size, as_int) = sums.get(&group(p)).copied().unwrap_or_default();
                    as_int > 0 && as_size <= as_int && (round < 6 || self.known.size.contains(*p))
                })
                .cloned()
                .collect();
            if size == self.known.size {
                return;
            }
            self.known.size = size;
        }
        // The last rounds only take away, so what is left holds together.
    }

    /// Locals that are declared before they have a value.
    fn unset(&self) -> HashSet<Place> {
        let mut out = HashSet::new();
        for (k, m) in &self.p.methods {
            walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
                if let StmtKind::Let { name, init: None, .. } = &s.kind {
                    out.insert(Place::Local(k.clone(), name.clone()));
                }
            });
        }
        out
    }
}

/// Whether something other than a small constant is added in `e`.
fn sums(e: &Expr) -> bool {
    let small = |e: &Expr| matches!(e.kind, ExprKind::Int(0..=1024));
    let mut found = false;
    walk_expr(
        e,
        &mut |x| {
            if let ExprKind::Binary { op: BinOp::Add, l, r } = &x.kind {
                found |= !small(l) && !small(r);
            }
        },
        &mut |_| {},
    );
    found
}

/// A `for` over one counter.
pub struct Counted<'a> {
    pub name: &'a str,
    pub start: &'a Expr,
    pub bound: &'a Expr,
    pub test: BinOp,
    pub by: i64,
    pub up: bool,
    pub step: ExprId,
    pub label: Option<&'a str>,
    pub body: &'a [Stmt],
}

/// `{ let i = a; loop while i < b { .. } then i += n }`, where nothing else changes `i`.
pub fn counted(body: &[Stmt]) -> Option<Counted<'_>> {
    let [
        Stmt { kind: StmtKind::Let { name, init: Some(start), .. }, .. },
        Stmt { kind: StmtKind::Loop { label, cond: Some(cond), update, body, after: false }, .. },
    ] = body
    else {
        return None;
    };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op, value, .. } = &step.kind else { return None };
    let ExprKind::Binary { op: test, l, r } = &cond.kind else { return None };
    let is_i = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let ExprKind::Int(by) = value.kind else { return None };
    if !is_i(target) || !is_i(l) || by <= 0 || !start.ty.is_int() || crate::specialize::assigns(body, name) {
        return None;
    }
    let up = match (op, test) {
        (BinOp::Add, BinOp::Lt | BinOp::Le) => true,
        (BinOp::Add, BinOp::Ne) if by == 1 => true,
        (BinOp::Sub, BinOp::Gt | BinOp::Ge) => false,
        _ => return None,
    };
    // `i < n - i` moves with the counter.
    let mut own = false;
    walk_expr(r, &mut |e| own |= is_i(e), &mut |_| {});
    // The step from the last round has to stay in the type: past its end the count begins again.
    let past = match r.kind {
        ExprKind::Int(n) => {
            let last = i128::from(n) - i128::from(matches!(test, BinOp::Lt | BinOp::Ne));
            let last = last + i128::from(*test == BinOp::Gt);
            let next = if up { last + i128::from(by) } else { last - i128::from(by) };
            let (least, most) = match start.ty {
                Type::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
                _ => (i128::from(i32::MIN), i128::from(i32::MAX)),
            };
            next < least || next > most
        }
        _ => false,
    };
    if own || past {
        return None;
    }
    Some(Counted { name, start, bound: r, test: *test, by, up, step: step.id, label: label.as_deref(), body })
}

/// `for (char c = 'a'; c <= 'z'; c++)`: a loop over the characters from one to another.
pub struct Letters<'a> {
    pub name: &'a str,
    pub first: &'a Expr,
    /// Up to this one, and whether with it.
    pub last: &'a Expr,
    pub whole: bool,
    pub up: bool,
    pub by: i64,
    pub step: ExprId,
    pub label: Option<&'a str>,
    pub body: &'a [Stmt],
}

/// The loop, where it ends at a letter that is given and nothing else changes the character.
pub fn letters(body: &[Stmt]) -> Option<Letters<'_>> {
    let [
        Stmt { kind: StmtKind::Let { name, ty: Type::Char, init: Some(first) }, .. },
        Stmt { kind: StmtKind::Loop { label, cond: Some(cond), update, body, after: false }, .. },
    ] = body
    else {
        return None;
    };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op, value, .. } = &step.kind else { return None };
    let ExprKind::Binary { op: test, l, r } = &cond.kind else { return None };
    let up = match (op, test) {
        (BinOp::Add, BinOp::Lt | BinOp::Le) => true,
        (BinOp::Sub, BinOp::Ge) => false,
        _ => return None,
    };
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    fn char_of(e: &Expr) -> Option<&Expr> {
        match &e.kind {
            ExprKind::Cast(c) if c.ty == Type::Char => Some(c),
            _ if e.ty == Type::Char => Some(e),
            _ => None,
        }
    }
    let (it, last) = (char_of(l)?, char_of(r)?);
    let given = matches!(last.kind, ExprKind::Char(0..128)) && !crate::specialize::assigns(body, name);
    let ExprKind::Int(by @ 1..) = value.kind else { return None };
    if !given || !is_it(it) || !is_it(target) {
        return None;
    }
    Some(Letters {
        name,
        first,
        last,
        whole: *test != BinOp::Lt,
        up,
        by,
        step: step.id,
        label: label.as_deref(),
        body,
    })
}

/// The steps in a loop's body, without those of the loops and function values in it.
fn own_steps<'a>(body: &'a [Stmt], out: &mut Vec<(ExprId, &'a str, BinOp)>) {
    fn expr<'a>(e: &'a Expr, out: &mut Vec<(ExprId, &'a str, BinOp)>) {
        if matches!(e.kind, ExprKind::Lambda { .. }) {
            return;
        }
        if let ExprKind::Update { target, op, value, .. } = &e.kind
            && let ExprKind::Local(n) = &target.kind
            && matches!(value.kind, ExprKind::Int(_))
        {
            out.push((e.id, n, *op));
        }
        let mut stmts = Vec::new();
        let mut exprs = Vec::new();
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| expr(e, out));
        stmts.into_iter().for_each(|s| own_steps(std::slice::from_ref(s), out));
    }
    for s in body {
        if matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. }) {
            continue;
        }
        let mut stmts = Vec::new();
        let mut exprs = Vec::new();
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| expr(e, out));
        stmts.into_iter().for_each(|s| own_steps(std::slice::from_ref(s), out));
    }
}

/// The parts of a sum or a product.
#[derive(Default)]
struct Parts<'e> {
    /// Those that can be a `usize`.
    places: Vec<Place>,
    /// Whether another one is.
    length: bool,
    /// Whether another one is not.
    other: bool,
    /// The expressions in it that are worked out on their own.
    rest: Vec<&'e Expr>,
}

/// How many conversions each place asks for, as a `usize` and as what the program calls it.
struct Costs<'f, 'a> {
    find: &'f Find<'a>,
    possible: &'f HashSet<Place>,
    costs: HashMap<Place, (u32, u32)>,
}

impl Costs<'_, '_> {
    fn candidate(&self, m: &MethodKey, e: &Expr) -> Option<Place> {
        place(m, e).filter(|p| self.possible.contains(p))
    }

    fn as_size(&mut self, p: &Place) {
        self.costs.entry(p.clone()).or_default().0 += 1;
    }

    fn as_int(&mut self, p: &Place) {
        self.costs.entry(p.clone()).or_default().1 += 1;
    }

    fn parts<'e>(&self, m: &MethodKey, e: &'e Expr, out: &mut Parts<'e>) {
        match &e.kind {
            ExprKind::Int(_) => {}
            ExprKind::Binary {
                op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Rem | BinOp::Div | BinOp::And | BinOp::Shr,
                l,
                r,
            } => {
                self.parts(m, l, out);
                self.parts(m, r, out);
            }
            ExprKind::Cond { c, t, e } => {
                out.rest.push(c);
                self.parts(m, t, out);
                self.parts(m, e, out);
            }
            ExprKind::Op(name, args) => match name.as_str() {
                "len" | "array.len" | "str.len" => {
                    out.length = true;
                    out.rest.push(&args[0]);
                }
                "math.min" | "math.max" => args.iter().for_each(|a| self.parts(m, a, out)),
                _ => {
                    out.other = true;
                    out.rest.push(e);
                }
            },
            _ => match self.candidate(m, e) {
                Some(p) => out.places.push(p),
                None => {
                    out.other = true;
                    out.rest.push(e);
                }
            },
        }
    }

    fn parts_of<'e>(&self, m: &MethodKey, e: &'e Expr) -> Parts<'e> {
        let mut out = Parts::default();
        self.parts(m, e, &mut out);
        out
    }

    fn stmts(&mut self, m: &MethodKey, body: &[Stmt]) {
        for s in body {
            self.stmt(m, s);
        }
    }

    fn stmt(&mut self, m: &MethodKey, s: &Stmt) {
        if let StmtKind::Let { name, init: Some(e), ty: Type::I32 } = &s.kind {
            return self.flow(m, Place::Local(m.clone(), name.clone()), e);
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.value(m, e));
        stmts.into_iter().for_each(|s| self.stmt(m, s));
    }

    /// `e` where its own type is wanted.
    fn value(&mut self, m: &MethodKey, e: &Expr) {
        match &e.kind {
            ExprKind::Local(_) => {
                if let Some(p) = self.candidate(m, e) {
                    self.as_size(&p);
                }
                return;
            }
            ExprKind::Index { array, index } => {
                self.value(m, array);
                return self.position(m, index);
            }
            ExprKind::Op(name, args) => {
                let places: &[usize] = match name.as_str() {
                    "list.get" | "list.set" | "str.char_at" | "list.remove_at" | "list.swap_remove"
                    | "str.sub_from" | "sb.set_char" | "sb.delete_at" | "list.insert" | "str.repeat"
                    | "sb.insert" | "sb.set_len" => &[1],
                    "str.sub" | "list.swap" | "sb.delete" | "sb.replace" | "list.sub"
                    | "array.fill_range" | "array.copy_range" => &[1, 2],
                    "array.copy" => &[1, 3, 4],
                    "array.copy_of" => &[1],
                    _ => &[],
                };
                let printed =
                    name == "text" || name.starts_with("out.print") || name.starts_with("err.print");
                for (i, a) in args.iter().enumerate() {
                    if places.contains(&i) {
                        self.position(m, a);
                    } else if !printed || self.candidate(m, a).is_none() {
                        self.value(m, a);
                    }
                }
                return;
            }
            ExprKind::Concat(parts) => {
                for p in parts {
                    if self.candidate(m, p).is_none() {
                        self.value(m, p);
                    }
                }
                return;
            }
            ExprKind::Cast(inner) if e.ty == Type::Index && inner.ty == Type::I32 => {
                return self.position(m, inner);
            }
            ExprKind::Cast(inner) if matches!(e.ty, Type::I64 | Type::F64 | Type::F32) => {
                if self.candidate(m, inner).is_none() {
                    self.value(m, inner);
                }
                return;
            }
            ExprKind::NewArray(dims) => return dims.iter().for_each(|d| self.position(m, d)),
            ExprKind::Binary {
                op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne,
                l,
                r,
            } if l.ty == Type::I32 && r.ty == Type::I32 => {
                let s = Scope { find: self.find, method: m };
                if s.sum(l).is_some() && s.sum(r).is_some() || s.fits(l) && s.fits(r) {
                    let (a, b) = (self.parts_of(m, l), self.parts_of(m, r));
                    for (own, other) in [(&a, &b), (&b, &a)] {
                        for p in &own.places {
                            let size = |q: &Place| self.find.known.size.contains(q);
                            if other.length || other.places.iter().any(size) {
                                self.as_int(p);
                            } else if other.other || !other.places.is_empty() {
                                self.as_size(p);
                            }
                        }
                    }
                    return a.rest.into_iter().chain(b.rest).for_each(|e| self.value(m, e));
                }
            }
            ExprKind::Assign { target, value } => {
                if let ExprKind::Local(_) = &target.kind {
                    return match place(m, target) {
                        Some(p) if target.ty == Type::I32 => self.flow(m, p, value),
                        _ => self.value(m, value),
                    };
                }
            }
            ExprKind::Update { target, value, .. } if matches!(target.kind, ExprKind::Local(_)) => {
                return self.value(m, value);
            }
            ExprKind::Call { class, method, args, direct, recv, .. } => {
                if let Some(r) = recv {
                    self.value(m, r);
                }
                let Some(to) = self.find.targets(class, method, *direct).into_iter().next() else { return };
                let Some(callee) = self.find.p.methods.get(&to) else { return };
                for (a, p) in args.iter().zip(&callee.params) {
                    if p.ty == Type::I32 {
                        self.flow(m, Place::Local(to.clone(), p.name.clone()), a);
                    } else {
                        self.value(m, a);
                    }
                }
                return;
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.value(m, e));
        stmts.into_iter().for_each(|s| self.stmt(m, s));
    }

    /// `e` where Rust wants a `usize`.
    fn position(&mut self, m: &MethodKey, e: &Expr) {
        if let ExprKind::Update { target, .. } = &e.kind
            && let Some(p) = self.candidate(m, target)
        {
            return self.as_int(&p);
        }
        let s = Scope { find: self.find, method: m };
        if s.indexes(e) {
            let parts = self.parts_of(m, e);
            parts.places.iter().for_each(|p| self.as_int(p));
            return parts.rest.into_iter().for_each(|e| self.value(m, e));
        }
        self.value(m, e);
    }

    /// `e` becomes the value of `to`.
    fn flow(&mut self, m: &MethodKey, to: Place, e: &Expr) {
        let s = Scope { find: self.find, method: m };
        let to_size = self.find.known.size.contains(&to);
        if matches!(e.kind, ExprKind::Int(_)) {
            return;
        }
        if s.indexes(e) {
            let parts = self.parts_of(m, e);
            for p in &parts.places {
                if to_size { self.as_int(p) } else { self.as_size(p) }
            }
            if self.possible.contains(&to) {
                if parts.length || parts.places.iter().any(|p| self.find.known.size.contains(p)) {
                    self.as_int(&to);
                } else if parts.other || !parts.places.is_empty() {
                    self.as_size(&to);
                }
            }
            return parts.rest.into_iter().for_each(|e| self.value(m, e));
        }
        if self.possible.contains(&to) {
            self.as_size(&to);
        }
        self.value(m, e);
    }
}
