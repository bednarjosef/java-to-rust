//! What running a piece of the program can read and change. Where a loop over a field's list never
//! comes back to that field, the list can be taken out of it for the loop, and all else of the
//! object is free meanwhile. And two parts of an expression can change places only where neither
//! can tell.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{HashMap, HashSet};

/// A field or a static: the class that has it, and its name.
type Place = (String, String);

/// What the library calls on the program's objects without the program saying so.
pub const UNSAID: [&str; 6] =
    ["toString/0", "equals/1", "hashCode/0", "compareTo/1", "compare/2", "literal/0"];

/// What a piece of the program does, what it calls included.
#[derive(Default, Clone, PartialEq)]
struct Deeds {
    /// The fields and statics that it reads or changes.
    places: HashSet<Place>,
    /// Those that it gives another value.
    given: HashSet<Place>,
    /// Those whose container it changes.
    changed: HashSet<Place>,
    /// It changes a container that it does not have from a field.
    changes_any: bool,
    /// It looks into containers.
    looks: bool,
    /// It does something that others can tell: it changes something, prints or fails.
    acts: bool,
    /// It prints.
    prints: bool,
    /// It runs a function value, which can be any.
    unknown: bool,
}

impl Deeds {
    fn join(&mut self, other: &Deeds) {
        self.places.extend(other.places.iter().cloned());
        self.given.extend(other.given.iter().cloned());
        self.changed.extend(other.changed.iter().cloned());
        self.changes_any |= other.changes_any;
        self.looks |= other.looks;
        self.acts |= other.acts;
        self.prints |= other.prints;
        self.unknown |= other.unknown;
    }

    /// Whether `other` can see what this changes. A container is the same one after a change: only
    /// what looks into it can tell.
    fn shows_in(&self, other: &Deeds) -> bool {
        self.given.iter().any(|c| other.places.contains(c))
            || other.looks && (self.changes_any || self.changed.iter().any(|c| other.places.contains(c)))
    }
}

#[derive(Default)]
struct Found {
    deeds: Deeds,
    calls: HashSet<MethodKey>,
}

/// What each method does.
#[derive(Default)]
pub struct Touches(HashMap<MethodKey, Deeds>);

impl Touches {
    pub fn find(p: &Closed) -> Touches {
        let found: HashMap<&MethodKey, Found> =
            p.methods.iter().map(|(k, m)| (k, look(p, m.body.as_deref().unwrap_or_default()))).collect();
        let mut out: HashMap<MethodKey, Deeds> =
            found.iter().map(|(k, f)| ((*k).clone(), f.deeds.clone())).collect();
        loop {
            let mut changed = false;
            for (k, f) in &found {
                let mut mine = out[*k].clone();
                for c in &f.calls {
                    if let Some(more) = out.get(c) {
                        mine.join(more);
                    }
                }
                if mine != out[*k] {
                    changed = true;
                    out.insert((*k).clone(), mine);
                }
            }
            if !changed {
                return Touches(out);
            }
        }
    }

    /// Whether the method prints something.
    pub fn prints(&self, method: &MethodKey) -> bool {
        self.0.get(method).is_some_and(|d| d.prints)
    }

    /// Whether running `body` can touch the field.
    pub fn touched(&self, p: &Closed, body: &[Stmt], place: &Place) -> bool {
        let deeds = self.deeds(p, body);
        deeds.unknown || deeds.places.contains(place)
    }

    /// Whether the program can tell in which order the two are worked out.
    pub fn ordered(&self, p: &Closed, one: &Expr, other: &Expr) -> bool {
        let of = |e: &Expr| self.deeds(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
        let (a, b) = (of(one), of(other));
        if assigns_local_of(one, other) || assigns_local_of(other, one) {
            return true;
        }
        a.unknown || b.unknown || a.acts && b.acts || a.shows_in(&b) || b.shows_in(&a)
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
        !deeds.acts && !deeds.unknown && !deeds.places.iter().any(holds)
    }

    /// Whether working out `value` changes what `target` reads.
    pub fn overtakes(&self, p: &Closed, value: &Expr, target: &Expr) -> bool {
        let of = |e: &Expr| self.deeds(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }]);
        if crate::infer::pure(value) {
            return false;
        }
        let (a, b) = (of(value), of(target));
        assigns_local_of(value, target) || a.unknown && (b.looks || !b.places.is_empty()) || a.shows_in(&b)
    }

    fn deeds(&self, p: &Closed, body: &[Stmt]) -> Deeds {
        let mut f = look(p, body);
        for c in &f.calls {
            if let Some(more) = self.0.get(c) {
                f.deeds.join(more);
            }
        }
        f.deeds
    }
}

/// The methods that running `body` calls itself, those that the library calls for it included.
pub fn calls(p: &Closed, body: &[Stmt]) -> HashSet<MethodKey> {
    look(p, body).calls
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
            ExprKind::Concat(_) => unsaid(p, &mut out.calls),
            ExprKind::Op(name, args) => {
                let function =
                    |a: &Expr| matches!(a.ty, Type::Fn(..)) && !matches!(a.kind, ExprKind::Lambda { .. });
                deeds.unknown |= name == "call" || args.iter().any(function);
                deeds.looks = true;
                deeds.prints |= name.starts_with("out.") || name.starts_with("err.");
                if !reads(name) {
                    match args.first() {
                        Some(a) if !a.ty.is_prim() => change(a, &own, deeds),
                        _ => deeds.acts = true,
                    }
                }
                if !silent(name) && args.iter().any(|a| holds_objects(&a.ty)) {
                    unsaid(p, &mut out.calls);
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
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
fn fresh(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, _) => name.contains(".new") || name.contains(".copy") || name == "sb.from",
        ExprKind::NewArray(_) | ExprKind::Items(_) => true,
        _ => false,
    }
}

/// Whether the operation changes nothing that it is given, and prints nothing.
fn reads(op: &str) -> bool {
    const READERS: [&str; 38] = [
        "array.copy",
        "array.len",
        "array.text",
        "array.to_list",
        "char.",
        "class.",
        "cmp.",
        "tuple.",
        "deque.new",
        "deque.peek",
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
        "list.new",
        "list.of",
        "list.with",
        "list.at",
        "list.slice",
        "map.contains",
        "map.get",
        "map.new",
        "math.",
        "num.",
        "opt.",
        "set.contains",
        "str.",
        "stream.",
    ];
    matches!(
        op,
        "len"
            | "is_empty"
            | "has"
            | "equals"
            | "stream"
            | "same_value"
            | "non_null"
            | "is_null"
            | "sb.new"
            | "sb.text"
            | "sb.from"
    ) || READERS.iter().any(|r| op.starts_with(r))
}

fn unsaid(p: &Closed, calls: &mut HashSet<MethodKey>) {
    calls.extend(p.methods.keys().filter(|k| UNSAID.contains(&k.1.as_str())).cloned());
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
