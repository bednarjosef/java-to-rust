//! What whole numbers are at least, each where it stands, in a program that stops when one leaves
//! its range. There a sum of two numbers that are not negative is not negative either. In a language
//! whose positions below 0 count from the end, this is what tells the ones that do from the others.
//!
//! Every place (a local, a parameter, a field, what a method gives) is at least the least of all
//! that flows into it. A test says more, up to the next assignment of what it is about.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// All that matters is whether a number is negative, 0, 1 or more than that; and -1, which a test
/// compares with or one is added to.
const MOST: i64 = 2;
/// Nothing is known.
const ANY: i64 = i64::MIN;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Local(MethodKey, String),
    Field(String, String),
    Static(String, String),
    Return(MethodKey),
}

/// What the locals are at least here, where that is more than what is known everywhere.
type Here = HashMap<String, i64>;

/// What an element is at least, or each of its parts if it is a tuple.
#[derive(Clone)]
struct Item {
    least: i64,
    parts: Vec<Item>,
}

struct Find<'a> {
    p: &'a Closed,
    least: HashMap<Place, i64>,
    items: HashMap<(MethodKey, String), Item>,
    given: HashSet<Place>,
    natural: HashSet<ExprId>,
    /// Places that something reads and nothing has been seen to flow into.
    unset: RefCell<HashSet<Place>>,
    changed: bool,
}

/// The expressions that are never negative where they stand.
pub fn find(p: &Closed) -> HashSet<ExprId> {
    if !p.traps {
        return HashSet::new();
    }
    let mut f = Find {
        p,
        least: HashMap::new(),
        items: HashMap::new(),
        given: HashSet::new(),
        natural: HashSet::new(),
        unset: RefCell::default(),
        changed: true,
    };
    let mut round = 0;
    while f.changed {
        f.changed = false;
        f.natural.clear();
        f.pass();
        // What a function value or the library calls gets anything.
        for (k, m) in p.methods.iter().filter(|_| round > 0) {
            for x in &m.params {
                let place = Place::Local(k.clone(), x.name.clone());
                if !f.given.contains(&place) {
                    f.meet(place, ANY);
                }
            }
        }
        f.changed |= round == 0;
        if !f.changed {
            for place in f.unset.take() {
                f.meet(place, ANY);
            }
        }
        f.unset.take();
        round += 1;
    }
    f.natural
}

impl<'a> Find<'a> {
    fn pass(&mut self) {
        for s in &self.p.statics {
            if let Some(e) = &s.init {
                let from = (s.class.clone(), format!("static {}", s.name));
                let least = self.expr(&from, e, &mut Here::new());
                self.meet(Place::Static(s.class.clone(), s.name.clone()), least);
            }
        }
        for (name, c) in &self.p.classes {
            for k in &c.constants {
                let from = (name.clone(), format!("constant {}", k.name));
                self.arguments(&from, &(name.clone(), k.ctor.clone()), &k.args, &mut Here::new());
            }
        }
        for (k, m) in &self.p.methods {
            self.stmts(k, m.body.as_deref().unwrap_or_default(), &mut Here::new());
        }
    }

    fn meet(&mut self, place: Place, least: i64) {
        let least = clamp(least);
        let now = self.least.get(&place).copied().unwrap_or(i64::MAX);
        if least < now {
            self.least.insert(place, least);
            self.changed = true;
        }
    }

    /// Of a place that nothing has flowed into yet, anything holds.
    fn known(&self, place: &Place) -> i64 {
        self.least.get(place).copied().unwrap_or_else(|| {
            self.unset.borrow_mut().insert(place.clone());
            MOST
        })
    }

    fn targets(&self, class: &str, method: &str, direct: bool) -> Vec<MethodKey> {
        if direct {
            return vec![(class.to_string(), method.to_string())];
        }
        self.p.targets(class, method).into_iter().map(|(_, owner)| (owner, method.to_string())).collect()
    }

    fn arguments(&mut self, m: &MethodKey, to: &MethodKey, args: &'a [Expr], here: &mut Here) {
        let known: Vec<i64> = args.iter().map(|a| self.expr(m, a, here)).collect();
        self.give(to, &known);
    }

