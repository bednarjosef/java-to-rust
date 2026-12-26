//! Where a value is known to be there although its place can be without one: a field after a test
//! has found something in it, what a queue gives that is not empty, the entry of a key that a map
//! has. And the parameters that a method reads through before anything else: whoever calls it has to
//! have a value for them.

use crate::dissolve::{Said, takes_fields};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::spread::{Place, Places, spread};
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

mod gives;
mod start;
mod turns;

#[derive(Default)]
pub struct There {
    pub values: HashSet<ExprId>,
    /// What a variable gets that is always there, whatever its type says.
    pub sure: HashSet<ExprId>,
    /// Where something is taken out of a container, or looked at in it, that is not empty.
    pub filled: HashSet<ExprId>,
    pub demanded: HashSet<(MethodKey, usize)>,
    /// The same for locals: they get a value that has to be there.
    pub locals: HashSet<(MethodKey, String)>,
    /// The names of elements that a loop reads through each time: a list in which one is missing fails
    /// there.
    pub walked: HashSet<(MethodKey, String)>,
    /// The same for values that a local gets which is assigned again.
    pub turns: HashSet<ExprId>,
    /// Fields and variables for which it does as well to be empty at first.
    pub empty: HashSet<(String, String)>,
}

type FieldKey = Place;

/// How often it is looked for more that is there because of what was found.
const ROUNDS: usize = 12;

pub fn find(p: &Closed) -> There {
    let caught = crate::tidy::caught(p);
    let effects = Effects::new(p, &caught);
    let mut out = There::default();
    let mut found = Vec::new();
    // What a method gives, or fills, can be there because of what another one gives or fills.
    let mut known = (usize::MAX, 0);
    let mut fills = Fills::default();
    for _ in 0..ROUNDS {
        let gives = gives::Gives::find(p, &out.values);
        let count = (gives.count(), fills.values().map(Vec::len).sum());
        if count == known {
            break;
        }
        known = count;
        let mut more = There::default();
        let mut filled = Fills::default();
        for (k, m) in &p.methods {
            let mut w = Walker {
                p,
                effects: &effects,
                gives: &gives,
                fills: &fills,
                known: Vec::new(),
                ends: None,
                out: &mut more,
            };
            if !w.stmts(m.body.as_deref().unwrap_or_default()) {
                w.leave();
            }
            let own = |f: &Fact| !f.content && f.locals.is_empty() && !f.fields.is_empty();
            let left: Vec<Fact> = w.ends.unwrap_or_default().into_iter().filter(own).collect();
            if !left.is_empty() {
                filled.insert(k.clone(), left);
            }
        }
        drop(gives);
        out = more;
        fills = filled;
    }
    start::from_the_start(p, &effects, &fills, &mut out.values);
    out.demanded = demanded(p, &effects);
    if !caught.contains("Null") {
        out.empty = only_read_through(p, &effects, &out.demanded);
    }
    {
        for (k, m) in &p.methods {
            let sees = effects.sees(k);
            if sees.missing {
                continue;
            }
            let demand = Demand::new(p, &effects, &out.demanded, sees);
            let mut needed = Vec::new();
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let Some((key, name, make)) = made_for(e)
                        && let ExprKind::Lambda { body, .. } = &make.kind
                        && demand.of(name).fails_without(body)
                    {
                        needed.push(key);
                    }
                },
                &mut |_| {},
            );
            needed.into_iter().for_each(|key| sides(key, &mut out.turns));
            for e in turns::read_at_once(&demand, m).0 {
                sides(e, &mut out.turns);
            }
            let body = m.body.as_deref().unwrap_or_default();
            let mut look = |body: &[Stmt]| {
                for (i, s) in body.iter().enumerate() {
                    if let StmtKind::Let { name, ty, init: Some(e) } = &s.kind
                        && !ty.is_prim()
                        && !matches!(e.kind, ExprKind::Null)
                        && !crate::specialize::assigns(&body[i + 1..], name)
                        && !tests(&body[i + 1..], name)
                        && demand.of(name).fails_without(&body[i + 1..])
                    {
                        out.locals.insert((k.clone(), name.clone()));
                        sides(e, &mut out.turns);
                    }
                    if let StmtKind::Each { name, ty, body, .. } = &s.kind
                        && !ty.is_prim()
                        && !crate::specialize::assigns(body, name)
                        && !tests(body, name)
                        && demand.of(name).fails_without(body)
                    {
                        out.walked.insert((k.clone(), name.clone()));
                    }
                    // `root = queue.poll(); root.assign(..)`: a field that is read through at once.
                    if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
                        && matches!(target.kind, ExprKind::Field { .. } | ExprKind::Static { .. })
                        && !target.ty.is_prim()
                        && !matches!(value.kind, ExprKind::Null | ExprKind::Assign { .. })
                        && let Some(at) = place(target)
                        && body.get(i + 1).is_some_and(|next| {
                            Demand { name: &at.name, late: false, ..demand }.stmt(next) == First::Reads
                        })
                    {
                        found.push(value.id);
                    }
                }
            };
            look(body);
            walk(body, &mut |e| bodies(e, &mut look), &mut |_| {});
            walk(body, &mut |_| {}, &mut |s| lists(s, &mut look));
        }
    }
    out.values.extend(found);
    handed_on(p, &mut out.values);
    out
}

/// What a method was called on that is written out where it was called: it had to be there for the
/// call, also where the method only hands it on, as `new Subject(this)` does.
fn handed_on(p: &Closed, out: &mut HashSet<ExprId>) {
    let out = std::cell::RefCell::new(out);
    let see = |e: &Expr| {
        if p.needed.contains(&e.id) && !e.ty.is_prim() {
            out.borrow_mut().insert(e.id);
        }
    };
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        let mut parts = |e: &Expr| match &e.kind {
            ExprKind::New { args, .. } | ExprKind::Call { args, .. } => args.iter().for_each(see),
            ExprKind::Assign { value, .. } => see(value),
            _ => {}
        };
        walk(body, &mut parts, &mut |s| {
            // One that the method asks about can be what tells that there are no more.
            if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
                && !tests(body, name)
            {
                see(e);
            }
        });
    }
}

/// Whether the statements ask if the local has a value: what they say if it has none is worth keeping.
fn tests(body: &[Stmt], name: &str) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let mut found = false;
    let mut look = |e: &Expr| {
        found |= matches!(&e.kind, ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r }
            if is(l) && matches!(r.kind, ExprKind::Null) || is(r) && matches!(l.kind, ExprKind::Null));
    };
    walk(body, &mut look, &mut |_| {});
    found
}

/// The value, and each that it can be: of `test ? a : b`, both have to be there.
fn sides(e: &Expr, out: &mut HashSet<ExprId>) {
    out.insert(e.id);
    if let ExprKind::Cond { t, e, .. } = &e.kind
        && ![t, e].iter().any(|side| matches!(side.kind, ExprKind::Null))
    {
        sides(t, out);
        sides(e, out);
    }
}

/// The lists of statements directly in an expression.
pub fn bodies(e: &Expr, f: &mut impl FnMut(&[Stmt])) {
    match &e.kind {
        ExprKind::Lambda { body, .. } => f(body),
        ExprKind::Match { arms, .. } => arms.iter().for_each(|a| f(&a.body)),
        _ => {}
    }
}

/// The lists of statements directly in a statement.
pub fn lists(s: &Stmt, f: &mut impl FnMut(&[Stmt])) {
    match &s.kind {
        StmtKind::If { t, e, .. } => {
            f(t);
            f(e);
        }
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => f(body),
        StmtKind::Try { body, catches, last, .. } => {
            f(body);
            catches.iter().for_each(|c| f(&c.body));
            f(last);
        }
        _ => {}
    }
}

