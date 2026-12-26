//! Numbers that are only ever 0 or 1, and that are only asked which of the two: a program that was
//! C once says `int water(..) { return blocked ? 1 : 0; }` and `if ((water(x, y) & 1) != 0)`. In Rust
//! each of them is a `bool`.
//!
//! A number that something counts, prints or finds a place with stays one, and so does all that gets
//! its value from it or gives it one. Where nothing says that the two mean no and yes, they can as well
//! be two players: those stay, too.

use crate::dissolve::{Numbers, is_fixed};
use crate::infer::Facts;
use crate::ir::*;
use crate::passed::known_name;
use crate::sentinels::{Names, Place};
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// The program with truth values in place of such numbers, or `None` where it has none.
pub fn improve(p: &Closed, _: &Facts) -> Option<Closed> {
    let names = Names::new(p);
    let mut flow = Flow::new(p, &names);
    flow.program();
    let truths = flow.truths();
    if truths.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut w = Writer {
        names: &names,
        truths: &truths,
        numbers: Numbers::take(&mut out),
        method: MethodKey::default(),
        inner: false,
    };
    for (name, c) in &mut out.classes {
        for f in &mut c.fields {
            w.typed(&mut f.ty, &Place::Field(name.clone(), f.name.clone()));
        }
    }
    for s in &mut out.statics {
        let place = Place::Field(s.class.clone(), s.name.clone());
        w.typed(&mut s.ty, &place);
        s.init.iter_mut().for_each(|e| w.value(e, &place));
    }
    for (k, m) in &mut out.methods {
        w.method.clone_from(k);
        for x in &mut m.params {
            w.typed(&mut x.ty, &names.local(k, &x.name));
        }
        w.typed(&mut m.ret, &Place::Result(names.group(k)));
        w.stmts(m.body.as_deref_mut().unwrap_or_default());
    }
    w.numbers.give_back(&mut out);
    out.settle();
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// The number that a bit is taken of: `x` of `x & 1`.
fn masked(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Binary { op: BinOp::And, l, r } if matches!(r.kind, ExprKind::Int(1)) => Some(l),
        _ => None,
    }
}

/// What a comparison asks of the number on its left: `x != 0`, `x < 1`, whether it is 1.
fn asks(op: BinOp, r: &Expr) -> Option<bool> {
    let ExprKind::Int(n @ (0 | 1)) = r.kind else { return None };
    match (op, n) {
        (BinOp::Eq, n) => Some(n == 1),
        (BinOp::Ne, n) => Some(n == 0),
        (BinOp::Gt, 0) | (BinOp::Ge, 1) => Some(true),
        (BinOp::Le, 0) | (BinOp::Lt, 1) => Some(false),
        _ => None,
    }
}

/// Whether objects come out of a text, or go into one, by the types of their fields.
fn reads_or_writes_whole(p: &Closed) -> bool {
    let mut found = false;
    for m in p.methods.values() {
        let mut see = |e: &Expr| {
            found |= matches!(&e.kind, ExprKind::Op(op, _)
                if matches!(op.as_str(), "json.read" | "json.of" | "json.text" | "json.pretty"));
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    found
}

/// What a value that can be a truth value is made of.
#[derive(Default)]
struct Made<'a> {
    /// The places that it is read from.
    places: Vec<Place>,
    /// Those that only a bit is taken of.
    masked: Vec<Place>,
    /// What else runs for it.
    rest: Vec<&'a Expr>,
    /// Something says that it means yes or no.
    says: bool,
}

struct Flow<'a> {
    p: &'a Closed,
    names: &'a Names<'a>,
    /// The places of whole numbers.
    known: HashSet<Place>,
    bad: HashSet<Place>,
    /// Places that hold the same kind of value.
    alike: Vec<(Place, Place)>,
    /// What has to be a truth value for the second one to be one.
    needs: Vec<(Place, Place)>,
    /// Those that something says yes or no of.
    said: HashSet<Place>,
    /// The results that a call in the program asks for.
    called: HashSet<Place>,
}