    fn give(&mut self, to: &MethodKey, args: &[i64]) {
        let Some(method) = self.p.methods.get(to) else { return };
        for (least, p) in args.iter().zip(&method.params) {
            let place = Place::Local(to.clone(), p.name.clone());
            self.given.insert(place.clone());
            self.meet(place, *least);
        }
    }

    // ---- statements

    /// Whether what comes after the statements is reached from their end.
    fn stmts(&mut self, m: &MethodKey, body: &'a [Stmt], here: &mut Here) -> bool {
        body.iter().all(|s| self.stmt(m, s, here))
    }

    fn stmt(&mut self, m: &MethodKey, s: &'a Stmt, here: &mut Here) -> bool {
        match &s.kind {
            StmtKind::Let { name, init, .. } => {
                if let Some(e) = init {
                    let least = self.expr(m, e, here);
                    self.assign(m, name, least, here);
                }
            }
            StmtKind::Expr(e) => {
                self.expr(m, e, here);
            }
            StmtKind::If { c, t, e } => {
                self.expr(m, c, here);
                let mut other = here.clone();
                self.assume(m, c, true, here);
                self.assume(m, c, false, &mut other);
                match (self.stmts(m, t, here), self.stmts(m, e, &mut other)) {
                    (true, true) => {
                        here.retain(|n, least| {
                            *least = (*least).min(other.get(n).copied().unwrap_or(ANY));
                            *least > ANY
                        });
                    }
                    (false, true) => *here = other,
                    (went_on, _) => return went_on,
                }
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                forget(here, body);
                forget(here, update);
                let mut inside = here.clone();
                if let Some(c) = cond {
                    self.expr(m, c, here);
                    if !after {
                        self.assume(m, c, true, &mut inside);
                    }
                }
                let mut next = inside.clone();
                self.stmts(m, body, &mut inside);
                // A `continue` comes here from anywhere in the body.
                forget(&mut next, body);
                self.stmts(m, update, &mut next);
            }
            StmtKind::Each { name, over, body, .. } => {
                self.expr(m, over, here);
                let mut item = self.item_of(m, over, here);
                if assigns(body, name) {
                    item.parts.clear();
                }
                forget(here, body);
                let mut inside = here.clone();
                self.bind(m, name, item, &mut inside);
                self.stmts(m, body, &mut inside);
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    let least = self.expr(m, e, here);
                    self.meet(Place::Return(m.clone()), least);
                }
                return false;
            }
            StmtKind::Throw(e) => {
                self.expr(m, e, here);
                return false;
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => return false,
            StmtKind::Block(body) => return self.stmts(m, body, here),
            StmtKind::Labeled { body, .. } => {
                self.stmts(m, body, &mut here.clone());
                forget(here, body);
            }
            StmtKind::Try { resources, body, catches, last } => {
                let mut inside = here.clone();
                for r in resources {
                    self.expr(m, &r.init, &mut inside);
                    self.expr(m, &r.close, &mut inside);
                }
                self.stmts(m, body, &mut inside);
                forget(here, body);
                for c in catches {
                    self.stmts(m, &c.body, &mut here.clone());
                }
                catches.iter().for_each(|c| forget(here, &c.body));
                return self.stmts(m, last, here);
            }
            StmtKind::Construct { on, ctor, args } => {
                if let Type::Class(c, _) = on {
                    self.arguments(m, &(c.clone(), ctor.clone()), args, here);
                }
            }
            StmtKind::Yield(e) => {
                self.expr(m, e, here);
            }
            StmtKind::Fields => {}
        }
        true
    }

    fn assign(&mut self, m: &MethodKey, name: &str, least: i64, here: &mut Here) {
        self.meet(Place::Local(m.clone(), name.to_string()), least);
        here.insert(name.to_string(), clamp(least));
    }

    fn bind(&mut self, m: &MethodKey, name: &str, item: Item, here: &mut Here) {
        self.assign(m, name, item.least, here);
        self.items.insert((m.clone(), name.to_string()), item);
    }

    fn pattern(&mut self, m: &MethodKey, p: &Pat) {
        match p {
            Pat::Type { bind: Some(n), .. } => self.meet(Place::Local(m.clone(), n.clone()), ANY),
            Pat::Record { subs, .. } => subs.iter().for_each(|p| self.pattern(m, p)),
            _ => {}
        }
    }

    // ---- values