/// What running a method, and what it calls, does.
struct Effects {
    calls: Calls,
    assigns: HashMap<MethodKey, Places>,
    /// The fields that code assigns which no call names: functions kept as values, and what
    /// printing and comparing objects runs.
    unseen: Places,
    /// The methods that can write something, or end in a failure of the program's own.
    loud: HashSet<MethodKey>,
    /// The methods that can end the program, or end in a failure that something in it catches.
    ends: HashSet<MethodKey>,
    /// The same for the functions that are kept as values.
    functions_end: bool,
    /// The failures that something in the program catches: to end in one of them shows, too.
    handled: Sees,
    /// Those that something catches around some call of a method, or in it.
    sees: HashMap<MethodKey, Sees>,
    /// The parameters without which a method gives nothing: it looks them up, and that is what it gives.
    finds: HashSet<(MethodKey, usize)>,
    /// Whether some map can have a value for the key that is none.
    null_keys: bool,
    /// The sets that a program puts something into at one place only.
    guards: HashSet<FieldKey>,
}

/// The failures that something catches.
#[derive(Clone, Default)]
struct Sees {
    /// The classes that the `catch`es name.
    classes: BTreeSet<String>,
    /// Those of the machine.
    machine: BTreeSet<&'static str>,
    /// Whether a value that is missing is one of them.
    missing: bool,
}

impl Sees {
    fn new(p: &Closed, classes: BTreeSet<String>, caught: &BTreeSet<&'static str>) -> Sees {
        let class = |kind: &str| p.failures.get(kind).map_or("", String::as_str);
        let seen = |kind: &&&'static str| crate::failures::observes(p, class(kind), &classes);
        let machine: BTreeSet<&'static str> = caught.iter().filter(seen).copied().collect();
        Sees { missing: machine.contains("Null"), machine, classes }
    }
}

impl Effects {
    fn new(p: &Closed, caught: &BTreeSet<&'static str>) -> Effects {
        let mut calls: HashMap<MethodKey, HashSet<MethodKey>> = HashMap::new();
        let known = Calls::default();
        let (handled, around) = handled(p, &known);
        let handled = Sees::new(p, handled, caught);
        let sees: HashMap<MethodKey, Sees> =
            around.into_iter().map(|(k, classes)| (k, Sees::new(p, classes, caught))).collect();
        // What each assigns, whether it is loud, and whether it can end the program.
        let mut does: HashMap<MethodKey, (Places, bool, bool)> = HashMap::new();
        let mut functions: Vec<MethodKey> = Vec::new();
        let (mut functions_end, mut functions_throw) = (false, false);
        let mut hidden: Vec<MethodKey> = Vec::new();
        let mut unseen = Places::default();
        for (k, m) in &p.methods {
            let Some(body) = &m.body else { continue };
            if is_unseen(k) {
                hidden.push(k.clone());
            }
            let sees = &sees[k];
            let mut called = HashSet::new();
            let mut assigned = Places::default();
            let mut thrown = false;
            let mut noisy = false;
            let (mut ends, mut throwing) = (false, false);
            walk(
                body,
                &mut |e| {
                    called.extend(known.of(p, e).iter().cloned());
                    assigned_field(e).into_iter().for_each(|f| assigned.insert(f));
                    ends |=
                        matches!(&e.kind, ExprKind::Op(op, _) if op == "sys.exit") || fails(e, &sees.machine);
                    noisy |= ends || matches!(&e.kind, ExprKind::Op(op, _) if is_loud(op));
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        walk(
                            body,
                            &mut |x| {
                                assigned_field(x).into_iter().for_each(|f| unseen.insert(f));
                                hidden.extend(known.of(p, x).iter().cloned());
                                functions.extend(known.of(p, x).iter().cloned());
                                functions_end |= fails(x, &handled.machine);
                            },
                            &mut |s| functions_throw |= throws(p, s, &handled.classes),
                        );
                    }
                },
                &mut |s| {
                    thrown |= matches!(s.kind, StmtKind::Throw(_));
                    throwing |= throws(p, s, &sees.classes);
                },
            );
            does.insert(k.clone(), (assigned, noisy || thrown, ends || throwing));
            calls.insert(k.clone(), called);
        }
        spread(&mut does, &calls, |a, b| {
            let louder = b.1 && !a.1 || b.2 && !a.2;
            a.1 |= b.1;
            a.2 |= b.2;
            a.0.join(&b.0) || louder
        });
        let loud = does.iter().filter(|(_, d)| d.1).map(|(k, _)| k.clone()).collect();
        let ends: HashSet<MethodKey> = does.iter().filter(|(_, d)| d.2).map(|(k, _)| k.clone()).collect();
        functions_end |= functions_throw || functions.iter().any(|k| ends.contains(k));
        let assigns: HashMap<MethodKey, Places> = does.into_iter().map(|(k, d)| (k, d.0)).collect();
        for k in hidden {
            assigns.get(&k).into_iter().for_each(|a| _ = unseen.join(a));
        }
        let mut null_keys = false;
        let mut look = |e: &Expr| {
            null_keys |= matches!(&e.kind, ExprKind::Op(op, args)
                if op.starts_with("map.") && matches!(args.get(1), Some(Expr { kind: ExprKind::Null, .. })));
        };
        for m in p.methods.values() {
            walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
        }
        let finds = HashSet::new();
        let calls = known;
        let mut out = Effects {
            calls,
            assigns,
            unseen,
            loud,
            ends,
            functions_end,
            handled,
            sees,
            finds,
            null_keys,
            guards: guards(p),
        };
        while !null_keys && out.finds_more(p) {}
        out
    }

    /// Adds what the methods look up themselves, and through those that are known.
    fn finds_more(&mut self, p: &Closed) -> bool {
        let known = HashSet::new();
        let mut more = Vec::new();
        for (k, m) in p.methods.iter().filter(|(_, m)| !m.ret.is_prim()) {
            let Some([before @ .., Stmt { kind: StmtKind::Return(Some(e)), .. }]) = m.body.as_deref() else {
                continue;
            };
            let mut returns = false;
            walk(before, &mut |_| {}, &mut |s| returns |= matches!(s.kind, StmtKind::Return(_)));
            for (i, param) in m.params.iter().enumerate() {
                let d = Demand::new(p, self, &known, &self.handled).of(&param.name);
                if !returns
                    && !param.ty.is_prim()
                    && !matches!(e.kind, ExprKind::Local(_))
                    && !self.finds.contains(&Param(k, i))
                    && d.lacks(e)
                    && !crate::specialize::assigns(before, &param.name)
                {
                    more.push((k.clone(), i));
                }
            }
        }
        let some = !more.is_empty();
        self.finds.extend(more);
        some
    }

    fn sees(&self, k: &MethodKey) -> &Sees {
        self.sees.get(k).unwrap_or(&self.handled)
    }

    /// The fields that `e` alone, without what is in it, assigns.
    fn assigned(&self, p: &Closed, e: &Expr) -> Places {
        let mut out = Places::default();
        assigned_field(e).into_iter().for_each(|f| out.insert(f));
        for k in self.calls.of(p, e).iter() {
            self.assigns.get(k).into_iter().for_each(|a| _ = out.join(a));
        }
        let given = |args: &[Expr]| args.iter().any(|a| runs(&a.ty));
        if match &e.kind {
            ExprKind::Op(_, args) | ExprKind::Concat(args) => given(args),
            ExprKind::Call { .. } | ExprKind::New { .. } => !self.unseen.is_empty(),
            _ => false,
        } {
            out.join(&self.unseen);
        }
        out
    }
}