impl<'a> Flow<'a> {
    fn new(p: &'a Closed, names: &'a Names<'a>) -> Flow<'a> {
        Flow {
            p,
            names,
            known: HashSet::new(),
            bad: HashSet::new(),
            alike: Vec::new(),
            needs: Vec::new(),
            said: HashSet::new(),
            called: HashSet::new(),
        }
    }

    fn has(&mut self, place: Place, ty: &Type) {
        if ty.is_int() {
            self.known.insert(place);
        } else {
            self.bad.insert(place);
        }
    }

    fn program(&mut self) {
        let p = self.p;
        for (name, c) in &p.classes {
            // A constant with a name stays the number that it is.
            for f in c.fields.iter().filter(|f| !(f.is_static && f.is_final)) {
                self.has(Place::Field(name.clone(), f.name.clone()), &f.ty);
            }
            for constant in &c.constants {
                self.opens(&(constant.class.as_ref().unwrap_or(name).clone(), constant.ctor.clone()));
            }
        }
        if reads_or_writes_whole(p) {
            self.bad.extend(self.known.iter().cloned());
        }
        let nobody = MethodKey::default();
        for s in &p.statics {
            let place = Place::Field(s.class.clone(), s.name.clone());
            if s.is_final {
                self.bad.insert(place.clone());
            }
            self.has(place.clone(), &s.ty);
            if let Some(e) = &s.init {
                self.flows(&nobody, e, &place);
            }
        }
        for (k, m) in &p.methods {
            for x in &m.params {
                self.has(self.names.local(k, &x.name), &x.ty);
            }
            self.has(Place::Result(self.names.group(k)), &m.ret);
            if known_name(&k.1) || is_fixed(p, k) {
                self.opens(k);
            }
            self.stmts(k, m.body.as_deref().unwrap_or_default(), false);
        }
    }

    /// The places that hold truth values.
    fn truths(mut self) -> HashSet<Place> {
        let results = self.known.iter().filter(|p| matches!(p, Place::Result(_)));
        let odd: Vec<Place> = results.filter(|p| !self.called.contains(*p)).cloned().collect();
        self.bad.extend(odd);
        loop {
            let mut work: Vec<Place> = self.bad.iter().cloned().collect();
            let mut next: HashMap<&Place, Vec<&Place>> = HashMap::new();
            for (a, b) in &self.alike {
                next.entry(a).or_default().push(b);
                next.entry(b).or_default().push(a);
            }
            for (a, b) in &self.needs {
                next.entry(a).or_default().push(b);
            }
            while let Some(p) = work.pop() {
                for q in next.get(&p).into_iter().flatten() {
                    if self.bad.insert((*q).clone()) {
                        work.push((*q).clone());
                    }
                }
            }
            // What is alike to one that means yes or no means it, too.
            let mut work: Vec<Place> = self.said.iter().cloned().collect();
            let mut said = self.said.clone();
            let mut beside: HashMap<&Place, Vec<&Place>> = HashMap::new();
            for (a, b) in &self.alike {
                beside.entry(a).or_default().push(b);
                beside.entry(b).or_default().push(a);
            }
            while let Some(p) = work.pop() {
                for q in beside.get(&p).into_iter().flatten() {
                    if said.insert((*q).clone()) {
                        work.push((*q).clone());
                    }
                }
            }
            let left: HashSet<Place> = self.known.difference(&self.bad).cloned().collect();
            let mute: Vec<Place> = left.difference(&said).cloned().collect();
            if mute.is_empty() {
                return left;
            }
            self.bad.extend(mute);
        }
    }

    /// Something else calls the method, too.
    fn opens(&mut self, k: &MethodKey) {
        let group = self.names.group(k);
        let most = self.p.methods.iter().filter(|(m, _)| self.names.group(m) == group);
        let most = most.map(|(_, m)| m.params.len()).max().unwrap_or(0);
        self.bad.extend((0..most).map(|i| Place::Param(group.clone(), i)));
        self.bad.insert(Place::Result(group));
    }

    fn place(&self, k: &MethodKey, e: &Expr) -> Option<Place> {
        self.names.place(k, e).filter(|_| {
            e.ty.is_int() && !matches!(&e.kind, ExprKind::Assign { target, .. } if self.is_element(target))
        })
    }

    fn is_element(&self, target: &Expr) -> bool {
        matches!(target.kind, ExprKind::Index { .. })
    }

    /// Whether the value can be a truth value, and what it is made of.
    fn made(&self, k: &MethodKey, e: &'a Expr, out: &mut Made<'a>) -> bool {
        if !e.ty.is_int() {
            return false;
        }
        if let Some(of) = masked(e) {
            out.masked.extend(self.place(k, of));
            out.rest.push(of);
            out.says = true;
            return true;
        }
        match &e.kind {
            ExprKind::Int(0 | 1) => true,
            ExprKind::Cast(inner) => self.made(k, inner, out),
            ExprKind::Cond { c, t, e } => {
                out.rest.push(c);
                let written = |e: &Expr| matches!(e.kind, ExprKind::Int(_));
                out.says |= written(t) && written(e);
                self.made(k, t, out) && self.made(k, e, out)
            }
            ExprKind::Binary { op: BinOp::And | BinOp::Or, l, r } => {
                self.made(k, l, out) && self.made(k, r, out)
            }
            _ => match self.place(k, e) {
                Some(place) => {
                    out.places.push(place);
                    out.rest.push(e);
                    true
                }
                None => false,
            },
        }
    }

    /// What is around the value takes it for a truth value: that joins what it is made of, and `to`,
    /// where it goes.
    fn joined(&mut self, k: &MethodKey, made: Made<'a>, to: Option<&Place>) {
        let mut all: Vec<Place> = made.places;
        all.extend(to.cloned());
        self.alike.extend(all.windows(2).map(|w| (w[0].clone(), w[1].clone())));
        if let Some(first) = all.first() {
            self.needs.extend(made.masked.iter().map(|m| (first.clone(), m.clone())));
        }
        if made.says {
            self.said.extend(all.iter().chain(&made.masked).cloned());
        }
        made.rest.into_iter().for_each(|e| self.expr(k, e, false));
    }

    fn flows(&mut self, k: &MethodKey, e: &'a Expr, to: &Place) {
        let mut made = Made::default();
        if self.made(k, e, &mut made) {
            self.joined(k, made, Some(to));
        } else {
            if e.ty.is_int() {
                self.bad.insert(to.clone());
            }
            self.expr(k, e, true);
        }
    }

    fn stmts(&mut self, k: &MethodKey, body: &'a [Stmt], inner: bool) {
        body.iter().for_each(|s| self.stmt(k, s, inner));
    }

    fn stmt(&mut self, k: &MethodKey, s: &'a Stmt, inner: bool) {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                let place = self.names.local(k, name);
                self.has(place.clone(), ty);
                if let Some(e) = init {
                    self.flows(k, e, &place);
                }
            }
            StmtKind::Expr(e) => self.expr(k, e, false),
            StmtKind::Return(Some(e)) if !inner => {
                self.flows(k, e, &Place::Result(self.names.group(k)));
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                self.given(k, &(c.clone(), ctor.clone()), args);
            }
            _ => {
                if let StmtKind::Each { name, .. } = &s.kind {
                    self.bad.insert(self.names.local(k, name));
                }
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(k, e, true));
                stmts.into_iter().for_each(|s| self.stmt(k, s, inner));
            }
        }
    }

    fn given(&mut self, k: &MethodKey, to: &MethodKey, args: &'a [Expr]) {
        let group = self.names.group(to);
        for (i, a) in args.iter().enumerate() {
            self.flows(k, a, &Place::Param(group.clone(), i));
        }
    }

    /// `away`: what is around it takes its value for a number.
    fn expr(&mut self, k: &MethodKey, e: &'a Expr, away: bool) {
        if away && let Some(place) = self.place(k, e) {
            self.bad.insert(place);
        }
        match &e.kind {
            ExprKind::Assign { target, value } if let Some(place) = self.place(k, target) => {
                self.flows(k, value, &place);
                children(target, &mut |e| self.expr(k, e, true), &mut |_| {});
            }
            ExprKind::Update { target, op, value, .. } if let Some(place) = self.place(k, target) => {
                if matches!(op, BinOp::And | BinOp::Or) && !away {
                    self.flows(k, value, &place);
                } else {
                    self.bad.insert(place);
                    self.expr(k, value, true);
                }
                children(target, &mut |e| self.expr(k, e, true), &mut |_| {});
            }
            ExprKind::Binary { op, l, r } if l.ty.is_int() && r.ty.is_int() => {
                let mut made = Made::default();
                if let Some(one) = asks(*op, r)
                    && self.made(k, l, &mut made)
                {
                    made.says |= *op == BinOp::Ne && one;
                    return self.joined(k, made, None);
                }
                let mut made = Made::default();
                if matches!(op, BinOp::Eq | BinOp::Ne)
                    && self.made(k, l, &mut made)
                    && self.made(k, r, &mut made)
                {
                    return self.joined(k, made, None);
                }
                self.expr(k, l, true);
                self.expr(k, r, true);
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                let to = (class.clone(), method.clone());
                self.called.insert(Place::Result(self.names.group(&to)));
                recv.iter().for_each(|e| self.expr(k, e, true));
                self.given(k, &to, args);
            }
            ExprKind::New { ctor, args } if let Type::Class(c, _) = &e.ty => {
                self.given(k, &(c.clone(), ctor.clone()), args);
            }
            ExprKind::Lambda { params, body, method } => {
                params.iter().for_each(|x| _ = self.bad.insert(self.names.local(k, &x.name)));
                if let (Some(method), Type::Class(c, _)) = (method, &e.ty) {
                    self.opens(&(c.clone(), method.clone()));
                }
                self.stmts(k, body, true);
            }
            _ => {
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(k, e, true));
                // What an arm or a function value gives goes where it is not followed.
                stmts.into_iter().for_each(|s| self.stmt(k, s, true));
            }
        }
    }
}

