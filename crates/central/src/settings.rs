//! Settings that no one sets. A format has a field for whether it ignores case, its builder has one,
//! and each is made from the other: in a program that never asks for it, the answer is the same
//! everywhere. What a field, a parameter or a result holds is followed from where the values are
//! written, with nothing assumed of a value that only goes round.

use crate::construct::{Part, plan};
use crate::dissolve::{
    Targets, constructs, each_expr, first_value, is_fixed, made_empty, name_constants, same_const,
    takes_fields,
};
use crate::generate::same_place;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::touches::UNSAID;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// Something that holds values. A method goes by its number.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Place<'a> {
    Field(&'a str, &'a str),
    Local(usize, &'a str),
    Result(usize),
}

/// For what is in no method.
const NOWHERE: usize = usize::MAX;

/// What is known of the values that a place gets: none yet, always this one, this one if any, always
/// something, or nothing.
#[derive(Clone)]
enum Holds {
    One(Rc<Expr>),
    /// The value, or none.
    Perhaps(Rc<Expr>),
    There,
    Any,
}

impl Holds {
    fn is_there(&self) -> bool {
        match self {
            Holds::One(e) => !matches!(e.kind, ExprKind::Null),
            Holds::There => true,
            Holds::Perhaps(_) | Holds::Any => false,
        }
    }

    fn one(e: Expr) -> Holds {
        Holds::One(Rc::new(e))
    }

    /// The truth value that it always is.
    fn truth(&self) -> Option<bool> {
        match self {
            Holds::One(e) => match e.kind {
                ExprKind::Bool(b) => Some(b),
                _ => None,
            },
            _ => None,
        }
    }

    fn or(self, other: Holds) -> Holds {
        match (self, other) {
            (Holds::One(a), Holds::One(b)) if same_const(&a, &b) => Holds::One(a),
            (Holds::One(n), Holds::One(a) | Holds::Perhaps(a))
            | (Holds::One(a) | Holds::Perhaps(a), Holds::One(n))
                if matches!(n.kind, ExprKind::Null) =>
            {
                Holds::Perhaps(a)
            }
            (Holds::Perhaps(a), Holds::One(b) | Holds::Perhaps(b)) | (Holds::One(b), Holds::Perhaps(a))
                if same_const(&a, &b) =>
            {
                Holds::Perhaps(a)
            }
            (a, b) if a.is_there() && b.is_there() => Holds::There,
            _ => Holds::Any,
        }
    }
}

/// Whether the expression has a value whatever happens, apart from what is known of others.
fn gives(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::This
        | ExprKind::New { .. }
        | ExprKind::NewArray(_)
        | ExprKind::Items(_)
        | ExprKind::Lambda { .. }
        | ExprKind::Concat(_) => true,
        ExprKind::Op(op, _) => e.ty.is_prim() || made_empty(op) || op.contains(".copy"),
        _ => e.ty.is_prim(),
    }
}

struct Flow<'a> {
    p: &'a Closed,
    targets: Targets,
    numbers: HashMap<&'a MethodKey, usize>,
    /// The number of each place.
    places: RefCell<HashMap<Place<'a>, usize>>,
    /// By that, what it holds, and which parts of the program have looked at it.
    holds: Vec<Option<Holds>>,
    seen_by: RefCell<Vec<Vec<usize>>>,
    /// The parts of the program that look at something which is another thing now.
    open: Vec<bool>,
    /// The part and the method at hand.
    part: usize,
    method: usize,
}

impl<'a> Flow<'a> {
    fn place(&self, place: Place<'a>) -> usize {
        let mut seen_by = self.seen_by.borrow_mut();
        *self.places.borrow_mut().entry(place).or_insert_with(|| {
            seen_by.push(Vec::new());
            seen_by.len() - 1
        })
    }

    fn held(&self, place: Place<'a>) -> Option<Holds> {
        let place = self.place(place);
        let by = &mut self.seen_by.borrow_mut()[place];
        if by.last() != Some(&self.part) {
            by.push(self.part);
        }
        self.holds.get(place)?.clone()
    }

    fn put(&mut self, place: Place<'a>, value: Option<Holds>) -> Option<Holds> {
        let place = self.place(place);
        if self.holds.len() <= place {
            self.holds.resize(place + 1, None);
        }
        std::mem::replace(&mut self.holds[place], value)
    }

