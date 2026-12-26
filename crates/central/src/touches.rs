//! What running a piece of the program can read and change. Where a loop over a field's list never
//! comes back to that field, the list can be taken out of it for the loop, and all else of the
//! object is free meanwhile. And two parts of an expression can change places only where neither
//! can tell.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::spread::{Place, Places, spread};
use hashbrown::{HashMap, HashSet};

/// What the library calls on the program's objects without the program saying so.
pub const UNSAID: [&str; 5] = ["toString/0", "equals/1", "hashCode/0", "compareTo/1", "literal/0"];

/// Which containers there can be: a bit for each kind. Two of other kinds are never the same one.
type Kinds = u32;

/// What changes when something is taken from an iterator: nothing else has it.
const ITERATORS: Kinds = 1;

/// The kinds of containers that a value of the type can be. What a variable of a library's type says
/// of its elements need not be all of the truth, so that lists and tables of objects are of one kind,
/// and so are arrays of them, which a list can stand for.
fn kinds(t: &Type) -> Kinds {
    let element = |t: &Type, boxed: bool| match t {
        Type::Boxed(t) if boxed => 1 << (8 + prim(t)),
        Type::Str => 1 << 24,
        t if t.is_prim() => 1 << (if boxed { 8 } else { 16 } + prim(t)),
        Type::Array(_) | Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..) => 1 << 25 | 1 << 26,
        Type::Any | Type::Var(_) | Type::Boxed(_) => Kinds::MAX,
        _ => 1 << 25,
    };
    match t {
        Type::Array(t) => element(t, false),
        Type::List(t) | Type::Deque(t) | Type::Set(t) => element(t, true),
        Type::Map(k, v) => element(k, true) | element(v, true) | 1 << 25,
        Type::Iter(_) | Type::Stream(_) => ITERATORS,
        Type::Builder => 1 << 1,
        Type::Random => 1 << 2,
        Type::Input => 1 << 3,
        Type::Lib(name) if crate::kinds::is_atomic(name) => 1 << 4,
        _ => Kinds::MAX,
    }
}

/// A number below 8 for a type that is not an object.
pub fn prim(t: &Type) -> u32 {
    match t {
        Type::Bool => 0,
        Type::I8 | Type::U8 => 1,
        Type::I16 => 2,
        Type::I32 | Type::Size | Type::Index => 3,
        Type::I64 => 4,
        Type::Char => 5,
        Type::F32 => 6,
        _ => 7,
    }
}

/// The kinds of all containers in a value of the type, itself included.
fn within(t: &Type) -> Kinds {
    let own = match t {
        Type::Class(..) | Type::Fn(..) | Type::Str | Type::Void | Type::Null | Type::Boxed(_) => 0,
        t if t.is_prim() => 0,
        Type::Opt(_) | Type::Entry(..) | Type::Tuple(_) => 0,
        t => kinds(t),
    };
    match t {
        Type::Class(..) | Type::Fn(..) => own,
        t => t.parts().iter().fold(own, |all, t| all | within(t)),
    }
}

/// What a piece of the program does, what it calls included.
#[derive(Default, Clone)]
pub struct Deeds {
    /// The fields and statics that it reads or changes.
    places: Places,
    /// Those that it gives another value.
    given: Places,
    /// Those whose container it changes.
    changed: Places,
    /// The kinds of the containers that it changes and does not have from a field.
    loose: Kinds,
    /// The kinds of all containers that it changes.
    changes: Kinds,
    /// The kinds of those that it looks into.
    looks: Kinds,
    /// It does something that others can tell: it changes something, prints or fails.
    acts: bool,
    /// It prints.
    prints: bool,
    /// It asks or changes something outside of the program, such as the time or what is read next.
    outside: bool,
    /// The classes that it makes objects of, each as a place without a name.
    makes: Places,
}

impl Deeds {
    /// Adds what the other does, and says whether that is anything new.
    fn join(&mut self, other: &Deeds) -> bool {
        let flags = |d: &Deeds| (d.loose, d.changes, d.looks, d.acts, d.prints, d.outside);
        let before = flags(self);
        let mut new = self.places.join(&other.places);
        new |= self.given.join(&other.given);
        new |= self.changed.join(&other.changed);
        new |= self.makes.join(&other.makes);
        self.loose |= other.loose;
        self.changes |= other.changes;
        self.looks |= other.looks;
        self.acts |= other.acts;
        self.prints |= other.prints;
        self.outside |= other.outside;
        new || flags(self) != before
    }

    /// Whether it can ask for the field or static, or give it another value.
    pub fn asks(&self, place: &Place) -> bool {
        self.places.contains(place)
    }

    /// Whether it prints, or asks for something outside of the program.
    pub fn shows(&self) -> bool {
        self.prints || self.outside
    }

    /// Whether it does something that others can tell.
    pub fn acts(&self) -> bool {
        self.acts
    }

    /// Whether it can give the field or static another value.
    pub fn gives(&self, class: &str, name: &str) -> bool {
        self.given.contains(&(class.to_string(), name.to_string()))
    }

    /// Whether it can change what is in a container.
    pub fn changes_elements(&self) -> bool {
        self.changes != 0
    }