struct Writer<'a> {
    names: &'a Names<'a>,
    truths: &'a HashSet<Place>,
    numbers: Numbers,
    method: MethodKey,
    /// Inside a function value.
    inner: bool,
}

impl Writer<'_> {
    fn typed(&self, ty: &mut Type, place: &Place) {
        if self.truths.contains(place) {
            *ty = Type::Bool;
        }
    }

    fn holds(&self, e: &Expr) -> bool {
        self.names.place(&self.method, e).is_some_and(|p| self.truths.contains(&p))
    }

    /// Whether a truth value is a part of the value.
    fn part(&self, e: &Expr) -> bool {
        if let Some(of) = masked(e) {
            return self.holds(of);
        }
        match &e.kind {
            ExprKind::Cast(inner) => self.part(inner),
            ExprKind::Cond { t, e, .. } => self.part(t) || self.part(e),
            ExprKind::Binary { op: BinOp::And | BinOp::Or, l, r } => self.part(l) || self.part(r),
            _ => self.holds(e),
        }
    }

    fn new(&mut self, line: u32, kind: ExprKind) -> Expr {
        Expr { id: self.numbers.id(), ty: Type::Bool, line, kind }
    }

    fn not(&mut self, e: Expr) -> Expr {
        let mut out = crate::tidy::not(&e);
        self.numbers.renew(&mut out);
        out
    }

    /// A value that goes to the place.
    fn value(&mut self, e: &mut Expr, to: &Place) {
        if self.truths.contains(to) { self.truth(e) } else { self.expr(e) }
    }

    /// The number as a truth value.
    fn truth(&mut self, e: &mut Expr) {
        let line = e.line;
        if let Some(of) = masked(e) {
            if self.holds(of) {
                let ExprKind::Binary { l, .. } = &mut e.kind else { return };
                let mut of = (**l).clone();
                self.expr(&mut of);
                of.ty = Type::Bool;
                *e = of;
            } else {
                self.expr(e);
                let nothing = Expr { id: self.numbers.id(), ty: e.ty.clone(), line, kind: ExprKind::Int(0) };
                let (l, r) = (Box::new(e.clone()), Box::new(nothing));
                *e = self.new(line, ExprKind::Binary { op: BinOp::Ne, l, r });
            }
            return;
        }
        match &mut e.kind {
            ExprKind::Int(n) => *e = self.new(line, ExprKind::Bool(*n == 1)),
            ExprKind::Cast(inner) => {
                self.truth(inner);
                *e = (**inner).clone();
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                self.truth(t);
                self.truth(other);
                let (c, t, other) = ((**c).clone(), (**t).clone(), (**other).clone());
                *e = self.choice(line, c, t, other);
            }
            ExprKind::Binary { l, r, .. } => {
                self.truth(l);
                self.truth(r);
                e.ty = Type::Bool;
            }
            _ => {
                self.expr(e);
                e.ty = Type::Bool;
            }
        }
    }

    /// `if c { t } else { e }` of truth values.
    fn choice(&mut self, line: u32, c: Expr, t: Expr, e: Expr) -> Expr {
        let known = |e: &Expr| if let ExprKind::Bool(b) = e.kind { Some(b) } else { None };
        let (and, l, r) = match (known(&t), known(&e)) {
            (Some(true), Some(false)) => return c,
            (Some(false), Some(true)) => return self.not(c),
            (Some(true), _) => (false, c, e),
            (Some(false), _) => (true, self.not(c), e),
            (_, Some(false)) => (true, c, t),
            (_, Some(true)) => (false, self.not(c), t),
            _ => {
                let (c, t, e) = (Box::new(c), Box::new(t), Box::new(e));
                return self.new(line, ExprKind::Cond { c, t, e });
            }
        };
        self.new(line, ExprKind::Logic { and, l: Box::new(l), r: Box::new(r) })
    }

    fn stmts(&mut self, body: &mut [Stmt]) {
        body.iter_mut().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                let place = self.names.local(&self.method, name);
                self.typed(ty, &place);
                init.iter_mut().for_each(|e| self.value(e, &place));
            }
            StmtKind::Return(Some(e)) if !self.inner => {
                self.value(e, &Place::Result(self.names.group(&self.method)));
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                self.given(&(c.clone(), ctor.clone()), args);
            }
            _ => {
                own_exprs(s, &mut |e| self.expr(e));
                let inner = self.inner;
                own_bodies(s, &mut |body| self.stmts(body));
                self.inner = inner;
            }
        }
    }

    fn given(&mut self, to: &MethodKey, args: &mut [Expr]) {
        let group = self.names.group(to);
        for (i, a) in args.iter_mut().enumerate() {
            self.value(a, &Place::Param(group.clone(), i));
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        let line = e.line;
        match &mut e.kind {
            ExprKind::Assign { target, value } if self.holds(target) => {
                self.expr(target);
                target.ty = Type::Bool;
                self.truth(value);
                e.ty = Type::Bool;
            }
            ExprKind::Update { target, value, at, .. } if self.holds(target) => {
                self.expr(target);
                target.ty = Type::Bool;
                self.truth(value);
                *at = Type::Bool;
                e.ty = Type::Bool;
            }
            ExprKind::Binary { op, l, r } if self.part(l) || self.part(r) => {
                self.truth(l);
                if let Some(one) = asks(*op, r) {
                    let l = (**l).clone();
                    *e = if one { l } else { self.not(l) };
                } else {
                    self.truth(r);
                }
                debug_assert_eq!(line, e.line);
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                let to = (class.clone(), method.clone());
                recv.iter_mut().for_each(|e| self.expr(e));
                self.given(&to, args);
                if self.truths.contains(&Place::Result(self.names.group(&to))) {
                    e.ty = Type::Bool;
                }
            }
            ExprKind::New { ctor, args } if let Type::Class(c, _) = &e.ty => {
                self.given(&(c.clone(), ctor.clone()), args);
            }
            _ => {
                let held = self.holds(e);
                let was = std::mem::replace(&mut self.inner, true);
                let w = std::cell::RefCell::new(&mut *self);
                children_mut(e, &mut |e| w.borrow_mut().expr(e), &mut |body| w.borrow_mut().stmts(body));
                self.inner = was;
                if held {
                    e.ty = Type::Bool;
                }
            }
        }
    }
}
