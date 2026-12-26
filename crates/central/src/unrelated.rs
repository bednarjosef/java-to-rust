//! Classes that extend the same one, or are of the same interface, and never take each other's
//! place: `Lines` and `Words` are both a `Source`, but the parser is only ever given lines, and only
//! the counter has words. An `enum` of all sources would say more than the program does: each place
//! gets the class that it has, and the classes have nothing to do with each other from then on.

use crate::dissolve::{Numbers, Targets, constructs, groups, is_fixed, takes_fields};
use crate::ir::*;
use crate::simplify::simplify;
use crate::specialize::{Closed, MethodKey, dissolved};
use crate::touches::UNSAID;
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A set of classes by their numbers, one bit for each: a large program has many places, and most of
/// the work is to give one what another one has.
#[derive(Clone, Default, PartialEq)]
struct Kinds(Vec<u64>);

impl Kinds {
    fn insert(&mut self, c: usize) {
        if self.0.len() <= c / 64 {
            self.0.resize(c / 64 + 1, 0);
        }
        self.0[c / 64] |= 1 << (c % 64);
    }

    /// Adds what is in the other one, and in the third if there is one; says whether that is more.
    fn add(&mut self, other: &Kinds, only: Option<&Kinds>) -> bool {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        let mut more = false;
        for (i, (own, bits)) in self.0.iter_mut().zip(&other.0).enumerate() {
            let bits = bits & only.map_or(u64::MAX, |o| o.0.get(i).copied().unwrap_or(0));
            more |= bits & !*own != 0;
            *own |= bits;
        }
        more
    }

    /// What is not in the other one.
    fn without(&self, other: &Kinds) -> Kinds {
        let bits = self.0.iter().enumerate();
        Kinds(bits.map(|(i, b)| b & !other.0.get(i).copied().unwrap_or(0)).collect())
    }

    fn is_empty(&self) -> bool {
        self.0.iter().all(|b| *b == 0)
    }

    fn iter(&self) -> impl Iterator<Item = usize> {
        let one = |i: usize, bits: u64| (0..64).filter(move |b| bits >> b & 1 == 1).map(move |b| i * 64 + b);
        self.0.iter().enumerate().filter(|(_, bits)| **bits != 0).flat_map(move |(i, bits)| one(i, *bits))
    }
}

impl FromIterator<usize> for Kinds {
    fn from_iter<I: IntoIterator<Item = usize>>(all: I) -> Kinds {
        let mut out = Kinds::default();
        all.into_iter().for_each(|c| out.insert(c));
        out
    }
}

/// What holds objects.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Local(MethodKey, String),
    /// A field of the objects of a class, or a static.
    Field(String, String),
    /// A parameter of the methods that can run in each other's place, by the first of them.
    Param(MethodKey, usize),
    Result(MethodKey),
    This(MethodKey),
    /// What the program puts into containers, or gives to functions, as this type.
    Given(Type),
    /// What it finds there as this type.
    Found(Type),
}

/// A call whose methods depend on what the object can be.
struct Call {
    class: String,
    method: String,
    direct: bool,
    args: Vec<Option<usize>>,
    gives: usize,
}

struct Flow<'a> {
    p: &'a Closed,
    /// The classes that objects are of, by their numbers.
    classes: Vec<&'a str>,
    numbers: HashMap<&'a str, usize>,
    /// The first of the methods that can run in each other's place.
    first: HashMap<MethodKey, MethodKey>,
    places: HashMap<Place, usize>,
    kinds: Vec<Kinds>,
    /// The methods that the places belong to.
    owners: Vec<MethodKey>,
    /// Where the objects of a place go, and which of them, as a place in `below`, where that is said.
    ways: Vec<Vec<(usize, Option<usize>)>>,
    /// The objects that are of a class, and where that is by its name.
    below: Vec<Kinds>,
    named: HashMap<String, usize>,
    calls: Vec<Call>,
    called: Vec<Vec<usize>>,
    /// Places whose objects are compared.
    same: Vec<(usize, usize)>,
    /// The places that take objects of any class.
    open: HashSet<usize>,
    /// Classes that something is tested for, which can be anything.
    tested: HashSet<String>,
    /// What comes from a place to another one as an object of the class, or fails.
    casts: Vec<(usize, usize, String)>,
    /// The classes whose code is run by its name, whatever the object is.
    direct: HashSet<String>,
    method: MethodKey,
    yields: Vec<usize>,
}

/// Whether places of the type have objects.
fn holds(ty: &Type) -> bool {
    matches!(ty, Type::Class(..) | Type::Any)
}

/// The classes that are in the type of a container or a function.
fn inside(ty: &Type, out: &mut HashSet<Type>) {
    for t in ty.parts() {
        if holds(&t) {
            out.insert(t.clone());
        }
        inside(&t, out);
    }
}

/// The places to look at, first come, first served, each of them once.
#[derive(Default)]
struct Open {
    all: VecDeque<usize>,
    waits: Vec<bool>,
}

impl Open {
    fn extend(&mut self, places: impl IntoIterator<Item = usize>) {
        for n in places {
            if self.waits.len() <= n {
                self.waits.resize(n + 1, false);
            }
            if !std::mem::replace(&mut self.waits[n], true) {
                self.all.push_back(n);
            }
        }
    }

    fn next(&mut self) -> Option<usize> {
        let n = self.all.pop_front()?;
        self.waits[n] = false;
        Some(n)
    }
}