    /// Whether `other` can see what this changes. A container is the same one after a change: only
    /// what looks into it can tell.
    fn shows_in(&self, other: &Deeds) -> bool {
        self.given.meets(&other.places)
            || self.loose & other.looks != 0
            || other.looks != 0 && self.changed.meets(&other.places)
    }
}

#[derive(Default)]
struct Found {
    deeds: Deeds,
    calls: HashSet<MethodKey>,
    /// It runs functions that are kept in values: what stands for all those of such a type.
    kept: HashSet<MethodKey>,
}

/// What stands for all functions that are kept in values and take and give the same as one of the
/// type, as far as numbers go: what a variable says of objects need not be all of the truth.
fn functions(t: &Type) -> MethodKey {
    let short = |t: &Type| match t {
        t if t.is_prim() => format!("{t:?}"),
        _ => "_".to_string(),
    };
    let name = match t {
        Type::Fn(params, result) => {
            let params: Vec<String> = params.iter().map(short).collect();
            format!("functions ({}) {}", params.join(" "), if **result == Type::Void { "" } else { "_" })
        }
        _ => "functions".to_string(),
    };
    (String::new(), name)
}

impl Found {
    /// Adds what running the body of a function does.
    fn keep(&mut self, p: &Closed, body: &[Stmt]) {
        let found = look(p, body);
        self.deeds.join(&found.deeds);
        self.calls.extend(found.calls);
        self.kept.extend(found.kept);
    }
}

/// What each method does, and which of the functions that it is given it runs itself, by their places.
/// What those do is not part of what it does: that is up to who gives them to it.
#[derive(Default)]
pub struct Touches(HashMap<MethodKey, Deeds>, HashSet<(MethodKey, usize)>);