    fn add(&mut self, place: Place<'a>, value: Option<Holds>) {
        let Some(value) = value else { return };
        let number = self.place(place);
        let next = match self.holds.get(number).and_then(Option::as_ref) {
            None => value,
            Some(before) => {
                let next = before.clone().or(value);
                if std::mem::discriminant(&next) == std::mem::discriminant(before) {
                    return;
                }
                next
            }
        };
        self.put(place, Some(next));
        for part in &self.seen_by.borrow()[number] {
            self.open[*part] = true;
        }
    }

    /// What the expression gives, or `None` as long as nothing is known to come here.
    fn value(&self, e: &'a Expr) -> Option<Holds> {
        let of = |place: Place<'a>| self.held(place);
        let truth =
            |b: bool| Some(Holds::one(Expr { id: 0, ty: Type::Bool, line: e.line, kind: ExprKind::Bool(b) }));
        match &e.kind {
            ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) => {
                Some(Holds::one(e.clone()))
            }
            ExprKind::Char(_) | ExprKind::Str(_) | ExprKind::Enum { .. } => Some(Holds::one(e.clone())),
            ExprKind::Local(n) => of(Place::Local(self.method, n)),
            ExprKind::Field { class, name, .. } => of(Place::Field(class, name)),
            ExprKind::Call { .. } => {
                let mut out = None;
                for k in self.targets.all(e).iter() {
                    if let Some(v) = self.numbers.get(k).and_then(|k| of(Place::Result(*k))) {
                        out = Some(out.map_or(v.clone(), |o: Holds| o.or(v)));
                    }
                }
                out
            }
            ExprKind::Assign { value, .. } => self.value(value),
            ExprKind::Cast(of) if of.ty == e.ty || matches!(of.kind, ExprKind::Null) => self.value(of),
            ExprKind::Unary { op: UnOp::Not, e } => match self.value(e)?.truth() {
                Some(b) => truth(!b),
                None => Some(Holds::There),
            },
            ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
                let null = |h: &Holds| matches!(h, Holds::One(e) if matches!(e.kind, ExprKind::Null));
                // Numbers are equal in ways of their own.
                let plain =
                    |e: &Expr| matches!(e.kind, ExprKind::Null | ExprKind::Bool(_) | ExprKind::Enum { .. });
                match (self.value(l)?, self.value(r)?) {
                    (Holds::One(l), Holds::One(r)) if plain(&l) && plain(&r) => {
                        truth(same_const(&l, &r) == (*op == BinOp::Eq))
                    }
                    (a, b) if null(&a) && b.is_there() || null(&b) && a.is_there() => truth(*op == BinOp::Ne),
                    _ => Some(Holds::There),
                }
            }
            ExprKind::Logic { and, l, r } => match self.value(l)?.truth() {
                Some(b) if b != *and => truth(b),
                Some(_) => self.value(r),
                None => Some(Holds::There),
            },
            ExprKind::Cond { c, t, e } => match self.value(c)?.truth() {
                Some(true) => self.value(t),
                Some(false) => self.value(e),
                None => {
                    // `x == null ? y : x`
                    let tested = |x: &Expr, ne: bool| {
                        matches!(&c.kind, ExprKind::Binary { op, l, r }
                            if *op == (if ne { BinOp::Ne } else { BinOp::Eq })
                                && matches!(r.kind, ExprKind::Null) && same_place(l, x))
                    };
                    let part = |x: &'a Expr, ne: bool| match self.value(x) {
                        Some(Holds::Perhaps(k)) if tested(x, ne) => Some(Holds::One(k)),
                        Some(_) if tested(x, ne) => Some(Holds::There),
                        v => v,
                    };
                    match (part(t, true), part(e, false)) {
                        (Some(a), Some(b)) => Some(a.or(b)),
                        (a, b) => a.or(b),
                    }
                }
            },
            ExprKind::Static { class, name } => of(Place::Field(class, name)),
            ExprKind::Op(op, args) if op == "non_null" || op == "same_value" => match self.value(&args[0])? {
                Holds::Any if op == "non_null" => Some(Holds::There),
                Holds::Perhaps(k) if op == "non_null" => Some(Holds::One(k)),
                v => Some(v),
            },
            _ if gives(e) => Some(Holds::There),
            _ => Some(Holds::Any),
        }
    }

    /// What the test answers, if that is known; the outer `None` says that nothing comes here yet.
    fn answer(&self, c: &'a Expr) -> Option<Option<bool>> {
        Some(self.value(c)?.truth())
    }

    fn hand(&mut self, to: &[MethodKey], args: &'a [Expr]) {
        for k in to {
            let (Some(m), Some(k)) = (self.p.methods.get(k), self.numbers.get(k).copied()) else { continue };
            for (q, a) in m.params.iter().zip(args) {
                let value = self.value(a);
                self.add(Place::Local(k, &q.name), value);
            }
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Cond { c, t, e } => {
                self.expr(c);
                let answer = self.answer(c);
                if answer.is_some_and(|a| a != Some(false)) {
                    self.expr(t);
                }
                if answer.is_some_and(|a| a != Some(true)) {
                    self.expr(e);
                }
                return;
            }
            ExprKind::Logic { and, l, r } => {
                self.expr(l);
                if self.answer(l).is_some_and(|a| a != Some(!and)) {
                    self.expr(r);
                }
                return;
            }
            ExprKind::Lambda { params, body, .. } => {
                for q in params {
                    self.add(Place::Local(self.method, &q.name), Some(Holds::Any));
                }
                // What a function returns is not what its method does.
                let returns = self.put(Place::Result(self.method), Some(Holds::Any));
                self.stmts(body);
                self.put(Place::Result(self.method), returns);
                return;
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject);
                for a in arms {
                    a.pats.iter().for_each(|q| self.pattern(q));
                    a.guard.iter().for_each(|g| self.expr(g));
                    self.stmts(&a.body);
                }
                return;
            }
            _ => {}
        }
        let mut inside = Vec::new();
        children(e, &mut |e| inside.push(e), &mut |_| {});
        inside.into_iter().for_each(|e| self.expr(e));
        match &e.kind {
            ExprKind::Assign { target, value } => {
                let value = self.value(value);
                self.write(target, value);
            }
            ExprKind::Update { target, .. } => self.write(target, Some(Holds::Any)),
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                let to = self.targets.all(e).into_owned();
                self.hand(&to, args);
            }
            _ => {}
        }
    }

    fn write(&mut self, target: &'a Expr, value: Option<Holds>) {
        match &target.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                self.add(Place::Field(class, name), value)
            }
            ExprKind::Local(n) => self.add(Place::Local(self.method, n), value),
            _ => {}
        }
    }

    fn pattern(&mut self, q: &'a Pat) {
        let mut name = |n: &'a String| self.add(Place::Local(self.method, n), Some(Holds::Any));
        match q {
            Pat::Type { bind: Some(n), .. } => name(n),
            Pat::Record { subs, .. } => subs.iter().for_each(|q| self.pattern(q)),
            _ => {}
        }
    }

    fn stmts(&mut self, body: &'a [Stmt]) {
        body.iter().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => {
                self.expr(e);
                let value = self.value(e);
                self.add(Place::Local(self.method, name), value);
            }
            StmtKind::If { c, t, e } => {
                self.expr(c);
                let answer = self.answer(c);
                if answer.is_some_and(|a| a != Some(false)) {
                    self.stmts(t);
                }
                if answer.is_some_and(|a| a != Some(true)) {
                    self.stmts(e);
                }
            }
            StmtKind::Return(value) => {
                value.iter().for_each(|e| self.expr(e));
                let value = value.as_ref().map_or(Some(Holds::Any), |e| self.value(e));
                self.add(Place::Result(self.method), value);
            }
            StmtKind::Construct { args, .. } => {
                args.iter().for_each(|e| self.expr(e));
                self.hand(constructs(s).as_slice(), args);
            }
            _ => {
                let any = match &s.kind {
                    StmtKind::Each { name, .. } => vec![name],
                    StmtKind::Try { resources, catches, .. } => {
                        resources.iter().map(|r| &r.name).chain(catches.iter().map(|c| &c.name)).collect()
                    }
                    _ => Vec::new(),
                };
                for n in any {
                    self.add(Place::Local(self.method, n), Some(Holds::Any));
                }
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e));
                stmts.into_iter().for_each(|s| self.stmt(s));
            }
        }
    }
}