impl<'a> Flow<'a> {
    fn new(p: &'a Closed) -> Flow<'a> {
        let mut classes: Vec<&str> = p.created.iter().map(String::as_str).collect();
        classes.extend(
            p.classes
                .iter()
                .filter(|(n, c)| c.kind == ClassKind::Enum && !p.created.contains(*n))
                .map(|(n, _)| n.as_str()),
        );
        let mut first = HashMap::new();
        for g in groups(p, &Targets::new(p)) {
            let one = g.first().expect("a group has a method").clone();
            first.extend(g.into_iter().map(|k| (k, one.clone())));
        }
        Flow {
            p,
            numbers: classes.iter().enumerate().map(|(i, c)| (*c, i)).collect(),
            classes,
            first,
            places: HashMap::new(),
            kinds: Vec::new(),
            owners: Vec::new(),
            ways: Vec::new(),
            below: Vec::new(),
            named: HashMap::new(),
            calls: Vec::new(),
            called: Vec::new(),
            same: Vec::new(),
            open: HashSet::new(),
            tested: HashSet::new(),
            casts: Vec::new(),
            direct: HashSet::new(),
            method: MethodKey::default(),
            yields: Vec::new(),
        }
    }

    fn fresh(&mut self) -> usize {
        self.kinds.push(Kinds::default());
        self.owners.push(self.method.clone());
        self.ways.push(Vec::new());
        self.called.push(Vec::new());
        self.kinds.len() - 1
    }

    fn at(&mut self, place: Place) -> usize {
        if let Some(n) = self.places.get(&place) {
            return *n;
        }
        let n = self.fresh();
        if let Place::Param(k, _) | Place::Result(k) | Place::This(k) = &place {
            self.owners[n] = k.clone();
        }
        self.places.insert(place, n);
        n
    }

    fn param(&mut self, k: &MethodKey, i: usize) -> usize {
        let k = self.first.get(k).unwrap_or(k).clone();
        self.at(Place::Param(k, i))
    }

    fn result(&mut self, k: &MethodKey) -> usize {
        let k = self.first.get(k).unwrap_or(k).clone();
        self.at(Place::Result(k))
    }

    /// Where the method at hand has the local.
    fn local(&mut self, name: &str) -> usize {
        let k = self.method.clone();
        if let Some(i) = self.p.methods.get(&k).and_then(|m| m.params.iter().position(|q| q.name == name)) {
            return self.param(&k, i);
        }
        self.at(Place::Local(k, name.to_string()))
    }

    fn put(&mut self, n: usize, class: &str) {
        if let Some(i) = self.numbers.get(class) {
            self.kinds[n].insert(*i);
        }
    }

    /// The objects at `from` can come to `to`, as far as they are of the type.
    fn way(&mut self, from: Option<usize>, to: usize, ty: Option<&Type>) {
        let Some(from) = from.filter(|f| *f != to) else { return };
        let class = match ty {
            Some(Type::Class(c, _)) => Some(self.named.get(c).copied().unwrap_or_else(|| {
                self.below.push(self.below(c).into_iter().collect());
                self.named.insert(c.clone(), self.below.len() - 1);
                self.below.len() - 1
            })),
            _ => None,
        };
        self.ways[from].push((to, class));
    }

    /// What the expression can give, and all that happens in it.
    fn expr(&mut self, e: &'a Expr) -> Option<usize> {
        let n = self.gives(e);
        if e.ty == Type::Any {
            self.open.extend(n);
        }
        n
    }

    fn gives(&mut self, e: &'a Expr) -> Option<usize> {
        let has = holds(&e.ty);
        match &e.kind {
            ExprKind::Local(n) => has.then(|| self.local(n)),
            ExprKind::This => Some(self.at(Place::This(self.method.clone()))),
            ExprKind::Field { obj, class, name } => {
                self.expr(obj);
                has.then(|| self.at(Place::Field(class.clone(), name.clone())))
            }
            ExprKind::Static { class, name } => {
                has.then(|| self.at(Place::Field(class.clone(), name.clone())))
            }
            ExprKind::Enum { class, name } => {
                let n = self.fresh();
                let own =
                    self.p.classes.get(class).and_then(|c| c.constants.iter().find(|k| k.name == *name));
                let own = own.and_then(|k| k.class.as_deref()).unwrap_or(class);
                self.put(n, own);
                Some(n)
            }
            ExprKind::Assign { target, value } => {
                let to = self.expr(target);
                let from = self.expr(value);
                if let (ExprKind::Index { .. }, true) = (&target.kind, holds(&value.ty)) {
                    let given = self.at(Place::Given(value.ty.clone()));
                    self.way(from, given, None);
                } else if let Some(to) = to {
                    self.way(from, to, None);
                }
                from
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let (t, other) = (self.expr(t), self.expr(other));
                has.then(|| {
                    let n = self.fresh();
                    self.way(t, n, None);
                    self.way(other, n, None);
                    n
                })
            }
            ExprKind::Cast(of) => {
                let from = self.expr(of);
                self.test(&of.ty, &e.ty);
                has.then(|| {
                    let n = self.fresh();
                    self.way(from, n, Some(&e.ty));
                    if let (Some(from), Type::Class(c, _)) = (from, &e.ty) {
                        self.casts.push((from, n, c.clone()));
                    }
                    n
                })
            }
            ExprKind::Is { e: of, class } => {
                self.expr(of);
                self.test(&of.ty, class);
                None
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                if let (Some(l), Some(r)) = (self.expr(l), self.expr(r)) {
                    self.same.push((l, r));
                }
                None
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                let of = recv.as_ref().and_then(|r| self.expr(r));
                let args: Vec<Option<usize>> = args.iter().map(|a| self.expr(a)).collect();
                let gives = self.fresh();
                if *direct && recv.is_some() {
                    self.direct.extend(self.p.implementation(class, method));
                }
                let call =
                    Call { class: class.clone(), method: method.clone(), direct: *direct, args, gives };
                match of {
                    Some(of) => {
                        self.called[of].push(self.calls.len());
                        self.calls.push(call);
                    }
                    None => {
                        for k in self
                            .p
                            .targets(class, method)
                            .into_iter()
                            .map(|t| t.1)
                            .chain(self.p.implementation(class, method))
                        {
                            self.hand(&(k, method.clone()), &call.args, Some(gives));
                        }
                    }
                }
                has.then_some(gives)
            }
            ExprKind::New { ctor, args } => {
                let args: Vec<Option<usize>> = args.iter().map(|a| self.expr(a)).collect();
                let n = self.fresh();
                if let Type::Class(c, _) = &e.ty {
                    self.put(n, c);
                    self.construct(c, ctor, &args);
                    let this = self.at(Place::This((c.clone(), ctor.clone())));
                    self.put(this, c);
                }
                Some(n)
            }
            ExprKind::Lambda { params, body, .. } => {
                for q in params.iter().filter(|q| holds(&q.ty)) {
                    let found = self.at(Place::Found(q.ty.clone()));
                    let local = self.local(&q.name);
                    self.way(Some(found), local, None);
                }
                let mut returned = Vec::new();
                self.stmts(body, &mut returned);
                for (ty, n) in returned {
                    let given = self.at(Place::Given(ty));
                    self.way(Some(n), given, None);
                }
                None
            }
            ExprKind::Match { subject, arms } => {
                let of = self.expr(subject);
                let gives = self.fresh();
                self.yields.push(gives);
                for a in arms {
                    a.pats.iter().for_each(|q| self.pattern(q, of, &subject.ty));
                    a.guard.iter().for_each(|g| _ = self.expr(g));
                    self.block(&a.body);
                }
                self.yields.pop();
                has.then_some(gives)
            }
            _ => {
                let mut inner = Vec::new();
                children(e, &mut |x| inner.push(x), &mut |_| {});
                let through = matches!(&e.kind, ExprKind::Op(op, _) if passes(op));
                let mut first = None;
                for (i, x) in inner.into_iter().enumerate() {
                    let from = self.expr(x);
                    if through && i == 0 {
                        first = from;
                    } else if holds(&x.ty) {
                        let given = self.at(Place::Given(x.ty.clone()));
                        self.way(from, given, None);
                    }
                }
                if through {
                    return first;
                }
                has.then(|| self.at(Place::Found(e.ty.clone())))
            }
        }
    }

    /// Something of any kind, or of no kind that is known here, is tested for being of the class.
    fn test(&mut self, of: &Type, class: &Type) {
        if let (false, Type::Class(c, _)) = (matches!(of, Type::Class(..)), class) {
            self.tested.insert(c.clone());
        }
    }

    fn pattern(&mut self, q: &Pat, of: Option<usize>, ty: &Type) {
        match q {
            Pat::Type { class, bind } => {
                self.test(ty, class);
                // A test in a pattern says which class it is of: all that it can be stay together.
                if let Type::Class(c, _) = ty {
                    self.tested.insert(c.clone());
                }
                if let Some(n) = bind.as_ref().filter(|_| holds(class)) {
                    let local = self.local(n);
                    self.way(of, local, Some(class));
                }
            }
            Pat::Record { class, fields, subs } => {
                self.test(ty, class);
                if let Type::Class(c, _) = ty {
                    self.tested.insert(c.clone());
                }
                let Type::Class(c, _) = class else { return };
                for (f, sub) in fields.iter().zip(subs) {
                    let field = self.p.declaring(c, f).and_then(|o| Some((o, self.p.classes.get(o)?)));
                    let Some((owner, d)) = field else { continue };
                    let Some(ty) = d.fields.iter().find(|x| x.name == *f).map(|x| x.ty.clone()) else {
                        continue;
                    };
                    let from = holds(&ty).then(|| self.at(Place::Field(owner.to_string(), f.clone())));
                    self.pattern(sub, from, &ty);
                }
            }
            _ => {}
        }
    }

    /// The constructor is given the arguments.
    fn construct(&mut self, class: &str, ctor: &str, args: &[Option<usize>]) {
        let k = (class.to_string(), ctor.to_string());
        if takes_fields(ctor)
            && let Some(m) = self.p.methods.get(&k)
        {
            for (q, a) in m.params.iter().zip(args) {
                let owner = self.p.declaring(class, &q.name).unwrap_or(class).to_string();
                let field = self.at(Place::Field(owner, q.name.clone()));
                self.way(*a, field, None);
            }
        }
        self.hand(&k, args, None);
    }

    /// The method runs with these arguments.
    fn hand(&mut self, k: &MethodKey, args: &[Option<usize>], gives: Option<usize>) {
        for (i, a) in args.iter().enumerate() {
            if a.is_some() {
                let param = self.param(k, i);
                self.way(*a, param, None);
            }
        }
        if let Some(gives) = gives {
            let result = self.result(k);
            self.way(Some(result), gives, None);
        }
    }

    fn block(&mut self, body: &'a [Stmt]) {
        let mut returned = Vec::new();
        self.stmts(body, &mut returned);
        for (_, n) in returned {
            let result = self.result(&self.method.clone());
            self.way(Some(n), result, None);
        }
    }

    /// `returned`: what the function that has the statements returns, and as what type.
    fn stmts(&mut self, body: &'a [Stmt], returned: &mut Vec<(Type, usize)>) {
        for s in body {
            self.stmt(s, returned);
        }
    }

    fn stmt(&mut self, s: &'a Stmt, returned: &mut Vec<(Type, usize)>) {
        match &s.kind {
            StmtKind::Let { name, ty, init: Some(e) } => {
                let from = self.expr(e);
                if holds(ty) {
                    let local = self.local(name);
                    self.way(from, local, None);
                }
            }
            StmtKind::Return(Some(e)) => {
                if let Some(n) = self.expr(e).filter(|_| holds(&e.ty)) {
                    returned.push((e.ty.clone(), n));
                }
            }
            StmtKind::Yield(e) => {
                let from = self.expr(e);
                if let Some(to) = self.yields.last() {
                    self.way(from, *to, None);
                }
            }
            StmtKind::Throw(e) => {
                let from = self.expr(e);
                let given = self.at(Place::Given(e.ty.clone()));
                self.way(from, given, None);
            }
            StmtKind::Construct { on, args, .. } => {
                let args: Vec<Option<usize>> = args.iter().map(|a| self.expr(a)).collect();
                if let (Type::Class(c, _), Some(k)) = (on, constructs(s)) {
                    self.construct(c, &k.1, &args);
                    let (this, up) =
                        (self.at(Place::This(self.method.clone())), self.at(Place::This(k.clone())));
                    self.way(Some(this), up, None);
                }
            }
            _ => {
                match &s.kind {
                    StmtKind::Each { name, ty, .. } if holds(ty) => {
                        let (local, found) = (self.local(name), self.at(Place::Found(ty.clone())));
                        self.way(Some(found), local, None);
                    }
                    StmtKind::Try { resources, catches, .. } => {
                        for r in resources.iter().filter(|r| holds(&r.ty)) {
                            let from = self.expr(&r.init);
                            let local = self.local(&r.name);
                            self.way(from, local, None);
                        }
                        for c in catches {
                            let (local, found) = (self.local(&c.name), self.at(Place::Found(c.ty.clone())));
                            self.way(Some(found), local, None);
                        }
                    }
                    _ => {}
                }
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| _ = self.expr(e));
                stmts.into_iter().for_each(|s| self.stmt(s, returned));
            }
        }
    }