impl Touches {
    pub fn find(p: &Closed) -> Touches {
        let (mut does, mut calls) = (HashMap::new(), HashMap::new());
        let mut add = |k: MethodKey, mut found: Found| {
            found.calls.extend(found.kept);
            does.insert(k.clone(), found.deeds);
            calls.insert(k, found.calls);
        };
        let parts = for_subclasses(p);
        // What the functions kept in values do, all of a type together.
        let mut kept: HashMap<MethodKey, Found> = HashMap::new();
        let mut keep = |e: &Expr| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                kept.entry(functions(&e.ty)).or_default().keep(p, body);
            }
        };
        for (k, m) in &p.methods {
            let body = m.body.as_deref().unwrap_or_default();
            let mut found = look_in(p, body, &functions_given(m));
            // Nobody has seen the object before.
            if m.kind == MethodKind::Ctor && !parts.contains(k) {
                found.deeds.given = given_to_others(body);
            }
            add(k.clone(), found);
            walk(body, &mut keep, &mut |_| {});
        }
        for e in p.statics.iter().filter_map(|s| s.init.as_ref()) {
            walk_expr(e, &mut keep, &mut |_| {});
        }
        // Where the type says nothing, it can be any of them, and any call can run one of no type.
        let any = functions(&Type::Any);
        let untyped = (String::new(), "functions of no type".to_string());
        add(untyped.clone(), kept.remove(&any).unwrap_or_default());
        let all = kept.keys().cloned().chain([untyped.clone()]).collect();
        add(any, Found { calls: all, ..Found::default() });
        for (k, mut found) in kept {
            found.calls.insert(untyped.clone());
            add(k, found);
        }
        add(unsaid(), Found { calls: p.unsaid().cloned().collect(), ..Found::default() });
        spread(&mut does, &calls, Deeds::join);
        Touches(does, run_at_once(p))
    }

    /// Whether the call can run the function that it gives as its argument `i` before it is over.
    fn runs(&self, p: &Closed, call: &Expr, i: usize) -> bool {
        match &call.kind {
            ExprKind::Call { class, method, direct, .. } => {
                let runs = |of: String| self.1.contains(&(((of), method.clone()), i));
                match direct {
                    true => runs(p.implementation(class, method).unwrap_or_else(|| class.clone())),
                    false => p.targets(class, method).into_iter().any(|(_, o)| runs(o)),
                }
            }
            ExprKind::New { ctor, .. } => match &call.ty {
                Type::Class(c, _) => self.1.contains(&((c.clone(), ctor.clone()), i)),
                _ => true,
            },
            _ => true,
        }
    }

    /// The statement without the functions in it that only something later runs.
    pub fn at_once(&self, p: &Closed, s: &Stmt) -> Stmt {
        let mut out = s.clone();
        rewrite_stmt(&mut out, &mut |e| match &e.kind {
            ExprKind::Call { .. } | ExprKind::New { .. } => {
                let of = e.clone();
                let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &mut e.kind else { return };
                let later = args.iter_mut().enumerate().filter(|(i, _)| !self.runs(p, &of, *i));
                later.for_each(|(_, a)| without_body(a));
            }
            ExprKind::Assign { .. } => {
                let ExprKind::Assign { value, .. } = &mut e.kind else { return };
                without_body(value);
            }
            _ => {}
        });
        out
    }

    /// What the method does.
    pub fn of(&self, method: &MethodKey) -> Option<&Deeds> {
        self.0.get(method)
    }

    /// What functions do that a call is given, but for those that are written there.
    pub fn handed(&self, args: &[Expr]) -> Vec<&Deeds> {
        let mut out = Vec::new();
        args.iter().for_each(|a| handed(a, &HashSet::new(), &mut |t| out.extend(self.0.get(&functions(t)))));
        out
    }

    /// Whether the method runs a function that it is given.
    pub fn runs_given(&self, method: &MethodKey) -> bool {
        self.1.iter().any(|(k, _)| k == method)
    }

    /// Whether the method prints something.
    pub fn prints(&self, method: &MethodKey) -> bool {
        self.0.get(method).is_some_and(|d| d.prints)
    }

    /// Whether it matters when `body` runs, or how often: it prints, or asks for what is not the
    /// program's own.
    pub fn tells(&self, p: &Closed, body: &[Stmt]) -> bool {
        let deeds = self.deeds(p, body);
        deeds.prints || deeds.outside
    }

    /// Whether running `body` can touch the field.
    pub fn touched(&self, p: &Closed, body: &[Stmt], place: &Place) -> bool {
        self.deeds(p, body).places.contains(place)
    }

    /// Whether the program can tell in which order the two are worked out.
    pub fn ordered(&self, p: &Closed, one: &Expr, other: &Expr) -> bool {
        if matches!(one.kind, ExprKind::Str(_) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Null) {
            return false;
        }
        if matches!(one.kind, ExprKind::Local(_)) && one.ty.is_prim() {
            // Nothing else can reach a number that a local has.
            return assigns_local_of(other, one);
        }
        let of = |e: &Expr| self.deeds(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
        let (a, b) = (of(one), of(other));
        if assigns_local_of(one, other) || assigns_local_of(other, one) {
            return true;
        }
        a.acts && b.acts || a.shows_in(&b) || b.shows_in(&a)
    }

    /// Whether the two come to different things in the other order, but for which of them fails first.
    pub fn meet(&self, p: &Closed, one: &[Stmt], other: &[Stmt]) -> bool {
        let (a, b) = (self.deeds(p, one), self.deeds(p, other));
        let shows = a.outside || a.prints;
        a.shows_in(&b)
            || b.shows_in(&a)
            || a.given.meets(&b.given)
            || a.changed.meets(&b.changed)
            || a.loose & b.changes != 0
            || b.loose & a.changes != 0
            || shows && (b.outside || b.prints)
    }

    /// Whether running `body` can make an object of one of the classes.
    pub fn makes(&self, p: &Closed, body: &[Stmt], of: &dyn Fn(&str) -> bool) -> bool {
        self.deeds(p, body).makes.any(|(class, _)| of(class))
    }

    /// Whether running `body` can change what working out `e` gives.
    pub fn changes(&self, p: &Closed, body: &[Stmt], e: &Expr) -> bool {
        let deeds = self.deeds(p, body);
        let of = self.deeds(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
        deeds.shows_in(&of)
    }

    /// Whether one of the two changes a field, or what is in it, that the other asks for.
    pub fn clash(&self, p: &Closed, one: &[Stmt], other: &[Stmt]) -> bool {
        let (a, b) = (self.deeds(p, one), self.deeds(p, other));
        let shows = |a: &Deeds, b: &Deeds| a.given.meets(&b.places) || a.changed.meets(&b.places);
        shows(&a, &b) || shows(&b, &a)
    }

    /// Whether running `body` can change something that it did not make itself.
    pub fn alters(&self, p: &Closed, body: &[Stmt]) -> bool {
        let deeds = self.deeds(p, body);
        deeds.changes_elements() || !deeds.given.is_empty()
    }

    /// Whether working out `e` can give the field or static another value.
    pub fn gives(&self, p: &Closed, e: &Expr, class: &str, name: &str) -> bool {
        self.gives_in(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }], class, name)
    }

    /// The same for running `body`.
    pub fn gives_in(&self, p: &Closed, body: &[Stmt], class: &str, name: &str) -> bool {
        self.deeds(p, body).gives(class, name)
    }

    /// Whether running `body` can change what is in a container.
    pub fn changes_elements(&self, p: &Closed, body: &[Stmt]) -> bool {
        self.deeds(p, body).changes_elements()
    }

    /// Whether running `body` can change what is in a container like those of the type.
    pub fn changes_like(&self, p: &Closed, body: &[Stmt], like: &Type) -> bool {
        self.deeds(p, body).changes & within(like) != 0
    }

    /// Whether working out `value` gives another container to the field that `at` says.
    pub fn replaces(&self, p: &Closed, value: &Expr, at: &Expr) -> bool {
        let deeds = self.deeds(p, &[Stmt { line: value.line, kind: StmtKind::Expr(value.clone()) }]);
        let mut found = false;
        walk_expr(
            at,
            &mut |e| {
                if let ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } = &e.kind {
                    found |= deeds.given.contains(&(class.clone(), name.clone()));
                }
            },
            &mut |_| {},
        );
        found
    }

    /// Whether working out `e` does nothing that can be told, and reads no field that can hold one
    /// of the containers `kinds`.
    pub fn quiet(&self, p: &Closed, e: &Expr, kinds: &[&Type]) -> bool {
        let deeds = self.deeds(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
        let holds = |(class, name): &Place| {
            let field = p.classes.get(class).and_then(|c| c.fields.iter().find(|f| &f.name == name));
            let fixed = || p.statics.iter().find(|s| &s.class == class && &s.name == name).map(|s| &s.ty);
            field.map(|f| &f.ty).or_else(fixed).is_none_or(|t| !t.is_prim() && kinds.contains(&t))
        };
        !deeds.acts && !deeds.places.any(holds)
    }

    fn deeds(&self, p: &Closed, body: &[Stmt]) -> Deeds {
        let mut f = look(p, body);
        for c in f.calls.iter().chain(&f.kept) {
            if let Some(more) = self.0.get(c) {
                f.deeds.join(more);
            }
        }
        f.deeds
    }
}

