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

/// What a piece of the program does, what it calls included.
#[derive(Default, Clone)]
pub struct Deeds {
    /// The fields and statics that it reads or changes.
    places: Places,
    /// Those that it gives another value.
    given: Places,
    /// Those whose container it changes.
    changed: Places,
    /// It changes a container that it does not have from a field.
    changes_any: bool,
    /// It looks into containers.
    looks: bool,
    /// It does something that others can tell: it changes something, prints or fails.
    acts: bool,
    /// It prints.
    prints: bool,
    /// It asks or changes something outside of the program, such as the time or what is read next.
    outside: bool,
}

impl Deeds {
    /// Adds what the other does, and says whether that is anything new.
    fn join(&mut self, other: &Deeds) -> bool {
        let flags = |d: &Deeds| (d.changes_any, d.looks, d.acts, d.prints, d.outside);
        let before = flags(self);
        let mut new = self.places.join(&other.places);
        new |= self.given.join(&other.given);
        new |= self.changed.join(&other.changed);
        self.changes_any |= other.changes_any;
        self.looks |= other.looks;
        self.acts |= other.acts;
        self.prints |= other.prints;
        self.outside |= other.outside;
        new || flags(self) != before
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
        self.changes_any || !self.changed.is_empty()
    }

    /// Whether `other` can see what this changes. A container is the same one after a change: only
    /// what looks into it can tell.
    fn shows_in(&self, other: &Deeds) -> bool {
        self.given.meets(&other.places)
            || other.looks && (self.changes_any || self.changed.meets(&other.places))
    }
}

#[derive(Default)]
struct Found {
    deeds: Deeds,
    calls: HashSet<MethodKey>,
    /// It runs a function that is kept in a value, which can be any of the program's.
    any: bool,
}

/// What stands for all functions that are kept in values.
fn functions() -> MethodKey {
    (String::new(), "functions".to_string())
}

impl Found {
    /// Adds what running `e` does, if it is a function.
    fn keep(&mut self, p: &Closed, e: &Expr) {
        let ExprKind::Lambda { body, .. } = &e.kind else { return };
        let found = look(p, body);
        self.deeds.join(&found.deeds);
        self.calls.extend(found.calls);
        self.any |= found.any;
    }
}

/// What each method does.
#[derive(Default)]
pub struct Touches(HashMap<MethodKey, Deeds>);

impl Touches {
    pub fn find(p: &Closed) -> Touches {
        let (mut does, mut calls) = (HashMap::new(), HashMap::new());
        let mut add = |k: MethodKey, mut found: Found| {
            if found.any {
                found.calls.insert(functions());
            }
            does.insert(k.clone(), found.deeds);
            calls.insert(k, found.calls);
        };
        let parts = for_subclasses(p);
        // What the functions kept in values do, together.
        let mut kept = Found::default();
        for (k, m) in &p.methods {
            let body = m.body.as_deref().unwrap_or_default();
            let mut found = look(p, body);
            // Nobody has seen the object before.
            if m.kind == MethodKind::Ctor && !parts.contains(k) {
                found.deeds.given = given_to_others(body);
            }
            add(k.clone(), found);
            walk(body, &mut |e| kept.keep(p, e), &mut |_| {});
        }
        for e in p.statics.iter().filter_map(|s| s.init.as_ref()) {
            walk_expr(e, &mut |e| kept.keep(p, e), &mut |_| {});
        }
        add(functions(), kept);
        add(unsaid(), Found { calls: p.unsaid().cloned().collect(), ..Found::default() });
        spread(&mut does, &calls, Deeds::join);
        Touches(does)
    }

    /// What the method does.
    pub fn of(&self, method: &MethodKey) -> Option<&Deeds> {
        self.0.get(method)
    }