/// The fields with a set that only one place puts something into, and that nothing but operations on
/// it knows.
fn guards(p: &Closed) -> HashSet<FieldKey> {
    let mut adds: HashMap<FieldKey, usize> = HashMap::new();
    let mut known: HashSet<FieldKey> = HashSet::new();
    let field = |e: &Expr| match &e.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
            matches!(e.ty, Type::Set(_)).then(|| (class.clone(), name.clone()))
        }
        _ => None,
    };
    let is_new = |e: &Expr| matches!(&e.kind, ExprKind::Op(op, _) if op.starts_with("set.new"));
    let mut kept = Vec::new();
    for (k, m) in &p.methods {
        // A constructor that takes the values of all fields: what they are is said where it is called.
        let whole = takes_fields(&k.1);
        let mut look = |e: &Expr| {
            let own: Option<&Expr> = match &e.kind {
                ExprKind::Op(op, args)
                    if ["set.add", "set.remove", "has", "len", "is_empty"].contains(&&**op) =>
                {
                    if op == "set.add" {
                        field(&args[0]).into_iter().for_each(|f| *adds.entry(f).or_default() += 1);
                    }
                    args.first()
                }
                ExprKind::Assign { target, value } if whole || is_new(value) => Some(target),
                ExprKind::New { ctor, args } if takes_fields(ctor) => {
                    let Type::Class(c, _) = &e.ty else { return };
                    let names = p.methods.get(&(c.clone(), ctor.clone())).map_or(&[][..], |m| &m.params);
                    let others = names.iter().zip(args).filter(|(_, a)| !is_new(a));
                    known.extend(others.map(|(q, _)| (c.clone(), q.name.clone())));
                    None
                }
                _ => None,
            };
            children(
                e,
                &mut |x| {
                    if !own.is_some_and(|own| std::ptr::eq(own, x)) {
                        known.extend(field(x));
                    }
                },
                &mut |_| {},
            );
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |s| {
            stmt_children(s, &mut |x| kept.extend(field(x)), &mut |_| {});
        });
    }
    known.extend(kept);
    let given = p.statics.iter().filter(|s| s.init.as_ref().is_some_and(|e| !is_new(e)));
    known.extend(given.map(|s| (s.class.clone(), s.name.clone())));
    adds.into_iter().filter(|(name, n)| *n == 1 && !known.contains(name)).map(|(name, _)| name).collect()
}

/// Whether the program runs the method without a call that says so.
fn is_unseen(k: &MethodKey) -> bool {
    matches!(k.1.split('/').next(), Some("toString" | "equals" | "hashCode" | "compareTo" | "compare"))
}

/// The classes of failures that something in the program catches; and for each method, those that
/// something catches around a call of it, the calls of its callers included, or in it.
fn handled(p: &Closed, known: &Calls) -> (BTreeSet<String>, HashMap<MethodKey, BTreeSet<String>>) {
    let mut all = BTreeSet::new();
    let mut around: HashMap<MethodKey, BTreeSet<String>> = HashMap::new();
    // A function value can be called from anywhere, and so can what it calls.
    let mut anywhere: HashSet<MethodKey> = HashSet::new();
    // What only counts in the method itself.
    let mut within: Vec<(MethodKey, Option<BTreeSet<String>>)> = Vec::new();
    let mut callers: HashMap<MethodKey, HashSet<MethodKey>> = HashMap::new();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        around.entry(k.clone()).or_default();
        // What a map makes for a key runs where it is asked for.
        let mut at_once: Vec<&Expr> = Vec::new();
        walk(body, &mut |e| at_once.extend(made_for(e).map(|m| m.2)), &mut |_| {});
        if is_unseen(k) {
            anywhere.insert(k.clone());
        }
        let mut look = |e: &Expr| {
            let to = known.of(p, e);
            to.iter().for_each(|t| _ = callers.entry(t.clone()).or_default().insert(k.clone()));
            if let ExprKind::Lambda { body, .. } = &e.kind
                && !at_once.iter().any(|a| std::ptr::eq(*a, e))
            {
                within.push((k.clone(), None));
                walk(body, &mut |e| anywhere.extend(known.of(p, e).iter().cloned()), &mut |_| {});
            }
        };
        walk(body, &mut look, &mut |_| {});
        walk(body, &mut |_| {}, &mut |s| {
            let StmtKind::Try { resources, body, catches, .. } = &s.kind else { return };
            let classes: BTreeSet<String> = catches.iter().flat_map(|c| c.classes.iter().cloned()).collect();
            all.extend(classes.iter().cloned());
            within.push((k.clone(), Some(classes.clone())));
            let mut called = |e: &Expr| {
                for t in known.of(p, e).iter() {
                    around.entry(t.clone()).or_default().extend(classes.iter().cloned());
                }
            };
            walk(body, &mut called, &mut |_| {});
            resources.iter().for_each(|r| walk_expr(&r.init, &mut called, &mut |_| {}));
        });
    }
    for k in anywhere {
        around.insert(k, all.clone());
    }
    spread(&mut around, &callers, |a, b| {
        let before = a.len();
        a.extend(b.iter().cloned());
        a.len() > before
    });
    for (k, classes) in within {
        around.entry(k).or_default().extend(classes.unwrap_or_else(|| all.clone()));
    }
    (all, around)
}

/// Whether the statement ends in a failure that something in the program can catch.
fn throws(p: &Closed, s: &Stmt, handled: &BTreeSet<String>) -> bool {
    let StmtKind::Throw(e) = &s.kind else { return false };
    // One that is made here is of that very class.
    let exact = matches!(e.kind, ExprKind::New { .. });
    match &e.ty {
        Type::Class(c, _) => handled.iter().any(|k| p.extends(c, k) || !exact && p.extends(k, c)),
        _ => !handled.is_empty(),
    }
}

/// Whether `e` itself, once its parts are worked out, can end in one of the failures.
fn fails(e: &Expr, caught: &BTreeSet<&'static str>) -> bool {
    !caught.is_empty() && crate::failures::apart_from_null(e).iter().any(|how| caught.contains(how))
}

/// Whether an operation on a value of the type can run code of the program.
fn runs(t: &Type) -> bool {
    matches!(t, Type::Class(..) | Type::Fn(..) | Type::Any | Type::Var(_)) || t.parts().iter().any(runs)
}

/// Whether an operation writes something, reads the input, or runs a function that it is given.
fn is_loud(op: &str) -> bool {
    ["out.", "err.", "input."].iter().any(|k| op.starts_with(k)) || matches!(op, "sys.exit" | "call")
}

fn assigned_field(e: &Expr) -> Option<FieldKey> {
    let (ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }) = &e.kind else { return None };
    match &target.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    }
}