    /// What `e` is at least; notes that of all numbers in it.
    fn expr(&mut self, m: &MethodKey, e: &'a Expr, here: &mut Here) -> i64 {
        match &e.kind {
            ExprKind::Logic { and, l, r } => {
                self.expr(m, l, here);
                let mut then = here.clone();
                self.assume(m, l, *and, &mut then);
                self.expr(m, r, &mut then);
                forget_in(here, r);
            }
            ExprKind::Cond { c, t, e } => {
                self.expr(m, c, here);
                for (e, holds) in [(t, true), (e, false)] {
                    let mut then = here.clone();
                    self.assume(m, c, holds, &mut then);
                    self.expr(m, e, &mut then);
                }
                forget_in(here, t);
                forget_in(here, e);
            }
            ExprKind::Assign { target, value } => {
                self.parts(m, target, here);
                let least = self.expr(m, value, here);
                self.store(m, target, least, here);
            }
            ExprKind::Update { target, op, value, .. } => {
                let before = self.expr(m, target, here);
                self.expr(m, value, here);
                let after = self.result(m, *op, before, value, here);
                self.store(m, target, after, here);
                if e.ty == Type::I64 && before.min(after) >= 0 {
                    self.natural.insert(e.id);
                }
                return before.min(after);
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                if let Some(r) = recv {
                    self.expr(m, r, here);
                }
                let known: Vec<i64> = args.iter().map(|a| self.expr(m, a, here)).collect();
                for to in self.targets(class, method, *direct) {
                    self.give(&to, &known);
                }
            }
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    self.arguments(m, &(c.clone(), ctor.clone()), args, here);
                }
            }
            ExprKind::Op(name, args) if !args.is_empty() && name.starts_with("stream.") => {
                self.expr(m, &args[0], here);
                let item = self.item_of(m, &args[0], here);
                for a in &args[1..] {
                    match &a.kind {
                        // It is called here and now, with the elements.
                        ExprKind::Lambda { params, body, .. } if params.len() == 1 => {
                            let mut inside = here.clone();
                            self.bind(m, &params[0].name, item.clone(), &mut inside);
                            self.stmts(m, body, &mut inside);
                        }
                        _ => {
                            self.expr(m, a, here);
                        }
                    }
                }
            }
            ExprKind::Match { arms, .. } => {
                for p in arms.iter().flat_map(|a| &a.pats) {
                    self.pattern(m, p);
                }
                self.parts(m, e, here);
                here.clear();
            }
            ExprKind::Lambda { params, body, .. } => {
                // It is called at any time, so only what always holds is known of the locals.
                let mut inside = Here::new();
                for p in params {
                    self.bind(m, &p.name, Item { least: ANY, parts: Vec::new() }, &mut inside);
                }
                self.stmts(m, body, &mut inside);
            }
            _ => self.parts(m, e, here),
        }
        let least = self.look(m, e, here);
        if e.ty == Type::I64 && least >= 0 {
            self.natural.insert(e.id);
        }
        least
    }

    fn parts(&mut self, m: &MethodKey, e: &'a Expr, here: &mut Here) {
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| {
            self.expr(m, e, here);
        });
        stmts.into_iter().for_each(|s| {
            self.stmt(m, s, &mut Here::new());
        });
    }

    fn store(&mut self, m: &MethodKey, target: &Expr, least: i64, here: &mut Here) {
        match &target.kind {
            ExprKind::Local(n) => self.assign(m, n, least, here),
            ExprKind::Field { class, name, .. } => {
                self.meet(Place::Field(class.clone(), name.clone()), least);
            }
            ExprKind::Static { class, name } => {
                self.meet(Place::Static(class.clone(), name.clone()), least);
            }
            _ => {}
        }
    }

    /// What `e` is at least, by what is known so far.
    fn look(&self, m: &MethodKey, e: &Expr, here: &Here) -> i64 {
        match &e.kind {
            // Where the number is needed, its lack is a failure.
            ExprKind::Null => MOST,
            ExprKind::Int(n) => clamp(*n),
            ExprKind::Local(n) => {
                let all = self.known(&Place::Local(m.clone(), n.clone()));
                here.get(n).map_or(all, |least| all.max(*least))
            }
            ExprKind::Field { class, name, .. } => self.known(&Place::Field(class.clone(), name.clone())),
            ExprKind::Static { class, name } => self.known(&Place::Static(class.clone(), name.clone())),
            ExprKind::Call { class, method, direct, .. } => {
                let of = self.targets(class, method, *direct);
                of.into_iter().map(|k| self.known(&Place::Return(k))).min().unwrap_or(ANY)
            }
            ExprKind::Assign { value, .. } => self.look(m, value, here),
            ExprKind::Cast(inner) if inner.ty == e.ty => self.look(m, inner, here),
            ExprKind::Cond { c, t, e } => {
                let (mut yes, mut no) = (here.clone(), here.clone());
                self.assume(m, c, true, &mut yes);
                self.assume(m, c, false, &mut no);
                self.look(m, t, &yes).min(self.look(m, e, &no))
            }
            ExprKind::Binary { op, l, r } if e.ty == Type::I64 => {
                self.result(m, *op, self.look(m, l, here), r, here)
            }
            ExprKind::Op(name, args) => {
                let of = |i: usize| self.look(m, &args[i], here);
                match name.as_str() {
                    "len" | "array.len" | "str.len" | "math.abs" | "int.gcd" | "int.root"
                    | "stream.count" | "list.count" | "list.place_of" | "str.place_of"
                    | "str.occurrences" | "char.code" => 0,
                    "math.max" => of(0).max(of(1)),
                    "math.min" => of(0).min(of(1)),
                    "non_null" => of(0),
                    "or_else" => of(0).min(of(1)),
                    // What is left has the sign of the divisor, which is not 0.
                    "int.floor_mod" if of(1) >= 0 => 0,
                    "int.floor_div" if of(0) >= 0 && of(1) >= 0 => 0,
                    "int.shr" if of(0) >= 0 => 0,
                    "int.shl" if of(0) >= 0 => of(0),
                    "int.power" if of(0) >= 0 => 0,
                    "tuple.get" => match (&args[0].kind, &args[1].kind) {
                        (ExprKind::Local(n), ExprKind::Int(i)) => self
                            .items
                            .get(&(m.clone(), n.clone()))
                            .and_then(|item| item.parts.get(*i as usize))
                            .map_or(ANY, |part| part.least),
                        _ => ANY,
                    },
                    _ => ANY,
                }
            }
            _ => ANY,
        }
    }

    /// What `a op r` is at least, where `a` is at least `least`.
    fn result(&self, m: &MethodKey, op: BinOp, least: i64, r: &Expr, here: &Here) -> i64 {
        match (op, &r.kind) {
            (BinOp::Sub, ExprKind::Int(by @ 0..=1024)) if least > ANY => clamp(least - by),
            _ => arithmetic(op, least, self.look(m, r, here)),
        }
    }

    fn item(&self, m: &MethodKey, e: &Expr, here: &Here) -> Item {
        match &e.kind {
            ExprKind::Op(name, args) if name == "tuple.new" => {
                Item { least: ANY, parts: args.iter().map(|a| self.item(m, a, here)).collect() }
            }
            _ => Item { least: self.look(m, e, here), parts: Vec::new() },
        }
    }

    /// What the elements are that `e` gives one after the other.
    fn item_of(&self, m: &MethodKey, e: &Expr, here: &Here) -> Item {
        let least = |i: usize, args: &[Expr]| self.look(m, &args[i], here);
        let of = |least: i64| Item { least, parts: Vec::new() };
        let ExprKind::Op(name, args) = &e.kind else { return of(ANY) };
        match name.as_str() {
            "stream.range" => of(least(0, args)),
            "stream.range_by" => match args[2].kind {
                ExprKind::Int(by) if by < 0 => of(arithmetic(BinOp::Add, least(1, args), 1)),
                ExprKind::Int(_) => of(least(0, args)),
                _ => of(least(0, args).min(least(1, args))),
            },
            "stream.counted" => {
                Item { least: ANY, parts: vec![of(least(1, args)), self.item_of(m, &args[0], here)] }
            }
            "stream.zip" => {
                Item { least: ANY, parts: args.iter().map(|a| self.item_of(m, a, here)).collect() }
            }
            "stream" | "stream.filter" | "stream.there" | "stream.reversed" | "stream.sorted"
            | "stream.sorted_by" | "stream.limit" | "stream.skip" => self.item_of(m, &args[0], here),
            "stream.map" => match &args[1].kind {
                ExprKind::Lambda { params, body, .. } if params.len() == 1 => match &body[..] {
                    [Stmt { kind: StmtKind::Return(Some(e)), .. }] => self.item(m, e, here),
                    _ => of(ANY),
                },
                _ => of(ANY),
            },
            "stream.flat_map" => match &args[1].kind {
                ExprKind::Lambda { body, .. } => match &body[..] {
                    [Stmt { kind: StmtKind::Return(Some(e)), .. }] => self.item_of(m, e, here),
                    _ => of(ANY),
                },
                _ => of(ANY),
            },
            "list.with" | "set.with" => {
                args.iter().map(|a| self.item(m, a, here)).reduce(both).unwrap_or(of(MOST))
            }
            _ => of(ANY),
        }
    }

    // ---- tests

    /// What holds where `c` does, or where it does not.
    fn assume(&self, m: &MethodKey, c: &Expr, holds: bool, here: &mut Here) {
        match &c.kind {
            ExprKind::Unary { op: UnOp::Not, e } => self.assume(m, e, !holds, here),
            ExprKind::Logic { and, l, r } if *and == holds => {
                self.assume(m, l, holds, here);
                self.assume(m, r, holds, here);
            }
            ExprKind::Binary { op, l, r } if l.ty == Type::I64 && r.ty == Type::I64 => {
                let (a, b) = (self.look(m, l, here), self.look(m, r, here));
                let more = |x: i64| arithmetic(BinOp::Add, x, 1);
                match (op, holds) {
                    (BinOp::Lt, true) | (BinOp::Ge, false) => at_least(r, more(a), here),
                    (BinOp::Le, true) | (BinOp::Gt, false) => at_least(r, a, here),
                    (BinOp::Gt, true) | (BinOp::Le, false) => at_least(l, more(b), here),
                    (BinOp::Ge, true) | (BinOp::Lt, false) => at_least(l, b, here),
                    (BinOp::Eq, true) | (BinOp::Ne, false) => {
                        at_least(l, b, here);
                        at_least(r, a, here);
                    }
                    (BinOp::Ne, true) | (BinOp::Eq, false)
                        if matches!(r.kind, ExprKind::Int(0)) && a == 0 =>
                    {
                        at_least(l, 1, here);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// What a test says of a number, or of one that something fixed is added to.
fn at_least(e: &Expr, least: i64, here: &mut Here) {
    if least == ANY {
        return;
    }
    match &e.kind {
        ExprKind::Local(n) => {
            let now = here.entry(n.clone()).or_insert(ANY);
            *now = clamp(least).max(*now);
        }
        ExprKind::Binary { op: BinOp::Sub, l, r } => {
            if let ExprKind::Int(by @ 0..=1024) = r.kind {
                at_least(l, least + by, here);
            }
        }
        ExprKind::Binary { op: BinOp::Add, l, r } => {
            if let ExprKind::Int(by @ 0..=1024) = r.kind {
                at_least(l, least - by, here);
            }
        }
        _ => {}
    }
}

fn both(a: Item, b: Item) -> Item {
    let parts = if a.parts.len() == b.parts.len() {
        a.parts.into_iter().zip(b.parts).map(|(a, b)| both(a, b)).collect()
    } else {
        Vec::new()
    };
    Item { least: a.least.min(b.least), parts }
}

fn clamp(least: i64) -> i64 {
    if least < -1 { ANY } else { least.min(MOST) }
}

fn arithmetic(op: BinOp, a: i64, b: i64) -> i64 {
    let known = a > ANY && b > ANY;
    clamp(match op {
        BinOp::Add if known => a + b,
        BinOp::Mul if a >= 0 && b >= 0 => a * b,
        BinOp::And if a >= 0 || b >= 0 => 0,
        BinOp::Or if a >= 0 && b >= 0 => a.max(b),
        BinOp::Xor if a >= 0 && b >= 0 => 0,
        _ => ANY,
    })
}

fn forget_in(here: &mut Here, e: &Expr) {
    let mut assigned = Vec::new();
    walk_expr(
        e,
        &mut |x| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &x.kind
                && let ExprKind::Local(n) = &target.kind
            {
                assigned.push(n);
            }
        },
        &mut |_| {},
    );
    here.retain(|n, _| !assigned.contains(&n));
}

fn forget(here: &mut Here, body: &[Stmt]) {
    here.retain(|n, _| !assigns(body, n));
}