    /// All that the program does.
    fn program(&mut self) {
        let p = self.p;
        for (name, c) in &p.classes {
            for q in &c.fields {
                if let Some(e) = &q.init {
                    let from = self.expr(e);
                    let field = self.at(Place::Field(name.clone(), q.name.clone()));
                    self.way(from, field, None);
                }
            }
            for k in &c.constants {
                let args: Vec<Option<usize>> = k.args.iter().map(|a| self.expr(a)).collect();
                let own = k.class.as_ref().unwrap_or(name);
                self.construct(own, &k.ctor, &args);
                let this = self.at(Place::This((own.clone(), k.ctor.clone())));
                self.put(this, own);
            }
        }
        for s in &p.statics {
            if let Some(e) = &s.init {
                let from = self.expr(e);
                let field = self.at(Place::Field(s.class.clone(), s.name.clone()));
                self.way(from, field, None);
            }
        }
        for (k, m) in &p.methods {
            self.method = k.clone();
            self.block(m.body.as_deref().unwrap_or_default());
            for i in (0..m.params.len()).filter(|i| m.params[*i].ty == Type::Any) {
                let param = self.param(k, i);
                self.open.insert(param);
            }
            // What the library calls.
            if is_fixed(p, k) {
                for (i, q) in m.params.iter().enumerate().filter(|(_, q)| holds(&q.ty)) {
                    let (param, found) = (self.param(k, i), self.at(Place::Found(q.ty.clone())));
                    self.way(Some(found), param, None);
                }
            }
        }
        for c in self.classes.clone() {
            for m in UNSAID {
                if let Some(owner) = p.implementation(c, m) {
                    let this = self.at(Place::This((owner, m.to_string())));
                    self.put(this, c);
                }
            }
        }
        // What is put somewhere as one type can be found there as another.
        let mut types: HashSet<Type> = HashSet::new();
        for t in types_of(p) {
            inside(t, &mut types);
        }
        types.extend(self.places.keys().filter_map(|k| match k {
            Place::Given(t) | Place::Found(t) => Some(t.clone()),
            _ => None,
        }));
        let types: Vec<Type> = types.into_iter().collect();
        if types.contains(&Type::Any) {
            let (given, found) = (self.at(Place::Given(Type::Any)), self.at(Place::Found(Type::Any)));
            self.open.extend([given, found]);
        }
        for a in &types {
            for b in &types {
                let related = match (a, b) {
                    (Type::Class(x, _), Type::Class(y, _)) => p.extends(x, y) || p.extends(y, x),
                    _ => true,
                };
                if related {
                    let (from, to) = (self.at(Place::Given(a.clone())), self.at(Place::Found(b.clone())));
                    self.way(Some(from), to, Some(b));
                }
            }
        }
    }