/// The constructors that others begin with: what they assign belongs to an object that is in use.
pub fn for_subclasses(p: &Closed) -> HashSet<MethodKey> {
    let mut out = HashSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                out.insert((c.clone(), ctor.clone()));
            }
        });
    }
    out
}

/// The fields and statics that `body` itself gives another value, but for those of `this`.
pub fn given_to_others(body: &[Stmt]) -> Places {
    let mut out = Places::default();
    walk(
        body,
        &mut |e| {
            let (ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }) = &e.kind else { return };
            match &target.kind {
                ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This) => {}
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    out.insert((class.clone(), name.clone()));
                }
                _ => {}
            }
        },
        &mut |_| {},
    );
    out
}

/// Whether `place` is a field of an object that the method `body` has made itself, and that nothing
/// else has got by the time the statement with `place` is done.
pub fn only_here(p: &Closed, body: &[Stmt], place: &Expr) -> bool {
    let ExprKind::Field { obj, .. } = &place.kind else { return false };
    let ExprKind::Local(name) = &obj.kind else { return false };
    let mut out = false;
    crate::nexts::lists(body, &mut |list| {
        let made = list.iter().position(|s| match &s.kind {
            StmtKind::Let { name: n, init: Some(e), .. } => n == name && made_apart(p, e),
            _ => false,
        });
        for s in made.map_or(&[][..], |at| &list[at + 1..]) {
            // How often the object is asked for, and how often only for a field.
            let (mut asked, mut fields, mut here) = (0, 0, false);
            let of_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
            walk_stmt(
                s,
                &mut |e| {
                    asked += usize::from(of_it(e));
                    fields += usize::from(matches!(&e.kind, ExprKind::Field { obj, .. } if of_it(obj)));
                    here |= e.id != 0 && e.id == place.id;
                },
                &mut |_| {},
            );
            if here || asked > fields {
                out |= here && asked == fields;
                return;
            }
        }
    });
    out
}

/// Whether `e` makes an object whose constructors tell nothing else of it.
fn made_apart(p: &Closed, e: &Expr) -> bool {
    let (ctor, class) = match (&e.kind, &e.ty) {
        (ExprKind::New { ctor, .. }, Type::Class(class, _)) => (ctor, class),
        (ExprKind::Cast(e), _) => return made_apart(p, e),
        // What a front end has for an object with the same fields as another one.
        (ExprKind::Call { method, .. }, _) => return method == "<copy>",
        _ => return false,
    };
    let mut at = Some((class.clone(), ctor.clone()));
    while let Some(k) = at.take() {
        let Some(m) = p.methods.get(&k) else { return false };
        let (mut asked, mut fields) = (0, 0);
        let this = |e: &Expr| matches!(e.kind, ExprKind::This);
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                asked += usize::from(this(e));
                fields += usize::from(matches!(&e.kind, ExprKind::Field { obj, .. } if this(obj)));
            },
            &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                    at = Some((c.clone(), ctor.clone()));
                }
            },
        );
        if asked > fields {
            return false;
        }
    }
    true
}

/// The methods that running `body` calls itself, those that the library calls for it included.
pub fn calls(p: &Closed, body: &[Stmt]) -> HashSet<MethodKey> {
    let mut calls = look(p, body).calls;
    if calls.remove(&unsaid()) {
        calls.extend(p.unsaid().cloned());
    }
    calls
}

/// The same, but for what gives the statics that it uses their values.
pub fn calls_later(p: &Closed, body: &[Stmt]) -> HashSet<MethodKey> {
    let mut found = Found::default();
    look_at(p, body, &HashSet::new(), &mut found, &mut Vec::new());
    if found.calls.remove(&unsaid()) {
        found.calls.extend(p.unsaid().cloned());
    }
    found.calls
}

/// The same as [`calls`], with [`unsaid`] for all those that the library can call.
pub fn direct_calls(p: &Closed, body: &[Stmt]) -> HashSet<MethodKey> {
    look(p, body).calls
}

/// What stands for all methods that the library can call without the program saying so.
pub fn unsaid() -> MethodKey {
    (String::new(), "unsaid".to_string())
}