/// The methods that `e` itself can call.
pub fn targets(p: &Closed, e: &Expr) -> Vec<MethodKey> {
    match &e.kind {
        ExprKind::Call { class, method, direct: true, .. } => {
            let owner = p.implementation(class, method).unwrap_or_else(|| class.clone());
            vec![(owner, method.clone())]
        }
        ExprKind::Call { class, method, .. } => {
            p.owners(class, method).into_iter().map(|o| (o.to_string(), method.clone())).collect()
        }
        ExprKind::New { ctor, .. } => match &e.ty {
            Type::Class(c, _) => vec![(c.clone(), ctor.clone())],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The methods that the calls of a program can run, each looked up once: by what the call says.
#[derive(Default)]
struct Calls(RefCell<HashMap<Call, Rc<[MethodKey]>>>);

/// A class, a method, and whether it is meant as that class has it.
type Call = (String, String, bool);

impl Calls {
    fn of(&self, p: &Closed, e: &Expr) -> Rc<[MethodKey]> {
        let ExprKind::Call { class, method, direct, .. } = &e.kind else {
            return if matches!(e.kind, ExprKind::New { .. }) { targets(p, e).into() } else { Rc::default() };
        };
        if let Some(known) = self.0.borrow().get(&Said(class, method, *direct)) {
            return known.clone();
        }
        let found: Rc<[MethodKey]> = targets(p, e).into();
        self.0.borrow_mut().insert((class.clone(), method.clone(), *direct), found.clone());
        found
    }
}

/// A method and the number of a parameter, to look for them without making a key of the two.
#[derive(Hash)]
struct Param<'a>(&'a MethodKey, usize);

impl hashbrown::Equivalent<(MethodKey, usize)> for Param<'_> {
    fn equivalent(&self, key: &(MethodKey, usize)) -> bool {
        *self.0 == key.0 && self.1 == key.1
    }
}

/// A fact: the place under this name holds something. What it is found by can change.
#[derive(Clone, PartialEq)]
struct Fact {
    name: String,
    fields: Vec<FieldKey>,
    locals: Vec<String>,
    /// It is about what a container holds, not about the container.
    content: bool,
    /// How many elements the container has at least, where that is what it is about.
    least: i64,
}

/// The place that `e` reads, if it is found without running anything.
fn place(e: &Expr) -> Option<Fact> {
    let plain =
        |name: String| Fact { name, fields: Vec::new(), locals: Vec::new(), content: false, least: 0 };
    Some(match &e.kind {
        ExprKind::Local(n) => Fact { locals: vec![n.clone()], ..plain(n.clone()) },
        ExprKind::This => plain("this".into()),
        ExprKind::Int(n) => plain(n.to_string()),
        ExprKind::Str(s) => plain(format!("{s:?}")),
        ExprKind::Static { class, name } => {
            Fact { fields: vec![(class.clone(), name.clone())], ..plain(format!("{class}::{name}")) }
        }
        ExprKind::Field { obj, class, name } => {
            let mut of = place(obj)?;
            of.name = format!("{}.{class}.{name}", of.name);
            of.fields.push((class.clone(), name.clone()));
            of
        }
        // The cause of a failure can be given to it later, but not taken away.
        ExprKind::Op(name, args) if name == "exc.cause" => {
            let of = place(args.first()?)?;
            Fact { name: format!("{}.cause", of.name), ..of }
        }
        _ => return None,
    })
}

/// That the container has so many elements.
fn filled(container: &Expr, least: i64) -> Option<Fact> {
    let of = place(container).filter(|_| least > 0)?;
    Some(Fact { name: format!("{}[]", of.name), content: true, least, ..of })
}

/// Whether the operation takes the first or the last element out of a container.
pub fn takes(op: &str) -> bool {
    matches!(
        op,
        "deque.poll_front"
            | "deque.poll_back"
            | "deque.pop_front"
            | "deque.pop_back"
            | "list.remove_first"
            | "list.remove_last"
    )
}

/// Whether all that the operation does is to put something into a container.
fn adds(op: &str) -> bool {
    matches!(
        op,
        "map.put" | "map.put_if_absent" | "map.put_all" | "list.push" | "list.insert" | "set.add" | "add_all"
    ) || op.starts_with("deque.push")
        || op.starts_with("deque.offer")
}

/// The map whose keys a loop goes over: the keys as they are, or a list or a set of them.
fn walked_keys(over: &Expr) -> Option<&Expr> {
    match &over.kind {
        ExprKind::Op(op, args) if op == "map.keys" => args.first(),
        ExprKind::Op(op, args)
            if matches!(
                op.as_str(),
                "list.copy" | "list.frozen_copy" | "set.copy_hash" | "set.copy_linked" | "set.copy_tree"
            ) =>
        {
            walked_keys(&args[0])
        }
        _ => None,
    }
}

/// That the map has the key.
fn entry(p: &Closed, map: &Expr, key: &Expr) -> Option<Fact> {
    // A record of the same value is the same key.
    let key = match (&key.kind, &key.ty) {
        (ExprKind::New { args, .. }, Type::Class(c, _))
            if p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Record) =>
        {
            match &args[..] {
                [value] => value,
                _ => key,
            }
        }
        _ => key,
    };
    let (m, k) = (place(map)?, place(key)?);
    Some(Fact {
        name: format!("{}[{}]", m.name, k.name),
        fields: [m.fields, k.fields].concat(),
        locals: [m.locals, k.locals].concat(),
        content: true,
        least: 0,
    })
}

/// What is there whenever a method has run: its object's fields, by way of `this`, and statics.
type Fills = HashMap<MethodKey, Vec<Fact>>;

struct Walker<'a> {
    p: &'a Closed,
    effects: &'a Effects,
    gives: &'a gives::Gives<'a>,
    fills: &'a Fills,
    known: Vec<Fact>,
    /// What is known at each of the places where the method ends that were seen so far.
    ends: Option<Vec<Fact>>,
    out: &'a mut There,
}