    /// Follows the objects until each place has all that can come to it.
    fn solve(&mut self) {
        let mut open = Open::default();
        open.extend(0..self.kinds.len());
        // What each place had when it was last looked at, and how many calls and ways it had then:
        // the same again leads nowhere new.
        let mut past: Vec<(Kinds, usize, usize)> = Vec::new();
        // The methods that the calls are known to run.
        let mut runs: HashSet<(usize, MethodKey)> = HashSet::new();
        // Whose method an object of a class has.
        let mut owners: HashMap<(String, String), Option<String>> = HashMap::new();
        while let Some(n) = open.next() {
            past.resize_with(self.kinds.len().max(past.len()), Default::default);
            let (known, calls, ways) = &past[n];
            if *known == self.kinds[n] && *calls == self.called[n].len() && *ways == self.ways[n].len() {
                continue;
            }
            let (known, calls, ways) = std::mem::take(&mut past[n]);
            let all = self.kinds[n].clone();
            let new = all.without(&known);
            for i in 0..self.called[n].len() {
                let call = self.called[n][i];
                for c in if i < calls { &new } else { &all }.iter() {
                    let Call { class, method, direct, args, gives } = &self.calls[call];
                    let of = if *direct { class.as_str() } else { self.classes[c] };
                    let owner = owners
                        .entry((of.to_string(), method.clone()))
                        .or_insert_with(|| self.p.implementation(of, method));
                    let Some(owner) = owner.clone() else { continue };
                    let (k, args, gives) = ((owner, method.clone()), args.clone(), *gives);
                    let before = self.kinds.len();
                    if runs.insert((call, k.clone())) {
                        self.hand(&k, &args, Some(gives));
                        open.extend(args.into_iter().flatten());
                    }
                    let this = self.at(Place::This(k));
                    self.kinds[this].insert(c);
                    open.extend(before..self.kinds.len());
                    let result = self.result(&(self.owners[this].clone()));
                    open.extend([this, result]);
                }
            }
            let others = std::mem::take(&mut self.ways[n]);
            for (i, (to, class)) in others.iter().enumerate() {
                let only = class.map(|of| &self.below[of]);
                if self.kinds[*to].add(if i < ways { &new } else { &all }, only) {
                    open.extend([*to]);
                }
            }
            past[n] = (all, self.called[n].len(), others.len());
            self.ways[n] = others;
        }
    }
}