/// The fields that objects begin with empty.
fn begin_empty(p: &Closed) -> Vec<(Place<'_>, Expr)> {
    let mut out = Vec::new();
    let mut given: HashMap<&MethodKey, HashSet<String>> = HashMap::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let parts = plan(m.body.as_deref().unwrap_or_default()).parts;
        let fields = parts.iter().filter_map(|q| match q {
            Part::Field(n, _) => Some(n.to_string()),
            Part::Code(_) => None,
        });
        given.insert(k, fields.collect());
    }
    for (class, c) in &p.classes {
        let ctors: Vec<(&MethodKey, &Method)> =
            p.methods.iter().filter(|(k, m)| k.0 == *class && m.kind == MethodKind::Ctor).collect();
        for f in c.fields.iter().filter(|f| !f.is_static) {
            let starts = |(k, m): &(&MethodKey, &Method)| {
                takes_fields(&k.1)
                    || m.body.iter().flatten().next().and_then(constructs).is_some_and(|k| k.0 == *class)
                    || given[k].contains(&f.name)
            };
            if ctors.is_empty() || !ctors.iter().all(starts) {
                out.push((Place::Field(class, &f.name), first_value(&f.ty)));
            }
        }
    }
    out
}

/// Puts the settings that are the same everywhere in the places that ask for them.
pub fn improve(p: &mut Closed) -> bool {
    let known = found(p);
    put(p, &known)
}