impl Walker<'_> {
    fn knows(&self, f: &Option<Fact>) -> bool {
        f.as_ref().is_some_and(|f| self.known.iter().any(|k| k.name == f.name))
    }

    fn learn(&mut self, f: Option<Fact>) {
        // A local alone is for inference to follow.
        self.known.extend(f.filter(|f| f.content || !f.fields.is_empty()));
    }

    /// The method can end here.
    fn leave(&mut self) {
        match &mut self.ends {
            Some(ends) => ends.retain(|f| self.known.iter().any(|k| k.name == f.name)),
            None => self.ends = Some(self.known.clone()),
        }
    }

    /// What the parts of an expression had to be there for has been read through.
    fn learn_needed(&mut self, parts: &[&Expr]) {
        for x in parts.iter().filter(|x| self.p.needed.contains(&x.id)) {
            let at = place(x);
            if !self.knows(&at) {
                self.learn(at);
            }
        }
    }

    /// What is there once a call has run, whichever method it runs.
    fn learn_filled(&mut self, e: &Expr) {
        let ExprKind::Call { recv, args, .. } = &e.kind else { return };
        let to = self.effects.calls.of(self.p, e);
        let Some((first, others)) = to.split_first() else { return };
        let Some(all) = self.fills.get(first) else { return };
        let in_all = |f: &&Fact| {
            let has = |k: &MethodKey| self.fills.get(k).is_some_and(|fs| fs.iter().any(|o| o.name == f.name));
            others.iter().all(has)
        };
        // The object can have been another one before what the method is given was worked out.
        let of = recv.as_deref().and_then(place).filter(|of| {
            let moves = std::cell::Cell::new(false);
            let mut look = |x: &Expr| {
                let assigned = self.effects.assigned(self.p, x);
                let local = matches!(&x.kind, ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }
                    if matches!(&target.kind, ExprKind::Local(n) if of.locals.contains(n)));
                moves.set(moves.get() || local || of.fields.iter().any(|f| assigned.contains(f)));
            };
            args.iter().for_each(|a| walk_expr(a, &mut look, &mut |_| {}));
            !moves.get()
        });
        let there = |f: &Fact| match (f.name.strip_prefix("this."), &of) {
            (None, _) => Some(f.clone()),
            (Some(rest), Some(of)) => Some(Fact {
                name: format!("{}.{rest}", of.name),
                fields: [of.fields.clone(), f.fields.clone()].concat(),
                ..of.clone()
            }),
            _ => None,
        };
        let found: Vec<Fact> = all.iter().filter(in_all).filter_map(there).collect();
        for f in found {
            if !self.knows(&Some(f.clone())) {
                self.known.push(f);
            }
        }
    }

    /// What a test shows where it gives `truth`.
    fn learn_from(&mut self, c: &Expr, truth: bool) {
        match &c.kind {
            ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } if (*op == BinOp::Ne) == truth => {
                if matches!(r.kind, ExprKind::Null) {
                    self.learn(place(l));
                } else if matches!(l.kind, ExprKind::Null) {
                    self.learn(place(r));
                }
            }
            ExprKind::Is { e, .. } if truth => self.learn(place(e)),
            ExprKind::Logic { and, l, r } if *and == truth => {
                let known = std::mem::take(&mut self.known);
                self.learn_from(l, truth);
                // What the second part changes is not what the first has looked at.
                walk_expr(r, &mut |e| self.forget_after(e), &mut |_| {});
                let learnt = std::mem::replace(&mut self.known, known);
                self.known.extend(learnt);
                self.learn_from(r, truth);
            }
            ExprKind::Unary { op: UnOp::Not, e } => self.learn_from(e, !truth),
            ExprKind::Op(op, args) if op == "is_empty" && !truth => self.learn(filled(&args[0], 1)),
            // `size() > 1`, and the like.
            ExprKind::Binary { op, l, r } => {
                let ((ExprKind::Op(len, args), ExprKind::Int(n)), true) = ((&l.kind, &r.kind), truth) else {
                    return;
                };
                let least = match op {
                    BinOp::Gt => *n + 1,
                    BinOp::Ge | BinOp::Eq => *n,
                    _ => 0,
                };
                if len == "len" {
                    self.learn(filled(&args[0], least));
                }
            }
            ExprKind::Op(op, args) if op == "map.has" && truth => {
                self.learn(entry(self.p, &args[0], &args[1]));
            }
            _ => {}
        }
    }

    fn forget(&mut self, fields: &Places, local: Option<&str>, contents: bool) {
        self.known.retain(|f| {
            !(f.fields.iter().any(|x| fields.contains(x))
                || local.is_some_and(|n| f.locals.iter().any(|l| l == n))
                || contents && f.content)
        });
    }

    /// Forgets what `e` itself, once its parts are worked out, can change.
    fn forget_after(&mut self, e: &Expr) {
        // What takes one element out leaves the others there, also under another name.
        if let ExprKind::Op(op, _) = &e.kind
            && takes(op)
        {
            self.known.iter_mut().for_each(|f| f.least -= i64::from(f.name.ends_with("[]")));
            self.known.retain(|f| f.least > 0 || !f.name.ends_with("[]"));
            return;
        }
        let local = match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Local(n) => Some(n.as_str()),
                _ => None,
            },
            _ => None,
        };
        let contents = match &e.kind {
            ExprKind::Call { .. } | ExprKind::New { .. } => true,
            ExprKind::Op(op, args) => {
                let function = args.iter().any(|a| matches!(a.ty, Type::Fn(..)));
                let reads = !function && crate::touches::reads(op)
                    || matches!(
                        op.as_str(),
                        "len" | "is_empty" | "map.has" | "map.get" | "map.get_or" | "list.get" | "has"
                    )
                    || adds(op)
                    || op.starts_with("out.")
                    || op.starts_with("str.")
                    || op.starts_with("math.")
                    || op.starts_with("sb.")
                    || op.starts_with("deque.peek");
                !reads
            }
            _ => false,
        };
        let fields = self.effects.assigned(self.p, e);
        if contents || local.is_some() || !fields.is_empty() {
            self.forget(&fields, local, contents);
        }
    }

    /// Forgets what running the statements, any number of times, can change.
    fn forget_all(&mut self, body: &[Stmt]) {
        let mut taken = false;
        walk(
            body,
            &mut |e| {
                taken |= matches!(&e.kind, ExprKind::Op(op, _) if op.starts_with("deque.p"));
                self.forget_after(e);
            },
            &mut |_| {},
        );
        self.known.retain(|f| !taken || !f.name.ends_with("[]"));
    }

    /// What is known of an entry as each round of a loop begins: that one round takes its own entry
    /// out of the map leaves those of the others there.
    fn stays(&mut self, entry: Option<Fact>, body: &[Stmt], key: &str) -> Option<Fact> {
        let entry = entry?;
        let known = std::mem::replace(&mut self.known, vec![entry.clone()]);
        walk(
            body,
            &mut |e| {
                let own = matches!(&e.kind, ExprKind::Op(op, args) if op == "map.remove"
                    && self::entry(self.p, &args[0], &args[1]).is_some_and(|f| f.name == entry.name)
                    && matches!(&args[1].kind, ExprKind::Local(n) if n == key));
                if !own {
                    self.forget_after(e);
                }
            },
            &mut |_| {},
        );
        let stays = !std::mem::replace(&mut self.known, known).is_empty();
        stays.then_some(entry)
    }

    /// Keeps what holds on both ways.
    fn meet(&mut self, other: &[Fact]) {
        for f in &mut self.known {
            let least = other.iter().filter(|o| o.name == f.name).map(|o| o.least).max();
            f.least = f.least.min(least.unwrap_or(0));
        }
        self.known.retain(|f| {
            let same = |o: &Fact| o.name == f.name && o.fields == f.fields && o.locals == f.locals;
            (f.least > 0 || !f.name.ends_with("[]")) && other.iter().any(same)
        });
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Logic { and, l, r } => {
                self.expr(l);
                let before = self.known.clone();
                self.learn_from(l, *and);
                self.expr(r);
                self.meet(&before);
            }
            // The test goes first: a resource that is missing is not closed.
            ExprKind::Op(op, args) if op == "close" && args.len() == 2 => {
                self.expr(&args[1]);
                let before = self.known.clone();
                self.learn_from(&args[1], true);
                self.expr(&args[0]);
                self.meet(&before);
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn_from(c, true);
                self.expr(t);
                let there = std::mem::replace(&mut self.known, before.clone());
                self.learn_from(c, false);
                self.expr(other);
                self.meet(&there);
                self.meet(&before);
            }
            ExprKind::Lambda { body, .. } => {
                // It runs when all this can be different, and its ends are not the method's.
                let before = std::mem::take(&mut self.known);
                let ends = self.ends.take();
                self.stmts(body);
                (self.known, self.ends) = (before, ends);
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject);
                let before = self.known.clone();
                let mut after = before.clone();
                for a in arms {
                    self.known = before.clone();
                    // One that is compared with a value is there where it is that.
                    if a.pats.iter().all(|q| matches!(q, Pat::Const(_))) {
                        self.learn(place(subject));
                    }
                    a.guard.iter().for_each(|g| self.expr(g));
                    let ends = self.stmts(&a.body);
                    if !ends {
                        std::mem::swap(&mut self.known, &mut after);
                        self.meet(&after.clone());
                        std::mem::swap(&mut self.known, &mut after);
                    }
                }
                self.known = after;
            }
            ExprKind::Assign { target, value } => {
                let mut parts = Vec::new();
                children(target, &mut |x| parts.push(x), &mut |_| {});
                parts.iter().for_each(|x| self.expr(x));
                self.expr(value);
                self.learn_needed(&parts);
                let there = self.gives.something(value);
                if there {
                    self.out.sure.insert(value.id);
                }
                self.forget_after(e);
                if there {
                    self.learn(place(target));
                }
            }
            _ => {
                let mut parts = Vec::new();
                children(e, &mut |x| parts.push(x), &mut |_| {});
                parts.iter().for_each(|x| self.expr(x));
                self.learn_needed(&parts);
                let known = match &e.kind {
                    ExprKind::Field { .. } | ExprKind::Static { .. } => self.knows(&place(e)),
                    ExprKind::Op(op, _) if op == "exc.cause" => self.knows(&place(e)),
                    ExprKind::Op(op, args) if matches!(op.as_str(), "map.get" | "map.remove") => {
                        self.knows(&entry(self.p, &args[0], &args[1]))
                    }
                    ExprKind::Op(op, args)
                        if matches!(
                            op.as_str(),
                            "deque.poll_front" | "deque.poll_back" | "deque.peek_front" | "deque.peek_back"
                        ) =>
                    {
                        self.knows(&filled(&args[0], 1))
                    }
                    _ => false,
                };
                if let ExprKind::Op(op, args) = &e.kind
                    && (takes(op) || op == "list.remove_at" && crate::ends::is_last(&args[1], &args[0]))
                    && self.knows(&filled(&args[0], 1))
                {
                    self.out.filled.insert(e.id);
                }
                if known {
                    self.out.values.insert(e.id);
                }
                self.forget_after(e);
                self.learn_filled(e);
                if let ExprKind::Op(op, args) = &e.kind {
                    if matches!(op.as_str(), "map.put" | "map.compute_if_absent") {
                        self.learn(entry(self.p, &args[0], &args[1]));
                    } else if op == "list.push"
                        || op.starts_with("deque.push")
                        || op.starts_with("deque.offer")
                    {
                        self.learn(filled(&args[0], 1));
                    }
                }
            }
        }
    }

    /// Says whether the code after the statements is never reached.
    fn stmts(&mut self, body: &[Stmt]) -> bool {
        let mut ends = false;
        for s in body {
            ends |= self.stmt(s);
        }
        ends
    }

    fn stmt(&mut self, s: &Stmt) -> bool {
        match &s.kind {
            StmtKind::Let { name, init, .. } => {
                if let Some(e) = init {
                    self.expr(e);
                    if self.gives.something(e) {
                        self.out.sure.insert(e.id);
                    }
                }
                self.forget(&Places::default(), Some(name), false);
                false
            }
            StmtKind::Expr(e) => {
                self.expr(e);
                matches!(&e.kind, ExprKind::Op(name, _) if name == "sys.exit")
            }
            StmtKind::If { c, t, e } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn_from(c, true);
                let a = self.stmts(t);
                let there = std::mem::replace(&mut self.known, before);
                self.learn_from(c, false);
                let b = self.stmts(e);
                if b && !a {
                    self.known = there;
                } else if !a {
                    self.meet(&there);
                }
                a && b
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                self.forget_all(std::slice::from_ref(s));
                let before = self.known.clone();
                if let Some(c) = cond.as_ref().filter(|_| *after) {
                    // The first time, nothing has been asked yet.
                    self.stmts(body);
                    self.known = before;
                    self.expr(c);
                    if !crate::infer::breaks(body) {
                        self.learn_from(c, false);
                    }
                    return false;
                }
                if let Some(c) = cond {
                    self.expr(c);
                    self.learn_from(c, true);
                }
                self.stmts(body);
                self.known = before.clone();
                self.stmts(update);
                self.known = before;
                if let Some(c) = cond
                    && !crate::infer::breaks(body)
                {
                    self.learn_from(c, false);
                }
                cond.is_none() && !crate::infer::breaks(body)
            }
            StmtKind::Each { name, over, body, .. } => {
                self.expr(over);
                self.forget_all(body);
                self.forget(&Places::default(), Some(name), false);
                let before = self.known.clone();
                if let Some(map) = walked_keys(over) {
                    let key = Expr { kind: ExprKind::Local(name.clone()), ..over.clone() };
                    let there = self.stays(entry(self.p, map, &key), body, name);
                    self.learn(there);
                }
                self.stmts(body);
                self.known = before;
                false
            }
            StmtKind::Block(b) => self.stmts(b),
            StmtKind::Labeled { body, .. } => {
                self.forget_all(body);
                let before = self.known.clone();
                self.stmts(body);
                self.known = before;
                false
            }
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    self.expr(&r.init);
                }
                self.forget_all(std::slice::from_ref(s));
                let before = self.known.clone();
                let outer = self.ends.take();
                self.stmts(body);
                for c in catches {
                    self.known = before.clone();
                    self.stmts(&c.body);
                }
                // What runs in the end can change what was there where the method returned.
                if let Some(ends) = self.ends.take() {
                    self.known = ends;
                    self.forget_all(std::slice::from_ref(s));
                    self.ends = Some(std::mem::take(&mut self.known));
                }
                if let Some(outer) = outer {
                    self.known = outer;
                    self.leave();
                }
                self.known = before.clone();
                self.stmts(last);
                self.known = before;
                false
            }
            StmtKind::Return(e) => {
                e.iter().for_each(|e| self.expr(e));
                self.leave();
                true
            }
            StmtKind::Throw(e) | StmtKind::Yield(e) => {
                self.expr(e);
                true
            }
            StmtKind::Construct { args, .. } => {
                args.iter().for_each(|e| self.expr(e));
                self.known.clear();
                false
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => true,
            StmtKind::Fields => {
                self.known.clear();
                false
            }
        }
    }
}