/// Whether the operation gives its first operand.
fn passes(op: &str) -> bool {
    matches!(op, "needed" | "non_null" | "same_value")
}

/// The types that the program says something is of.
fn types_of(p: &Closed) -> Vec<&Type> {
    let mut out: Vec<&Type> = p.classes.values().flat_map(|c| c.fields.iter().map(|f| &f.ty)).collect();
    out.extend(p.statics.iter().map(|s| &s.ty));
    let out = std::cell::RefCell::new(out);
    for m in p.methods.values() {
        out.borrow_mut().push(&m.ret);
        out.borrow_mut().extend(m.params.iter().map(|q| &q.ty));
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| out.borrow_mut().push(&e.ty), &mut |s| {
            if let StmtKind::Let { ty, .. } | StmtKind::Each { ty, .. } = &s.kind {
                out.borrow_mut().push(ty);
            }
        });
    }
    out.into_inner()
}

/// Which classes go together: each leads to the first of those it goes with, which has their number.
struct Kin {
    to: Vec<usize>,
    size: Vec<usize>,
}

impl Kin {
    fn new(classes: usize) -> Kin {
        Kin { to: (0..classes).collect(), size: vec![1; classes] }
    }

    fn of(&self, mut c: usize) -> usize {
        while self.to[c] != c {
            c = self.to[c];
        }
        c
    }

    fn is_alone(&self, c: usize) -> bool {
        self.size[self.of(c)] == 1
    }

    /// Whether that says more than was known.
    fn join(&mut self, all: impl IntoIterator<Item = usize>) -> bool {
        let mut all = all.into_iter();
        let Some(first) = all.next() else { return false };
        let mut more = false;
        for c in all {
            let (a, b) = (self.of(first), self.of(c));
            if a != b {
                self.to[a.max(b)] = a.min(b);
                self.size[a.min(b)] += self.size[a.max(b)];
                more = true;
            }
        }
        more
    }
}

/// The classes that go their own way.
struct Apart {
    /// Each with those above it that it has nothing to do with any more.
    from: BTreeMap<String, BTreeSet<String>>,
    /// The one class whose objects a place has.
    places: HashMap<Place, String>,
    first: HashMap<MethodKey, MethodKey>,
    /// The methods with code that such a class gets as its own.
    copies: Vec<(MethodKey, String)>,
}

/// How much code of others a class may get as its own.
const SHORT: usize = 40;

fn size(m: &Method) -> usize {
    let n = std::cell::Cell::new(0);
    let more = || n.set(n.get() + 1);
    walk(m.body.as_deref().unwrap_or_default(), &mut |_| more(), &mut |_| more());
    n.get()
}