/// Takes what the function does away, if it is one.
fn without_body(e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Lambda { body, .. } => body.clear(),
        ExprKind::Cast(e) => without_body(e),
        ExprKind::Cond { t, e, .. } => {
            without_body(t);
            without_body(e);
        }
        _ => {}
    }
}

/// The parameters of the method that are functions, and stay those that it was given.
fn functions_given(m: &Method) -> HashSet<&str> {
    let body = m.body.as_deref().unwrap_or_default();
    let of = m.params.iter().filter(|q| matches!(q.ty, Type::Fn(..)));
    of.map(|q| q.name.as_str()).filter(|n| !crate::specialize::assigns(body, n)).collect()
}

/// The methods that run a function which they are given, or hand it on to one that does, each with the
/// place of that parameter.
fn run_at_once(p: &Closed) -> HashSet<(MethodKey, usize)> {
    let mut out: HashSet<(MethodKey, usize)> = HashSet::new();
    // Who gives its own parameter to which one of another method.
    let mut on: HashMap<(MethodKey, usize), Vec<(MethodKey, usize)>> = HashMap::new();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        for (i, q) in m.params.iter().enumerate().filter(|(_, q)| matches!(q.ty, Type::Fn(..))) {
            let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if *n == q.name);
            let mut look = |e: &Expr| match &e.kind {
                ExprKind::Op(_, args) if args.iter().any(is) => {
                    out.insert((k.clone(), i));
                }
                ExprKind::Call { .. } | ExprKind::New { .. } => {
                    let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &e.kind else { return };
                    for (j, _) in args.iter().enumerate().filter(|(_, a)| is(a)) {
                        for to in crate::there::targets(p, e) {
                            on.entry((to, j)).or_default().push((k.clone(), i));
                        }
                    }
                }
                _ => {}
            };
            walk(body, &mut look, &mut |_| {});
            walk(body, &mut |_| {}, &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, args } = &s.kind {
                    for (j, _) in args.iter().enumerate().filter(|(_, a)| is(a)) {
                        on.entry(((c.clone(), ctor.clone()), j)).or_default().push((k.clone(), i));
                    }
                }
            });
        }
    }
    let mut work: Vec<(MethodKey, usize)> = out.iter().cloned().collect();
    while let Some(known) = work.pop() {
        for from in on.remove(&known).unwrap_or_default() {
            if out.insert(from.clone()) {
                work.push(from);
            }
        }
    }
    out
}

fn look(p: &Closed, body: &[Stmt]) -> Found {
    look_in(p, body, &HashSet::new())
}

/// The same for the body of a method that is `given` functions under these names.
fn look_in(p: &Closed, body: &[Stmt], given: &HashSet<&str>) -> Found {
    let mut out = Found::default();
    let mut statics: Vec<Place> = Vec::new();
    look_at(p, body, given, &mut out, &mut statics);
    // The first use of a static makes its value.
    let mut seen: HashSet<Place> = HashSet::new();
    while let Some(place) = statics.pop() {
        if seen.insert(place.clone())
            && let Some(init) = p.statics.iter().find(|s| (&s.class, &s.name) == (&place.0, &place.1))
            && let Some(e) = &init.init
        {
            let value = [Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }];
            look_at(p, &value, &HashSet::new(), &mut out, &mut statics);
        }
    }
    out
}

/// The functions that `e` hands to a method, by their types, but for those that are written there: what
/// these do is seen as it is. And but for those that the method itself is `given`.
fn handed<'a>(e: &'a Expr, given: &HashSet<&str>, f: &mut dyn FnMut(&'a Type)) {
    match &e.kind {
        ExprKind::Lambda { .. } | ExprKind::Null => {}
        ExprKind::Local(n) if given.contains(n.as_str()) => {}
        ExprKind::Cast(e) => handed(e, given, f),
        ExprKind::Cond { t, e, .. } => {
            handed(t, given, f);
            handed(e, given, f);
        }
        _ if matches!(e.ty, Type::Fn(..)) => f(&e.ty),
        _ => {}
    }
}