/// What working something out does with a parameter first.
#[derive(Clone, Copy, PartialEq)]
enum First {
    /// It reads through it: without a value, the program fails here.
    Reads,
    /// Something else that shows happens before, or it is not certain to run.
    Other,
    Nothing,
}

fn demanded(p: &Closed, effects: &Effects) -> HashSet<(MethodKey, usize)> {
    let mut out: HashSet<(MethodKey, usize)> = HashSet::new();
    loop {
        let mut found = out.clone();
        for (k, m) in &p.methods {
            let Some(body) = &m.body else { continue };
            let sees = effects.sees(k);
            if sees.missing {
                continue;
            }
            let d = Demand::new(p, effects, &out, sees);
            let again = turns::read_at_once(&d, m).1;
            for (i, param) in m.params.iter().enumerate() {
                if param.ty.is_prim() || again.contains(&i) {
                    found.extend(again.contains(&i).then(|| (k.clone(), i)));
                    continue;
                }
                if crate::specialize::assigns(body, &param.name) {
                    continue;
                }
                let d = d.of(&param.name);
                if d.fails_without(body) {
                    found.insert((k.clone(), i));
                }
            }
        }
        // One that overrides another is called in its place.
        for (k, m) in
            p.methods.iter().filter(|(_, m)| !matches!(m.kind, MethodKind::Ctor | MethodKind::Static))
        {
            if !(0..m.params.len()).any(|i| found.contains(&(k.clone(), i))) {
                continue;
            }
            for class in p.all_supers(&k.0) {
                let all: Vec<MethodKey> =
                    p.owners(class, &k.1).into_iter().map(|o| (o.to_string(), k.1.clone())).collect();
                if !all.contains(k) {
                    continue;
                }
                for i in 0..p.methods[k].params.len() {
                    if !all.iter().all(|o| found.contains(&(o.clone(), i))) {
                        found.remove(&(k.clone(), i));
                    }
                }
            }
        }
        if found == out {
            return out;
        }
        out = found;
    }
}