impl Flow<'_> {
    /// The classes of objects that extend the class.
    fn below(&self, class: &str) -> Vec<usize> {
        self.classes.iter().enumerate().filter(|(_, c)| self.p.extends(c, class)).map(|(i, _)| i).collect()
    }

    /// The methods that objects of the class have from one above it, of which `own` are the methods.
    fn inherits(&self, class: &str, from: &str, own: &[&MethodKey]) -> Vec<MethodKey> {
        let runs = |k: &MethodKey| self.p.implementation(class, &k.1).as_deref() == Some(from);
        own.iter()
            .filter(|k| self.p.methods[**k].kind == MethodKind::Instance && runs(k))
            .copied()
            .cloned()
            .collect()
    }

    /// Whether objects can do without the class `from` above theirs, of which `own` are the methods.
    fn leaves(&self, from: &str, own: &[&MethodKey]) -> bool {
        let c = &self.p.classes[from];
        let empty = |m: &Method| {
            m.body.iter().flatten().all(|s| matches!(s.kind, StmtKind::Fields | StmtKind::Return(None)))
        };
        let mut ctors = own.iter().map(|k| &self.p.methods[*k]).filter(|m| m.kind == MethodKind::Ctor);
        matches!(c.kind, ClassKind::Interface | ClassKind::Class)
            && !c.absent
            && c.fields.iter().all(|f| f.is_static)
            && ctors.all(empty)
            && !self.direct.contains(from)
    }

    fn apart(&mut self) -> Option<Apart> {
        let p = self.p;
        // Whether objects are ever missing in a place says nothing of their class; what they go to does.
        let mut back: Vec<Vec<usize>> = vec![Vec::new(); self.kinds.len()];
        for (from, ways) in self.ways.iter().enumerate().filter(|(n, _)| self.kinds[*n].is_empty()) {
            ways.iter().for_each(|(to, _)| back[*to].push(from));
        }
        let mut open: Vec<usize> = (0..self.kinds.len()).filter(|n| !self.kinds[*n].is_empty()).collect();
        while let Some(n) = open.pop() {
            for from in std::mem::take(&mut back[n]) {
                let more = self.kinds[n].clone();
                if self.kinds[from].add(&more, None) {
                    open.push(from);
                }
            }
        }
        let used = crate::plan::used_types(p);
        let linked: Vec<&String> = p
            .classes
            .iter()
            .filter(|(n, c)| c.kind != ClassKind::Interface || used.contains(*n))
            .map(|(n, _)| n)
            .collect();
        let below: HashMap<&str, Vec<usize>> = linked.iter().map(|c| (c.as_str(), self.below(c))).collect();
        let supers: Vec<Vec<&str>> = self
            .classes
            .iter()
            .map(|own| linked.iter().map(|a| a.as_str()).filter(|a| a != own && p.extends(own, a)).collect())
            .collect();
        let mut methods: HashMap<&str, Vec<&MethodKey>> = HashMap::new();
        for k in p.methods.keys() {
            methods.entry(&k.0).or_default().push(k);
        }
        let methods = |class: &str| methods.get(class).map_or(&[][..], |own| &own[..]);
        let mut kin = Kin::new(self.classes.len());
        let this: HashSet<usize> =
            self.places.iter().filter(|(k, _)| matches!(k, Place::This(_))).map(|(_, n)| *n).collect();
        for (n, kinds) in self.kinds.iter().enumerate() {
            if !this.contains(&n) && !self.open.contains(&n) {
                kin.join(kinds.iter());
            }
        }
        for (a, b) in &self.same {
            kin.join(self.kinds[*a].iter().chain(self.kinds[*b].iter()));
        }
        for c in &self.tested {
            kin.join(self.below(c));
        }
        for (from, to, class) in &self.casts {
            if !self.kinds[*from].without(&self.kinds[*to]).is_empty() {
                kin.join(self.kinds[*from].iter().chain(self.below(class)));
            }
        }
        let shared = |kin: &Kin, class: &str| {
            let mut all = below[class].iter().map(|c| kin.of(*c));
            all.next().is_some_and(|first| all.any(|c| c != first))
        };
        // Those above a class that have others below them which it does not go with, and the interfaces
        // between it and them.
        let above = |kin: &Kin, c: usize| -> Vec<&str> {
            let all = &supers[c];
            let from: Vec<&str> = all.iter().copied().filter(|a| shared(kin, a)).collect();
            let stays = |a: &str| p.classes[a].kind == ClassKind::Class && !shared(kin, a);
            all.iter().copied().filter(|a| !stays(a) && from.iter().any(|f| p.extends(a, f))).collect()
        };
        // The class itself, and those above it that have nothing else below them.
        let stay = |kin: &Kin, c: usize| -> Vec<&str> {
            let all = p.all_supers(self.classes[c]);
            let stays = |a: &str| p.classes[a].kind == ClassKind::Class && !shared(kin, a);
            all.into_iter().filter(|a| *a == self.classes[c] || below.contains_key(a) && stays(a)).collect()
        };
        let alone = |kin: &Kin, c: usize| {
            let own = &p.classes[self.classes[c]];
            if !matches!(own.kind, ClassKind::Class | ClassKind::Record) || own.absent || !kin.is_alone(c) {
                return false;
            }
            let all = above(kin, c);
            let own_code = all.iter().flat_map(|a| self.inherits(self.classes[c], a, methods(a)));
            (all.is_empty() || stay(kin, c).iter().all(|a| !p.classes[*a].absent))
                && all.iter().all(|a| self.leaves(a, methods(a)))
                // What stands in for a class of the library is code of each that extends it.
                && own_code
                    .filter(|k| !k.0.starts_with("java."))
                    .map(|k| size(&p.methods[&k]))
                    .sum::<usize>()
                    <= SHORT
        };
        loop {
            let mut more = false;
            for class in &linked {
                if shared(&kin, class) {
                    let stay: Vec<usize> =
                        below[class.as_str()].iter().copied().filter(|c| !alone(&kin, *c)).collect();
                    more |= kin.join(stay);
                }
            }
            if !more {
                break;
            }
        }
        let mut from = BTreeMap::new();
        let mut copies = Vec::new();
        for c in 0..self.classes.len() {
            let all = above(&kin, c);
            if all.is_empty() || !alone(&kin, c) {
                continue;
            }
            let own = stay(&kin, c);
            for a in &all {
                // The last of its own classes that is below the other has the code from now on.
                let last = own.iter().rfind(|b| p.extends(b, a)).expect("the class itself is");
                copies.extend(self.inherits(last, a, methods(a)).into_iter().map(|k| (k, last.to_string())));
            }
            for b in own {
                let not: BTreeSet<String> =
                    all.iter().filter(|a| p.extends(b, a)).map(|a| a.to_string()).collect();
                if !not.is_empty() {
                    from.insert(b.to_string(), not);
                }
            }
        }
        let one = |n: usize| match self.kinds[n].iter().collect::<Vec<_>>()[..] {
            [c] => from.contains_key(self.classes[c]).then(|| self.classes[c].to_string()),
            _ => None,
        };
        let places = self
            .places
            .iter()
            .filter(|(_, n)| !self.open.contains(*n))
            .filter_map(|(k, n)| Some((k.clone(), one(*n)?)))
            .collect();
        (!from.is_empty()).then(|| Apart { places, first: self.first.clone(), copies, from })
    }
}