fn look_at<'a>(
    p: &Closed,
    body: &'a [Stmt],
    given: &HashSet<&str>,
    out: &mut Found,
    statics: &mut Vec<Place>,
) {
    // The containers that it makes itself: nobody else sees what it does to them.
    let mut own: HashSet<&str> = HashSet::new();
    let mut others: HashSet<&str> = HashSet::new();
    let mut under: Vec<MethodKey> = Vec::new();
    let mut fails = false;
    let mut gone_through: Kinds = 0;
    let mut assigns = |e: &'a Expr| {
        if let ExprKind::Assign { target, value } = &e.kind
            && let ExprKind::Local(n) = &target.kind
            && !fresh(value)
        {
            others.insert(n);
        }
    };
    walk(body, &mut assigns, &mut |s| match &s.kind {
        StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
            under.push((c.clone(), ctor.clone()));
            args.iter().for_each(|a| handed(a, given, &mut |t| _ = out.kept.insert(functions(t))));
        }
        StmtKind::Let { name, init: Some(e), .. } if fresh(e) => {
            own.insert(name);
        }
        StmtKind::Throw(_) => fails = true,
        StmtKind::Each { over, .. } => gone_through |= within(&over.ty),
        _ => {}
    });
    own.retain(|n| !others.contains(n));
    out.calls.extend(under);
    // What it makes texts of, and what the library compares for it.
    let (mut told, mut compared): (HashSet<&Type>, HashSet<&Type>) = (HashSet::new(), HashSet::new());
    let deeds = &mut out.deeds;
    deeds.acts |= fails;
    deeds.looks |= gone_through;
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Field { class, name, .. } => {
                deeds.places.insert((class.clone(), name.clone()));
            }
            ExprKind::Static { class, name } => {
                deeds.places.insert((class.clone(), name.clone()));
                statics.push((class.clone(), name.clone()));
            }
            ExprKind::Index { array, .. } => deeds.looks |= kinds(&array.ty),
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    deeds.given.insert((class.clone(), name.clone()));
                    deeds.acts = true;
                }
                // Only the method itself can tell.
                ExprKind::Local(_) => {}
                ExprKind::Index { array, .. } => change(array, &own, deeds),
                _ => change(target, &own, deeds),
            },
            ExprKind::Call { class, method, direct, args, .. } => {
                args.iter().for_each(|a| handed(a, given, &mut |t| _ = out.kept.insert(functions(t))));
                if *direct {
                    out.calls.insert((class.clone(), method.clone()));
                } else {
                    out.calls.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
                }
            }
            ExprKind::New { ctor, args } => {
                args.iter().for_each(|a| handed(a, given, &mut |t| _ = out.kept.insert(functions(t))));
                if let Type::Class(c, _) = &e.ty {
                    out.calls.insert((c.clone(), ctor.clone()));
                    deeds.makes.insert((c.clone(), String::new()));
                }
            }
            ExprKind::Concat(args) => told.extend(args.iter().map(|a| &a.ty).filter(|t| holds_objects(t))),
            ExprKind::Op(name, args) => {
                args.iter().for_each(|a| handed(a, given, &mut |t| _ = out.kept.insert(functions(t))));
                if let ("call", Some(f)) = (name.as_str(), args.first())
                    && !matches!(f.ty, Type::Fn(..))
                {
                    out.kept.insert(functions(&f.ty));
                }
                deeds.looks |= args.iter().fold(0, |all, a| all | within(&a.ty));
                let prints = name.starts_with("out.") || name.starts_with("err.");
                deeds.prints |= prints;
                // What it prints stays as it is.
                deeds.acts |= prints;
                if crate::waits::lets_others(name) {
                    let fields =
                        p.classes.iter().flat_map(|(c, k)| k.fields.iter().map(move |x| (c, &x.name)));
                    let fields = fields.chain(p.statics.iter().map(|s| (&s.class, &s.name)));
                    fields.for_each(|(c, n)| deeds.given.insert((c.clone(), n.clone())));
                    (deeds.acts, deeds.outside) = (true, true);
                    (deeds.loose, deeds.changes) = (Kinds::MAX, Kinds::MAX);
                } else if ["fs.", "json.read", "sys.", "time."].iter().any(|n| name.starts_with(n)) {
                    (deeds.acts, deeds.outside) = (true, true);
                } else if name == crate::made::MADE {
                    deeds.acts = true;
                } else if !reads(name) && !prints {
                    match changed(name, args) {
                        // Taking something away through an iterator changes what it goes through.
                        Some(a) if matches!(name.as_str(), "iter.remove" | "iter.set") => {
                            change_of(a, Kinds::MAX, &HashSet::new(), deeds);
                        }
                        Some(a) if !a.ty.is_prim() => change(a, &own, deeds),
                        _ => (deeds.acts, deeds.outside) = (true, true),
                    }
                }
                if !silent(name) {
                    compared.extend(args.iter().map(|a| &a.ty).filter(|t| holds_objects(t)));
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
    let all = run_for(p, told, &["toString/0", "literal/0"]);
    match all.zip(run_for(p, compared, &UNSAID)) {
        Some((texts, others)) => out.calls.extend(texts.into_iter().chain(others)),
        None => _ = out.calls.insert(self::unsaid()),
    }
}

/// Those of the methods that the library runs for values of these types, and for what is in them.
/// `None` where they can be of any type.
fn run_for(p: &Closed, types: HashSet<&Type>, methods: &[&'static str]) -> Option<HashSet<MethodKey>> {
    let targets = |c: &String, method: &str| -> Vec<MethodKey> {
        p.targets(c, method).into_iter().map(|(_, o)| (o, method.to_string())).collect()
    };
    let classes = reached(p, types)?;
    Some(classes.iter().flat_map(|c| methods.iter().flat_map(move |m| targets(c, m))).collect())
}

/// The classes of the objects that the library may make a text of, as a whole. `None` where they can be
/// of any type.
pub fn told_whole(p: &Closed) -> Option<HashSet<String>> {
    let tells = |op: &str| {
        ["out.", "err.", "str.", "sb."].iter().any(|of| op.starts_with(of)) || op.ends_with("text")
    };
    let mut types: HashSet<&Type> = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| match &e.kind {
        ExprKind::Concat(args) => types.extend(args.iter().map(|a| &a.ty)),
        ExprKind::Op(name, args) if tells(name) => types.extend(args.iter().map(|a| &a.ty)),
        _ => {}
    });
    types.retain(|t| holds_objects(t));
    let found = reached(p, types)?;
    Some(found.iter().flat_map(|c| p.made(c).chain([c])).cloned().collect())
}

/// The classes of the objects that the library makes a text of or compares, as a whole. Where they can
/// be of any type, what the records hold is among them.
pub fn seen_whole(p: &Closed) -> HashSet<String> {
    let mut types: HashSet<&Type> = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| match &e.kind {
        ExprKind::Concat(args) => types.extend(args.iter().map(|a| &a.ty)),
        ExprKind::Op(name, args) if !silent(name) => types.extend(args.iter().map(|a| &a.ty)),
        _ => {}
    });
    types.retain(|t| holds_objects(t));
    let mut out = HashSet::new();
    let mut vague = false;
    for t in types {
        match reached(p, HashSet::from_iter([t])) {
            Some(found) => out.extend(found),
            None => vague = true,
        }
    }
    let records = p.classes.values().filter(|c| vague && c.kind == ClassKind::Record);
    for t in records.flat_map(|c| &c.fields).map(|f| &f.ty) {
        out.extend(reached(p, HashSet::from_iter([t])).into_iter().flatten());
    }
    out
}