/// A field by its class and its name, to look for it without making a pair of them.
#[derive(Hash)]
struct Named<'a>(&'a str, &'a str);

impl hashbrown::Equivalent<(String, String)> for Named<'_> {
    fn equivalent(&self, key: &(String, String)) -> bool {
        self.1 == key.1 && self.0 == key.0
    }
}

/// What the places hold that are always the same, or always have something.
#[derive(Default)]
struct Known {
    fields: HashMap<(String, String), Holds>,
    locals: HashMap<MethodKey, HashMap<String, Holds>>,
}

fn found(p: &Closed) -> Known {
    // The statics and the constants of enums are parts of the program of their own.
    let mut f = Flow {
        p,
        targets: Targets::new(p),
        numbers: p.methods.keys().enumerate().map(|(i, k)| (k, i)).collect(),
        places: RefCell::default(),
        holds: Vec::new(),
        seen_by: RefCell::default(),
        open: vec![true; p.methods.len() + 1],
        part: 0,
        method: NOWHERE,
    };
    for (place, value) in begin_empty(p) {
        f.add(place, Some(Holds::one(value)));
    }
    for (name, c) in &p.classes {
        for q in &c.fields {
            if let Some(e) = &q.init {
                let value = f.value(e);
                f.add(Place::Field(name, &q.name), value);
            }
            // Others than the program's own code make and read these.
            if c.kind != ClassKind::Class {
                f.add(Place::Field(name, &q.name), Some(Holds::Any));
            }
        }
    }
    // What only the library calls gets anything.
    let mut called: HashSet<MethodKey> = HashSet::new();
    let mut see = |e: &Expr| {
        for k in f.targets.all(e).iter().filter(|k| !called.contains(*k)).collect::<Vec<_>>() {
            called.insert(k.clone());
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| called.extend(constructs(s)));
    }
    for (i, (k, m)) in p.methods.iter().enumerate() {
        let open = is_fixed(p, k) || UNSAID.contains(&k.1.as_str()) || !called.contains(k);
        for q in m.params.iter().filter(|_| open) {
            f.add(Place::Local(i, &q.name), Some(Holds::Any));
        }
        if m.body.is_none() || m.ret == Type::Void {
            f.add(Place::Result(i), Some(Holds::Any));
        }
    }
    for s in &p.statics {
        // One without a first value that is said here can be read before it gets one.
        if s.init.is_none() && !p.given.contains(&(s.class.clone(), s.name.clone())) {
            f.add(Place::Field(&s.class, &s.name), Some(Holds::one(first_value(&s.ty))));
        }
    }
    let methods: Vec<&Method> = p.methods.values().collect();
    // Only what looks at something that is another thing than before can come to something new.
    while f.open.contains(&true) {
        if std::mem::take(&mut f.open[0]) {
            (f.part, f.method) = (0, NOWHERE);
            for s in &p.statics {
                if let Some(e) = &s.init {
                    f.expr(e);
                    let value = f.value(e);
                    f.add(Place::Field(&s.class, &s.name), value);
                }
            }
            for (name, c) in &p.classes {
                for k in &c.constants {
                    k.args.iter().for_each(|e| f.expr(e));
                    f.hand(&[(k.class.clone().unwrap_or_else(|| name.clone()), k.ctor.clone())], &k.args);
                }
            }
        }
        for (i, m) in methods.iter().enumerate() {
            if std::mem::take(&mut f.open[i + 1]) {
                (f.part, f.method) = (i + 1, i);
                f.stmts(m.body.as_deref().unwrap_or_default());
            }
        }
    }
    let mut out = Known::default();
    let keys: Vec<&MethodKey> = p.methods.keys().collect();
    for (place, number) in f.places.into_inner() {
        let Some(Some(holds)) = f.holds.get(number) else { continue };
        if !holds.is_there() && !matches!(holds, Holds::One(_)) {
            continue;
        }
        match place {
            Place::Field(class, name) => {
                out.fields.insert((class.to_string(), name.to_string()), holds.clone());
            }
            Place::Local(k, name) if k != NOWHERE => {
                out.locals.entry_ref(keys[k]).or_default().insert(name.to_string(), holds.clone());
            }
            _ => {}
        }
    }
    out
}