/// The key of what a map makes and keeps where it has nothing for the key; the name that what makes
/// it has for the key; and that function.
fn made_for(e: &Expr) -> Option<(&Expr, &str, &Expr)> {
    match &e.kind {
        ExprKind::Op(op, args) if op == "map.compute_if_absent" => match &args[2].kind {
            ExprKind::Lambda { params, .. } if !args[1].ty.is_prim() => {
                Some((&args[1], params.first()?.name.as_str(), &args[2]))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Whether an operation fails where its first operand is missing.
pub fn reads_through(op: &str) -> bool {
    matches!(
        op,
        "len" | "is_empty" | "array.len" | "enum.name" | "enum.ordinal" | "entry.key" | "entry.value"
    ) || ["list.", "map.", "set.", "deque.", "str.", "sb."].iter().any(|k| op.starts_with(k))
        && !matches!(op, "str.concat" | "str.join" | "str.of" | "str.same" | "list.of" | "sb.from")
}

/// The fields and variables that nothing looks at but to read through them: that they have no value
/// at first cannot be told from their being empty, unless the program fails.
fn only_read_through(
    p: &Closed,
    effects: &Effects,
    demanded: &HashSet<(MethodKey, usize)>,
) -> HashSet<FieldKey> {
    let mut out: HashSet<FieldKey> = HashSet::new();
    let holds = |ty: &Type| {
        matches!(
            ty,
            Type::Str
                | Type::Builder
                | Type::Array(_)
                | Type::List(_)
                | Type::Deque(_)
                | Type::Set(_)
                | Type::Map(..)
        )
    };
    for (class, c) in &p.classes {
        out.extend(c.fields.iter().filter(|f| holds(&f.ty)).map(|f| (class.clone(), f.name.clone())));
    }
    out.extend(p.statics.iter().filter(|s| holds(&s.ty)).map(|s| (s.class.clone(), s.name.clone())));
    let place = |e: &Expr| match &e.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    };
    let mut looked: HashSet<FieldKey> = HashSet::new();
    let mut expr = |e: &Expr| {
        let through: Option<&Expr> = match &e.kind {
            ExprKind::Index { array, .. } => Some(array),
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => Some(target),
            ExprKind::Op(op, args) if reads_through(op) || op == "array.fill" => args.first(),
            _ => None,
        };
        let to = effects.calls.of(p, e);
        let args: &[Expr] = match &e.kind {
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => args,
            _ => &[],
        };
        let needed = |x: &Expr| {
            let at = args.iter().position(|a| std::ptr::eq(a, x));
            at.is_some_and(|i| !to.is_empty() && to.iter().all(|t| demanded.contains(&Param(t, i))))
        };
        children(
            e,
            &mut |x| {
                if !through.is_some_and(|t| std::ptr::eq(t, x)) && !needed(x) {
                    looked.extend(place(x));
                }
            },
            &mut |_| {},
        );
    };
    let looked_by: std::cell::RefCell<Vec<FieldKey>> = std::cell::RefCell::new(Vec::new());
    let mut stmt = |s: &Stmt| {
        let over = matches!(s.kind, StmtKind::Each { .. });
        stmt_children(
            s,
            &mut |x| {
                if !over {
                    looked_by.borrow_mut().extend(place(x));
                }
            },
            &mut |_| {},
        );
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut expr, &mut stmt);
    }
    let inits = p.statics.iter().filter_map(|s| s.init.as_ref());
    let given = p.classes.values().flat_map(|c| c.constants.iter().flat_map(|k| k.args.iter()));
    for e in inits.chain(given) {
        looked_by.borrow_mut().extend(place(e));
        walk_expr(e, &mut expr, &mut stmt);
    }
    looked.extend(looked_by.into_inner());
    out.retain(|k| !looked.contains(k));
    out
}

#[derive(Clone, Copy)]
struct Demand<'a> {
    p: &'a Closed,
    effects: &'a Effects,
    name: &'a str,
    known: &'a HashSet<(MethodKey, usize)>,
    /// Whether it is as well to fail before the program does something else that shows, if it is certain
    /// to fail after that.
    late: bool,
    sees: &'a Sees,
    /// The locals that have no value either if there is none under the name.
    more: Option<&'a Lacking<'a>>,
}

/// Names of locals, one after the other.
struct Lacking<'a> {
    name: &'a str,
    next: Option<&'a Lacking<'a>>,
}