/// The classes of what is in values of the types. `None` where that can be anything.
fn reached(p: &Closed, types: HashSet<&Type>) -> Option<HashSet<String>> {
    let mut work: Vec<Type> = types.into_iter().cloned().collect();
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(t) = work.pop() {
        work.extend(t.parts());
        match t {
            Type::Any | Type::Var(_) => return None,
            Type::Class(c, _) if !seen.contains(&c) => {
                if p.made(&c).next().is_none() && p.has_objects(&c) {
                    return None;
                }
                // A record is compared, and told, by its parts.
                let records = p.made(&c).filter(|c| p.classes[*c].kind == ClassKind::Record);
                work.extend(records.flat_map(|c| &p.classes[c].fields).map(|f| f.ty.clone()));
                seen.insert(c);
            }
            _ => {}
        }
    }
    Some(seen)
}

/// Whether `one` gives another value to a local that `other` reads.
fn assigns_local_of(one: &Expr, other: &Expr) -> bool {
    let given = assigned(one);
    let mut read = false;
    walk_expr(
        other,
        &mut |e| read |= matches!(&e.kind, ExprKind::Local(n) if given.contains(n.as_str())),
        &mut |_| {},
    );
    read
}

/// What an operation that changes something changes: the container, text or source that it is given
/// first, but for a copy from one array to another.
pub fn changed<'a>(op: &str, args: &'a [Expr]) -> Option<&'a Expr> {
    if op == "array.copy" { args.get(2) } else { args.first() }
}

/// Whether the operation changes a container, text or source that it is given: [`changed`] says which.
pub fn changes(op: &str) -> bool {
    const HOW: [&str; 24] = [
        "add", "append", "clear", "compute", "delete", "fill", "heap_", "insert", "merge", "next", "offer",
        "poll", "pop", "push", "put", "remove", "replace", "retain", "rotate", "set", "shuffle", "sort",
        "swap", "take",
    ];
    if op == "array.copy" {
        return true;
    }
    match op.split_once('.') {
        None => HOW.iter().any(|h| op.starts_with(h)),
        Some((of, does)) => {
            matches!(of, "array" | "deque" | "input" | "iter" | "list" | "map" | "rand" | "sb" | "set")
                && (HOW.iter().any(|h| does.starts_with(h)) || does == "reverse")
        }
    }
}

/// Whether a function that can still run after the statements has such an expression in it.
pub fn in_later(body: &[Stmt], is: &dyn Fn(&Expr) -> bool) -> bool {
    const AT_ONCE: [&str; 15] = [
        "array.sort",
        "for_each",
        "into.",
        "list.max",
        "list.min",
        "list.re",
        "list.sort",
        "map.compute",
        "map.for_each",
        "map.merge",
        "map.re",
        "opt.",
        "remove_if",
        "sort",
        "stream.",
    ];
    let mut now: Vec<&Expr> = Vec::new();
    let mut found = false;
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Op(op, args) if AT_ONCE.iter().any(|a| op.starts_with(a)) => now.extend(args),
            ExprKind::Lambda { body, .. } if !now.iter().any(|a| std::ptr::eq(*a, e)) => {
                walk(body, &mut |e| found |= is(e), &mut |_| {});
            }
            _ => {}
        },
        &mut |_| {},
    );
    found
}

/// The locals that working out `e` gives other values.
pub fn assigned(e: &Expr) -> HashSet<String> {
    let mut given = HashSet::new();
    walk_expr(
        e,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Local(n) = &target.kind
            {
                given.insert(n.clone());
            }
        },
        &mut |_| {},
    );
    given
}