/// Whether the constant says all by itself where it stands. A number or a text needs its name.
fn speaks(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Null | ExprKind::Bool(_) | ExprKind::Enum { .. })
}

/// Whether the operation makes bytes of a text, or a text of bytes, in the encoding that every text
/// has here.
pub fn encoded(op: &str, args: &[Expr], value: impl Fn(&Expr) -> Option<Rc<Expr>>) -> bool {
    let plain = |e: &Expr| matches!(&e.kind, ExprKind::Str(s) if matches!(s.as_str(), "UTF-8" | "US-ASCII"));
    matches!(op, "str.bytes" | "str.from_bytes")
        && matches!(args, [_, encoding] if value(encoding).map_or_else(|| plain(encoding), |v| plain(&v)))
}

/// The fields that get values nowhere but where the class writes one down.
fn said_by_the_class(p: &Closed) -> HashSet<(String, String)> {
    let written = |e: &Expr| {
        matches!(e.kind, ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Char(_) | ExprKind::Str(_))
            || matches!(e.kind, ExprKind::Static { .. })
    };
    let (mut own, mut other) = (HashSet::new(), HashSet::new());
    for (name, c) in &p.classes {
        for f in c.fields.iter().filter(|f| f.init.as_ref().is_some_and(written)) {
            own.insert((name.clone(), f.name.clone()));
        }
    }
    each_expr(p, &mut |e| {
        let (target, value) = match &e.kind {
            ExprKind::Assign { target, value } => (target, Some(value)),
            ExprKind::Update { target, .. } => (target, None),
            _ => return,
        };
        if let ExprKind::Field { obj, class, name } = &target.kind {
            let here = matches!(obj.kind, ExprKind::This) && value.is_some_and(|v| written(v));
            if here { &mut own } else { &mut other }.insert((class.clone(), name.clone()));
        }
    });
    own.retain(|k| !other.contains(k));
    own
}