    /// Whether the method prints something.
    pub fn prints(&self, method: &MethodKey) -> bool {
        self.0.get(method).is_some_and(|d| d.prints)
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
            || a.changes_any && b.changes_elements()
            || b.changes_any && a.changes_elements()
            || shows && (b.outside || b.prints)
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

    /// Whether running `body` can change what is in a container.
    pub fn changes_elements(&self, p: &Closed, body: &[Stmt]) -> bool {
        self.deeds(p, body).changes_elements()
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
        let any = f.any.then(functions);
        for c in f.calls.iter().chain(&any) {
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

/// The methods that running `body` calls itself, those that the library calls for it included.
pub fn calls(p: &Closed, body: &[Stmt]) -> HashSet<MethodKey> {
    let mut calls = look(p, body).calls;
    if calls.remove(&unsaid()) {
        calls.extend(p.unsaid().cloned());
    }
    calls
}

/// The same, with [`unsaid`] for all those that the library can call.
pub fn direct_calls(p: &Closed, body: &[Stmt]) -> HashSet<MethodKey> {
    look(p, body).calls
}

/// What stands for all methods that the library can call without the program saying so.
pub fn unsaid() -> MethodKey {
    (String::new(), "unsaid".to_string())
}

fn look(p: &Closed, body: &[Stmt]) -> Found {
    let mut out = Found::default();
    let mut statics: Vec<Place> = Vec::new();
    look_at(p, body, &mut out, &mut statics);
    // The first use of a static makes its value.
    let mut seen: HashSet<Place> = HashSet::new();
    while let Some(place) = statics.pop() {
        if seen.insert(place.clone())
            && let Some(init) = p.statics.iter().find(|s| (&s.class, &s.name) == (&place.0, &place.1))
            && let Some(e) = &init.init
        {
            let value = [Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }];
            look_at(p, &value, &mut out, &mut statics);
        }
    }
    out
}

fn look_at(p: &Closed, body: &[Stmt], out: &mut Found, statics: &mut Vec<Place>) {
    // The containers that it makes itself: nobody else sees what it does to them.
    let mut own: HashSet<&str> = HashSet::new();
    let mut under: Vec<MethodKey> = Vec::new();
    let mut fails = false;
    walk(body, &mut |_| {}, &mut |s| match &s.kind {
        StmtKind::Construct { on: Type::Class(c, _), ctor, .. } => under.push((c.clone(), ctor.clone())),
        StmtKind::Let { name, init: Some(e), .. } if fresh(e) => {
            own.insert(name);
        }
        StmtKind::Throw(_) => fails = true,
        _ => {}
    });
    out.calls.extend(under);
    let mut unsaid = false;
    let deeds = &mut out.deeds;
    deeds.acts |= fails;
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
            ExprKind::Index { .. } => deeds.looks = true,
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    deeds.given.insert((class.clone(), name.clone()));
                    deeds.acts = true;
                }
                // Only the method itself can tell.
                ExprKind::Local(_) => {}
                _ => change(target, &own, deeds),
            },
            ExprKind::Call { class, method, direct, .. } => {
                if *direct {
                    out.calls.insert((class.clone(), method.clone()));
                } else {
                    out.calls.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
                }
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty {
                    out.calls.insert((c.clone(), ctor.clone()));
                }
            }
            ExprKind::Concat(_) => unsaid = true,
            ExprKind::Op(name, args) => {
                let function =
                    |a: &Expr| matches!(a.ty, Type::Fn(..)) && !matches!(a.kind, ExprKind::Lambda { .. });
                out.any |= name == "call" || args.iter().any(function);
                deeds.looks = true;
                let prints = name.starts_with("out.") || name.starts_with("err.");
                deeds.prints |= prints;
                // What it prints stays as it is.
                deeds.acts |= prints;
                if !reads(name) && !prints {
                    match args.first() {
                        Some(a) if !a.ty.is_prim() => change(a, &own, deeds),
                        _ => (deeds.acts, deeds.outside) = (true, true),
                    }
                }
                if !silent(name) && args.iter().any(|a| holds_objects(&a.ty)) {
                    unsaid = true;
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
    if unsaid {
        out.calls.insert(self::unsaid());
    }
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

/// Whether the operation changes the container, text or source that it is given first.
pub fn changes(op: &str) -> bool {
    const HOW: [&str; 21] = [
        "add", "clear", "compute", "delete", "fill", "insert", "merge", "next", "offer", "poll", "pop",
        "push", "put", "remove", "replace", "retain", "rotate", "set", "shuffle", "sort", "swap",
    ];
    match op.split_once('.') {
        None => HOW.iter().any(|h| op.starts_with(h)),
        Some((of, does)) => {
            matches!(of, "array" | "deque" | "input" | "iter" | "list" | "map" | "rand" | "sb" | "set")
                && (HOW.iter().any(|h| does.starts_with(h)) || does == "reverse")
        }
    }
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
    match &e.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
            deeds.changed.insert((class.clone(), name.clone()));
            deeds.acts = true;
        }
        ExprKind::Index { array, .. } => change(array, own, deeds),
        ExprKind::Local(n) if own.contains(n.as_str()) => {}
        _ => {
            deeds.changes_any = true;
            deeds.acts = true;
        }
    }
}

/// Whether it makes a container that nothing else has.
pub fn fresh(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, _) => {
            name.contains(".new")
                || name.contains(".copy")
                || matches!(name.as_str(), "sb.from" | "array.empty" | "list.sized")
        }
        ExprKind::NewArray(_) | ExprKind::Items(_) => true,
        _ => false,
    }
}

/// Whether the operation changes nothing that it is given, and prints nothing.
pub fn reads(op: &str) -> bool {
    const READERS: [&str; 64] = [
        "array.copy",
        "array.empty",
        "array.len",
        "array.text",
        "array.to_list",
        "char.",
        "class.",
        "cmp.",
        "tuple.",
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
        "iter.has_next",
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