/// Notes that the container is changed.
fn change(e: &Expr, own: &HashSet<&str>, deeds: &mut Deeds) {
    change_of(e, kinds(&e.ty), own, deeds);
}

/// The same for one of these kinds that is in `e`, if not `e` itself.
fn change_of(e: &Expr, of: Kinds, own: &HashSet<&str>, deeds: &mut Deeds) {
    let e = built_on(e);
    match &e.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
            deeds.changed.insert((class.clone(), name.clone()));
            deeds.changes |= of;
            deeds.acts = true;
        }
        ExprKind::Index { array, .. } => change_of(array, of, own, deeds),
        ExprKind::Local(n) if own.contains(n.as_str()) => {}
        _ if e.ty == Type::Builder && fresh(e) => {}
        _ => {
            deeds.loose |= of;
            deeds.changes |= of;
            deeds.acts = true;
        }
    }
}

/// The builder that `text.append(one).append(more)` gives: the one that it adds to.
fn built_on(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(op, args) if op.starts_with("sb.") && e.ty == Type::Builder => {
            args.first().filter(|on| on.ty == Type::Builder).map_or(e, built_on)
        }
        _ => e,
    }
}

/// Whether it makes a container that nothing else has.
pub fn fresh(e: &Expr) -> bool {
    match &built_on(e).kind {
        ExprKind::Op(name, _) => {
            name.contains(".new")
                || name.contains(".copy")
                || matches!(name.as_str(), "sb.from" | "array.clone" | "array.empty" | "list.sized")
        }
        ExprKind::NewArray(_) | ExprKind::Items(_) => true,
        _ => false,
    }
}

/// What a new container is made of: how long it is, what it has at first, or another one.
pub fn made_of(e: &Expr) -> Option<&[Expr]> {
    match &e.kind {
        ExprKind::Op(_, args) if fresh(e) => Some(args),
        ExprKind::NewArray(sizes) | ExprKind::Items(sizes) => Some(sizes),
        _ => None,
    }
}

/// Whether the operation changes nothing that it is given, and prints nothing.
pub fn reads(op: &str) -> bool {
    const READERS: [&str; 78] = [
        "digest.",
        "array.copy_",
        "array.empty",
        "array.len",
        "array.text",
        "array.to_list",
        "atomic.load",
        "atomic.of",
        crate::guards::LOCK,
        crate::guards::MARK,
        crate::guards::NEW,
        crate::guards::OPEN,
        crate::guards::READ,
        "big.",
        "uuid.",
        "char.",
        "class.",
        "cmp.",
        "tuple.",
        crate::spent::MOVED,
        "deque.new",
        "deque.peek",
        "each.index",
        "entry.key",
        "entry.value",
        "enum.",
        "exc.",
        "fn.",
        "heap.new",
        "int.",
        "into.",
        "key.new",
        "iter.has_next",
        "json.",
        "list.binary_search",
        "list.contains",
        "list.copy",
        "list.get",
        "list.index_of",
        "list.position",
        "list.rposition",
        "list.new",
        "list.of",
        "list.with",
        "list.at",
        "list.sized",
        "list.slice",
        "found.",
        "map.ceiling",
        "map.entries",
        "map.first",
        "map.floor",
        "map.get",
        "map.has",
        "map.higher",
        "map.keys",
        "map.known",
        "map.last",
        "map.lower",
        "map.new",
        "map.of",
        "map.values",
        "match.",
        "math.",
        "num.",
        "opt.",
        "regex.",
        "self.place",
        "set.ceiling",
        "set.first",
        "set.floor",
        "set.higher",
        "set.last",
        "set.lower",
        "set.new",
        "set.of",
        "str.",
        "stream.",
    ];
    matches!(
        op,
        "len"
            | "is_empty"
            | "has"
            | "equals"
            | "compare"
            | "hash"
            | "text"
            | "needed"
            | "stream"
            | "same_value"
            | "non_null"
            | "is_null"
            | "sb.new"
            | "sb.text"
            | "sb.from"
    ) || READERS.iter().any(|r| op.starts_with(r))
}

/// Whether the operation runs none of the program's methods, whatever it is given.
fn silent(op: &str) -> bool {
    matches!(
        op,
        "len"
            | "is_empty"
            | crate::spent::MOVED
            | "clear"
            | "list.push"
            | "list.push_first"
            | "list.get"
            | "list.set"
            | "list.insert"
            | "list.remove_at"
            | "list.swap_remove"
            | "list.first"
            | "list.last"
            | "list.remove_first"
            | "list.remove_last"
            | "list.shuffle"
            | "list.reverse"
            | "array.len"
            | "iter"
            | "iter.next"
            | "iter.has_next"
            | "iter.remove"
            | "entry.key"
            | "entry.value"
            | "deque.push_front"
            | "deque.pop_front"
            | "deque.pop_back"
            | "deque.poll_back"
            | "deque.first"
            | "deque.last"
            | "same_value"
            | "non_null"
            | "is_null"
            | "map.values"
            | "map.entries"
    )
}

fn holds_objects(t: &Type) -> bool {
    matches!(t, Type::Class(..) | Type::Any | Type::Var(_)) || t.parts().iter().any(holds_objects)
}