fn put(p: &mut Closed, known: &Known) -> bool {
    let one = |holds: Option<&Holds>| match holds {
        Some(Holds::One(e)) => Some(e.clone()),
        _ => None,
    };
    let field = |class: &String, name: &String| known.fields.get(&Named(class, name));
    let missing = crate::simplify::caught(p, "Null");
    let mut changed = false;
    // Where the program makes several objects of a class, what is the same in all of them is no part
    // of them; what a single one is made with is what the program has it for. What the class says by
    // itself is the same in all that there could be.
    let own = said_by_the_class(p);
    let mut made: HashMap<String, usize> = HashMap::new();
    each_expr(p, &mut |e| {
        if let (ExprKind::New { .. }, Type::Class(c, _)) = (&e.kind, &e.ty) {
            *made.entry(c.clone()).or_default() += 1;
        }
    });
    let mut named = BTreeSet::new();
    // The constructors that take all fields say which those are.
    for (k, m) in p.methods.iter_mut().filter(|(k, _)| !takes_fields(&k.1)) {
        let body = m.body.get_or_insert_default();
        let mut written: HashSet<ExprId> = HashSet::new();
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                written.insert(target.id);
            }
        };
        walk(body, &mut see, &mut |_| {});
        let locals = known.locals.get(k);
        let local = |n: &String| locals.and_then(|l| l.get(n));
        // Whether everyone who asks for `obj` finds it there.
        let there = |obj: &Expr| match &obj.kind {
            ExprKind::This | ExprKind::New { .. } => true,
            ExprKind::Local(n) => local(n).is_some_and(Holds::is_there),
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                field(class, name).is_some_and(Holds::is_there)
            }
            _ => false,
        };
        let known = |e: &Expr| match &e.kind {
            ExprKind::Local(n) => one(local(n)),
            ExprKind::Field { obj, class, name } => one(field(class, name))
                .filter(|_| !written.contains(&e.id) && pure(obj) && (!missing || there(obj))),
            ExprKind::Static { class, name } => one(field(class, name)).filter(|_| !written.contains(&e.id)),
            _ => None,
        };
        // Most methods have nothing of that.
        let mut some = false;
        let mut look = |e: &Expr| {
            some |= known(e).is_some() || matches!(&e.kind, ExprKind::Op(op, _) if op.ends_with("bytes"));
        };
        walk(body, &mut look, &mut |_| {});
        if !some {
            continue;
        }
        let mut set = |e: &mut Expr, v: &Expr| {
            changed = true;
            (e.ty, e.kind) = (v.ty.clone(), v.kind.clone());
        };
        // Where the program asks one that is never there for something, it fails.
        let mut nothing: HashSet<ExprId> = HashSet::new();
        let mut look = |e: &Expr| {
            if p.needed.contains(&e.id)
                && !written.contains(&e.id)
                && known(e).is_some_and(|v| matches!(v.kind, ExprKind::Null))
            {
                nothing.insert(e.id);
            }
        };
        walk(body, &mut look, &mut |_| {});
        let stops = !nothing.is_empty() && crate::always::stop(body, &nothing);
        let mut gone = |e: &mut Expr| {
            if let Some(v) = known(e).filter(|v| !missing && matches!(v.kind, ExprKind::Null)) {
                set(e, &v);
            }
        };
        // Texts are UTF-8 as they are.
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Op(op, args) = &mut e.kind
                && encoded(op, args, known)
            {
                args.truncate(1);
            }
        });
        rewrite_stmts(body, &mut |e| match &mut e.kind {
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => [l, r].into_iter().for_each(|e| gone(e)),
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => args.iter_mut().for_each(&mut gone),
            ExprKind::Assign { value, .. } => gone(value),
            _ => {}
        });
        // Nothing is what a field that is always 0 adds to something.
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Binary { op: BinOp::Add, l, r } = &mut e.kind else { return };
            for e in [l, r] {
                if let Some(v) = known(e).filter(|v| matches!(v.kind, ExprKind::Int(0)))
                    && matches!(e.kind, ExprKind::Field { .. })
                {
                    set(e, &v);
                }
            }
        });
        rewrite_stmts(body, &mut |e| {
            if let Some(v) = known(e).filter(|v| speaks(v) && !matches!(v.kind, ExprKind::Null))
                && !written.contains(&e.id)
            {
                set(e, &v);
            }
        });
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Field { class, name, .. } = &e.kind else { return };
            let key = (class.clone(), name.clone());
            if known(e).is_some_and(|v| !speaks(&v))
                && (made.get(class).is_some_and(|n| *n > 1) || own.contains(&key))
            {
                e.kind = ExprKind::Static { class: class.clone(), name: name.clone() };
                named.insert(key);
            }
        });
        changed |= stops;
    }
    changed |= !named.is_empty();
    let value = |(class, name): &(String, String)| (*one(field(class, name)).expect("a constant")).clone();
    name_constants(p, named, &value);
    changed
}