impl Apart {
    /// The class that a place has instead of the one it says.
    fn narrow(&self, place: &Place, ty: &Type) -> Type {
        if let (Type::Class(said, _), Some(own)) = (ty, self.places.get(place))
            && self.from[own].contains(said)
        {
            return Type::Class(own.clone(), Vec::new());
        }
        self.within(ty)
    }

    /// The type with the classes that containers and functions in it have.
    fn within(&self, ty: &Type) -> Type {
        ty.map(&mut |t| self.found(t))
    }

    fn found(&self, ty: &Type) -> Type {
        match ty {
            Type::Class(..) => self.narrow(&Place::Found(ty.clone()), ty),
            _ => self.within(ty),
        }
    }

    fn first(&self, k: &MethodKey) -> MethodKey {
        self.first.get(k).unwrap_or(k).clone()
    }

    fn method(&self, p: &Closed, k: &MethodKey) -> Method {
        let mut m = p.methods[k].clone();
        let first = self.first(k);
        m.ret = self.narrow(&Place::Result(first.clone()), &m.ret);
        for (i, q) in m.params.iter_mut().enumerate() {
            q.ty = self.narrow(&Place::Param(first.clone(), i), &q.ty);
        }
        if let Some(body) = &mut m.body {
            let local = |n: &str, ty: &Type| self.narrow(&Place::Local(k.clone(), n.to_string()), ty);
            every(body, &mut |s| match &mut s.kind {
                StmtKind::Let { name, ty, .. } | StmtKind::Each { name, ty, .. } => {
                    *ty = local(name, ty);
                }
                StmtKind::Try { resources, .. } => {
                    resources.iter_mut().for_each(|r| r.ty = local(&r.name, &r.ty));
                }
                _ => {}
            });
            rewrite_stmts(body, &mut |e| {
                if let ExprKind::Lambda { params, .. } = &mut e.kind {
                    params.iter_mut().for_each(|q| q.ty = local(&q.name, &q.ty));
                }
            });
        }
        let locals = locals(&m);
        if let Some(body) = &mut m.body {
            rewrite_stmts(body, &mut |e| self.expr(p, e, &locals));
        }
        m
    }

    /// The expression with what its parts are now.
    fn expr(&self, p: &Closed, e: &mut Expr, locals: &HashMap<String, Type>) {
        if let ExprKind::Is { e: of, class } = &e.kind
            && let (Type::Class(own, _), Type::Class(asked, _)) = (&of.ty, class)
            && let Some(from) = self.from.get(own)
        {
            let null = Expr { id: 0, ty: Type::Null, line: e.line, kind: ExprKind::Null };
            if from.contains(asked) || p.extends(own, asked) {
                e.kind = ExprKind::Binary { op: BinOp::Ne, l: of.clone(), r: Box::new(null) };
            } else if crate::infer::pure(of) {
                e.kind = ExprKind::Bool(false);
            }
            return;
        }
        if let ExprKind::Cast(of) = &e.kind
            && let (Type::Class(own, _), Type::Class(asked, _)) = (&of.ty, &e.ty)
            && (own == asked || self.from.get(own).is_some_and(|f| f.contains(asked)))
        {
            *e = (**of).clone();
            return;
        }
        if let ExprKind::Call { class, on, recv: Some(r), .. } = &mut e.kind
            && let Type::Class(own, _) = &r.ty
            && self.from.get(own).is_some_and(|f| f.contains(class))
        {
            (*class, *on) = (own.clone(), Some(r.ty.clone()));
        }
        if !matches!(e.ty, Type::Class(..)) {
            e.ty = self.within(&e.ty);
            return;
        }
        let given = |body: &[Stmt]| {
            let mut out = None;
            walk(body, &mut |_| {}, &mut |s| {
                if let StmtKind::Yield(e) = &s.kind
                    && matches!(e.ty, Type::Class(..))
                {
                    out = Some(e.ty.clone());
                }
            });
            out
        };
        e.ty = match &e.kind {
            // What a test has found out about the object stays known.
            ExprKind::Local(n) => {
                let own = locals.get(n).unwrap_or(&e.ty);
                let more =
                    matches!((&e.ty, own), (Type::Class(is, _), Type::Class(own, _)) if p.extends(is, own));
                if more { e.ty.clone() } else { own.clone() }
            }
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                self.narrow(&Place::Field(class.clone(), name.clone()), &e.ty)
            }
            ExprKind::Call { class, method, .. } => {
                let k =
                    p.implementation(class, method).or_else(|| p.targets(class, method).pop().map(|t| t.1));
                match k {
                    Some(owner) => self.narrow(&Place::Result(self.first(&(owner, method.clone()))), &e.ty),
                    None => e.ty.clone(),
                }
            }
            ExprKind::Cond { t, e: other, .. } => {
                let side = if matches!(t.ty, Type::Class(..)) { t } else { other };
                if self.told(&side.ty, &e.ty) { side.ty.clone() } else { e.ty.clone() }
            }
            ExprKind::Assign { target, .. } => target.ty.clone(),
            ExprKind::Op(op, args) if passes(op) => args[0].ty.clone(),
            ExprKind::Op(..) | ExprKind::Index { .. } => self.found(&e.ty),
            ExprKind::Match { arms, .. } => {
                let ty = arms.iter().find_map(|a| given(&a.body)).filter(|t| self.told(t, &e.ty));
                ty.unwrap_or_else(|| e.ty.clone())
            }
            _ => e.ty.clone(),
        };
    }

    /// Whether the class is what a place has instead of the one it says.
    fn told(&self, own: &Type, said: &Type) -> bool {
        matches!((own, said), (Type::Class(own, _), Type::Class(said, _)) if self.from.get(own).is_some_and(|f| f.contains(said)))
    }

    fn program(&self, p: &mut Closed) {
        let old = p.clone();
        let none = HashMap::new();
        for (k, m) in &mut p.methods {
            *m = self.method(&old, k);
        }
        for (name, c) in &mut p.classes {
            for f in &mut c.fields {
                f.ty = self.narrow(&Place::Field(name.clone(), f.name.clone()), &f.ty);
                f.init.iter_mut().for_each(|e| rewrite(e, &mut |e| self.expr(&old, e, &none)));
            }
            for k in &mut c.constants {
                k.args.iter_mut().for_each(|e| rewrite(e, &mut |e| self.expr(&old, e, &none)));
            }
        }
        for s in &mut p.statics {
            s.ty = self.narrow(&Place::Field(s.class.clone(), s.name.clone()), &s.ty);
            s.init.iter_mut().for_each(|e| rewrite(e, &mut |e| self.expr(&old, e, &none)));
        }
        let mut numbers = Numbers::take(p);
        for (k, class) in &self.copies {
            let mut m = p.methods[k].clone();
            let own = Type::Class(class.clone(), Vec::new());
            let locals = locals(&m);
            rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
                if matches!(e.kind, ExprKind::This) {
                    e.ty = own.clone();
                }
                self.expr(&old, e, &locals);
                let from = e.id;
                e.id = numbers.id();
                numbers.copy(from, e.id);
            });
            p.methods.insert((class.clone(), k.1.clone()), m);
            p.declared.insert((class.clone(), k.1.clone()));
        }
        numbers.give_back(p);
        for (class, from) in &self.from {
            let above: Vec<String> = old.all_supers(class).into_iter().map(str::to_string).collect();
            for a in above.iter().filter(|a| !from.contains(*a)) {
                let Some(c) = p.classes.get_mut(a) else { continue };
                c.supers.retain(|s| !matches!(s, Type::Class(n, _) if from.contains(n)));
            }
        }
        p.settle();
    }
}