impl<'a> Demand<'a> {
    fn new(
        p: &'a Closed,
        effects: &'a Effects,
        known: &'a HashSet<(MethodKey, usize)>,
        sees: &'a Sees,
    ) -> Demand<'a> {
        Demand { p, effects, name: "", known, late: true, sees, more: None }
    }

    /// The same about another name.
    fn of<'b>(&self, name: &'b str) -> Demand<'b>
    where
        'a: 'b,
    {
        Demand { name, more: None, ..*self }
    }

    /// What the condition is if there is no value under the name, where that is certain. The question
    /// whether that very value is there is left alone: what the program says to it is worth keeping.
    fn truth(&self, c: &Expr) -> Option<bool> {
        match &c.kind {
            ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
                let missing = |e: &Expr| matches!(e.kind, ExprKind::Null);
                let lacks = |e: &Expr| !self.is(e) && self.lacks(e);
                (missing(r) && lacks(l) || missing(l) && lacks(r)).then_some(*op == BinOp::Eq)
            }
            // As for `map.get`, no map has anything for it.
            ExprKind::Op(op, args) if op == "map.has" && !self.effects.null_keys => {
                self.lacks(&args[1]).then_some(false)
            }
            // Whoever put it into the set before would have failed after that.
            ExprKind::Op(op, args) if op == "set.add" || op == "has" => {
                let guards = place(&args[0])
                    .and_then(|set| set.fields.last().map(|f| self.effects.guards.contains(f)))
                    .unwrap_or(false);
                (guards && self.lacks(&args[1])).then_some(op == "set.add")
            }
            _ => None,
        }
    }

    fn is(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Local(n) => n == self.name,
            ExprKind::Field { .. } | ExprKind::Static { .. } => place(e).is_some_and(|p| p.name == self.name),
            _ => false,
        }
    }

    /// Whether there is nothing in `e` if there is no value under the name: that itself, or what is
    /// looked up by it.
    fn lacks(&self, e: &Expr) -> bool {
        match &e.kind {
            _ if self.is(e) => true,
            ExprKind::Local(n) => {
                std::iter::successors(self.more, |l| l.next).any(|lacking| lacking.name == n)
            }
            ExprKind::Cast(inner) => self.lacks(inner),
            ExprKind::Op(op, args) => {
                op == "map.get" && !self.effects.null_keys && args.get(1).is_some_and(|key| self.lacks(key))
            }
            ExprKind::Call { args, .. } if !self.effects.finds.is_empty() => {
                let gone: Vec<usize> = (0..args.len()).filter(|i| self.lacks(&args[*i])).collect();
                let to = if gone.is_empty() { Rc::default() } else { self.effects.calls.of(self.p, e) };
                let finds =
                    |t: &MethodKey| gone.iter().any(|i| self.effects.finds.contains(&(t.clone(), *i)));
                !to.is_empty() && to.iter().all(finds)
            }
            _ => false,
        }
    }

    /// Whether running one of the methods can show, where nobody has read through the value yet.
    fn can_show(&self, to: &[MethodKey]) -> bool {
        let shows = if self.late { &self.effects.ends } else { &self.effects.loud };
        self.is_field() || to.iter().any(|t| shows.contains(t))
    }

    /// The same for an operation.
    fn is_loud(&self, op: &str) -> bool {
        match self.late {
            true => op == "sys.exit" || op == "call" && self.effects.functions_end,
            false => is_loud(op),
        }
    }

    /// Whether it is a field, which other code can change.
    fn is_field(&self) -> bool {
        self.name.contains(['.', ':'])
    }

    fn all(&self, parts: &[&Expr]) -> First {
        parts.iter().map(|e| self.expr(e)).find(|f| *f != First::Nothing).unwrap_or(First::Nothing)
    }

    fn expr(&self, e: &Expr) -> First {
        match self.first(e) {
            First::Nothing if fails(e, &self.sees.machine) => First::Other,
            first => first,
        }
    }

    /// Whether `e` shows that there is no value under the name, which is then no failure yet.
    fn shown_missing(&self, e: &Expr) -> bool {
        let given = |parts: &[Expr]| parts.iter().any(|a| self.is(a));
        match &e.kind {
            ExprKind::Concat(parts) => given(parts),
            ExprKind::Op(op, args) => (is_loud(op) || op == "str.of") && given(args),
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                given(args) && self.effects.calls.of(self.p, e).iter().any(|t| self.effects.loud.contains(t))
            }
            _ => false,
        }
    }

    fn first(&self, e: &Expr) -> First {
        let then =
            |first: First, next: &dyn Fn() -> First| if first == First::Nothing { next() } else { first };
        let read = |yes: bool| if yes { First::Reads } else { First::Nothing };
        let shows = |parts: &[&Expr]| {
            if parts.iter().any(|e| self.expr(e) == First::Other) { First::Other } else { First::Nothing }
        };
        match &e.kind {
            ExprKind::Field { obj, .. } => then(self.expr(obj), &|| read(self.lacks(obj))),
            ExprKind::Index { array, index } => {
                then(self.all(&[&**array, &**index]), &|| read(self.lacks(array)))
            }
            ExprKind::Binary { l, r, op } => {
                let tests = matches!(op, BinOp::Eq | BinOp::Ne) && (self.is(l) || self.is(r));
                if tests { First::Other } else { self.all(&[&**l, &**r]) }
            }
            // What may not run says nothing by reading through it, only by what shows.
            ExprKind::Logic { l, r, .. } => then(self.expr(l), &|| shows(&[r])),
            ExprKind::Cond { c, t, e } => then(self.expr(c), &|| {
                let both = self.expr(t) == First::Reads && self.expr(e) == First::Reads;
                if both { First::Reads } else { shows(&[t, e]) }
            }),
            ExprKind::Lambda { .. } => First::Nothing,
            ExprKind::Match { subject, .. } => then(self.expr(subject), &|| First::Other),
            ExprKind::Assign { target, value } => {
                let mut parts = Vec::new();
                children(target, &mut |x| parts.push(x), &mut |_| {});
                parts.push(value);
                let through = matches!(&target.kind,
                    ExprKind::Field { obj: on, .. } | ExprKind::Index { array: on, .. } if self.lacks(on));
                then(self.all(&parts), &|| read(through))
            }
            // `None` is of no class, which nobody sees.
            ExprKind::Is { e, .. } => self.expr(e),
            ExprKind::Call { recv, args, .. } => {
                let parts: Vec<&Expr> = recv.iter().map(|r| &**r).chain(args).collect();
                then(self.all(&parts), &|| {
                    if recv.as_ref().is_some_and(|r| self.lacks(r)) {
                        return First::Reads;
                    }
                    let to = self.effects.calls.of(self.p, e);
                    let passed = args.iter().enumerate().any(|(i, a)| {
                        self.lacks(a)
                            && !to.is_empty()
                            && to.iter().all(|t| self.known.contains(&Param(t, i)))
                    });
                    if passed {
                        First::Reads
                    } else if self.can_show(&to) || self.late && self.shown_missing(e) {
                        First::Other
                    } else {
                        First::Nothing
                    }
                })
            }
            ExprKind::New { args, .. } => then(self.all(&args.iter().collect::<Vec<_>>()), &|| {
                let to = self.effects.calls.of(self.p, e);
                let passed = |(i, a): (usize, &Expr)| {
                    self.lacks(a) && !to.is_empty() && to.iter().all(|t| self.known.contains(&Param(t, i)))
                };
                if args.iter().enumerate().any(passed) {
                    First::Reads
                } else if self.can_show(&to) || self.late && self.shown_missing(e) {
                    First::Other
                } else {
                    First::Nothing
                }
            }),
            ExprKind::Op(op, args) => then(self.all(&args.iter().collect::<Vec<_>>()), &|| {
                let made = made_for(e).filter(|_| self.late && !self.effects.null_keys);
                let fails = |name, make: &Expr| match &make.kind {
                    ExprKind::Lambda { body, .. } => self.of(name).fails_without(body),
                    _ => false,
                };
                if args.first().is_some_and(|a| self.lacks(a)) && reads_through(op)
                    || made.is_some_and(|(key, name, make)| self.lacks(key) && fails(name, make))
                {
                    First::Reads
                } else if self.is_loud(op) || self.late && self.shown_missing(e) {
                    First::Other
                } else {
                    First::Nothing
                }
            }),
            _ => {
                let mut parts = Vec::new();
                children(e, &mut |x| parts.push(x), &mut |_| {});
                then(self.all(&parts), &|| {
                    if self.late && self.shown_missing(e) { First::Other } else { First::Nothing }
                })
            }
        }
    }

    fn stmts(&self, body: &[Stmt]) -> First {
        body.iter().map(|s| self.stmt(s)).find(|f| *f != First::Nothing).unwrap_or(First::Nothing)
    }

    fn stmt(&self, s: &Stmt) -> First {
        let leaves = |body: &[Stmt]| {
            let (mut leaves, mut shows) = (false, false);
            walk(
                body,
                &mut |e| {
                    shows |= matches!(&e.kind, ExprKind::Op(op, _) if self.is_loud(op))
                        || self.can_show(&self.effects.calls.of(self.p, e));
                },
                &mut |s| {
                    leaves |= matches!(
                        s.kind,
                        StmtKind::Return(_) | StmtKind::Throw(_) | StmtKind::Break(_) | StmtKind::Continue(_)
                    );
                },
            );
            leaves || shows
        };
        let after = |first: First, bodies: &[&[Stmt]]| match first {
            First::Nothing if bodies.iter().any(|b| leaves(b)) => First::Other,
            f => f,
        };
        match &s.kind {
            StmtKind::Let { init, .. } => init.as_ref().map_or(First::Nothing, |e| self.expr(e)),
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::If { c, t, e } => {
                let first = self.expr(c);
                if first == First::Nothing && self.stmts(t) == First::Reads && self.stmts(e) == First::Reads {
                    return First::Reads;
                }
                after(first, &[t, e])
            }
            StmtKind::Loop { cond, body, update, after: false, .. } => {
                after(cond.as_ref().map_or(First::Nothing, |c| self.expr(c)), &[body, update])
            }
            StmtKind::Each { over, body, .. } => {
                let first = self.expr(over);
                if first == First::Nothing && self.lacks(over) {
                    return First::Reads;
                }
                after(first, &[body])
            }
            StmtKind::Return(Some(e)) => match self.expr(e) {
                First::Nothing => First::Other,
                f => f,
            },
            StmtKind::Block(b) => self.stmts(b),
            StmtKind::Construct { args, .. } => self.all(&args.iter().collect::<Vec<_>>()),
            StmtKind::Fields => First::Nothing,
            _ => First::Other,
        }
    }
}