/// What the locals of the method are.
fn locals(m: &Method) -> HashMap<String, Type> {
    let out: HashMap<String, Type> = m.params.iter().map(|q| (q.name.clone(), q.ty.clone())).collect();
    let out = std::cell::RefCell::new(out);
    walk(
        m.body.as_deref().unwrap_or_default(),
        &mut |e| match &e.kind {
            ExprKind::Lambda { params, .. } => {
                out.borrow_mut().extend(params.iter().map(|q| (q.name.clone(), q.ty.clone())));
            }
            ExprKind::Match { arms, .. } => {
                for q in arms.iter().flat_map(|a| &a.pats) {
                    bound(q, &mut |n, ty| _ = out.borrow_mut().insert(n.to_string(), ty.clone()));
                }
            }
            _ => {}
        },
        &mut |s| match &s.kind {
            StmtKind::Let { name, ty, .. } | StmtKind::Each { name, ty, .. } => {
                out.borrow_mut().insert(name.clone(), ty.clone());
            }
            StmtKind::Try { resources, .. } => {
                out.borrow_mut().extend(resources.iter().map(|r| (r.name.clone(), r.ty.clone())));
            }
            _ => {}
        },
    );
    out.into_inner()
}

/// The names that a pattern gives, each with its class.
fn bound(q: &Pat, f: &mut dyn FnMut(&str, &Type)) {
    match q {
        Pat::Type { class, bind: Some(n) } => f(n, class),
        Pat::Record { subs, .. } => subs.iter().for_each(|q| bound(q, f)),
        _ => {}
    }
}

/// Every statement, also those in the functions and switches of expressions.
pub fn every(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Stmt)) {
    for s in body {
        f(s);
        own_bodies(s, &mut |b| every(b, f));
        inner_bodies(s, &mut |b| every(b, f));
    }
}

/// Code that was put into a method from one above it, or from what another object does with this one,
/// can still have `this` as one of what that said: it is of the method's own class.
fn own_this(p: &mut Closed) {
    let all = p.clone();
    for (k, m) in p.methods.iter_mut().filter(|(_, m)| m.kind != MethodKind::Static) {
        let own = Type::Class(k.0.clone(), Vec::new());
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| match &mut e.kind {
            ExprKind::This => e.ty = own.clone(),
            ExprKind::Call { class, on, recv: Some(r), direct: false, .. }
                if matches!(r.kind, ExprKind::This) && *class != k.0 && all.extends(&k.0, class) =>
            {
                (*class, *on) = (k.0.clone(), Some(own.clone()));
            }
            _ => {}
        });
    }
}

/// Takes classes apart that have the same one above them, where no place has objects of both.
pub fn apart(p: &mut Closed) -> bool {
    own_this(p);
    let mut changed = false;
    // What one class has can be of another one that goes its own way next.
    for _ in 0..4 {
        let found = {
            let mut flow = Flow::new(p);
            flow.program();
            flow.solve();
            flow.apart()
        };
        let Some(apart) = found else { break };
        apart.program(p);
        changed = true;
    }
    if changed {
        simplify(p);
        dissolved(p);
    }
    changed
}
