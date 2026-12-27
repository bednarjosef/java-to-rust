//! What a program does not need once it is seen as a whole. A function that only reads a field,
//! hands its arguments on, or works out one short value for its only caller goes into the places
//! that call it. A parameter that nothing uses or that always gets the same value goes, and so do a
//! field or a local that nothing reads, a result that nobody takes and a receiver that its method
//! never asks.

use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns, declared, rename};
use crate::touches::UNSAID;
use hashbrown::{HashMap, HashSet};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// Takes away what the program can do without, once, and says whether there was anything. The steps in
/// `idle` have found nothing lately: they rest until the others find nothing either. `None` if one of
/// them fails.
pub fn dissolve(p: &mut Closed, idle: &mut HashSet<&'static str>) -> Option<bool> {
    type Step = (&'static str, fn(&mut Closed) -> bool);
    let steps: [Step; 24] = [
        ("nobody", crate::nobody::without),
        ("aliases", crate::aliases::without),
        ("iterators", crate::iterators::alone),
        ("wrappers", crate::wrappers::without),
        ("thrown", crate::thrown::thrown),
        ("applied", applied),
        ("inline", inline),
        ("in place", in_place),
        ("loose", crate::loose::loose),
        ("keepers", crate::keepers::keepers),
        ("literals", literals),
        ("whole", crate::whole::objects),
        ("stateless", crate::stateless::without),
        ("parameters", parameters),
        ("constants", constants),
        ("fields", fields),
        ("same", crate::same::same),
        ("results", results),
        ("receivers", receivers),
        ("unread", unread),
        ("unheard", crate::unheard::unheard),
        ("quiet", quiet),
        ("over nothing", over_nothing),
        ("stores", stores),
    ];
    let mut any = false;
    let rested = !idle.is_empty();
    for (name, step) in steps {
        if idle.contains(name) {
            continue;
        }
        let changed = crate::left::step(name, p, step)?;
        if !changed {
            idle.insert(name);
        }
        any |= changed;
    }
    if !any && rested {
        idle.clear();
        return dissolve(p, idle);
    }
    Some(any)
}

/// What can be told of a value that nothing takes.
pub struct Wanted {
    /// The values that Java fails without, where the program catches that failure: what one of them
    /// is in stays, though nothing takes what it gives.
    needed: HashSet<ExprId>,
    /// The constructors that do nothing but give their object its fields.
    makers: HashSet<MethodKey>,
    /// Whether the program catches the failure to make an array of a negative size.
    sizes: bool,
    /// Whether it catches the failure to find an element.
    places: bool,
}

impl Wanted {
    pub fn contains(&self, e: &ExprId) -> bool {
        self.needed.contains(e)
    }
}

pub fn wanted(p: &Closed) -> Wanted {
    let caught = crate::tidy::caught(p);
    let needed = if caught.contains("Null") { p.needed.clone() } else { HashSet::new() };
    let places = ["ArrayIndex", "Index", "TextIndex"].iter().any(|k| caught.contains(k));
    let mut out = Wanted { needed, makers: HashSet::new(), sizes: caught.contains("Size"), places };
    let mut left: Vec<&MethodKey> =
        p.methods.keys().filter(|k| p.methods[*k].kind == MethodKind::Ctor).collect();
    loop {
        let before = left.len();
        let found: Vec<&MethodKey> = left
            .extract_if(.., |k| p.methods[*k].body.iter().flatten().all(|s| only_fills(s, &out)))
            .collect();
        out.makers.extend(found.into_iter().cloned());
        if left.len() == before {
            return out;
        }
    }
}

/// Whether the statement of a constructor only gives the new object something.
fn only_fills(s: &Stmt, wanted: &Wanted) -> bool {
    match &s.kind {
        StmtKind::Let { init, .. } => init.as_ref().is_none_or(|e| idle(e, wanted)),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This))
                && idle(value, wanted)
        }
        StmtKind::Expr(e) => idle(e, wanted),
        StmtKind::If { c, t, e } => idle(c, wanted) && t.iter().chain(e).all(|s| only_fills(s, wanted)),
        StmtKind::Fields => true,
        _ => false,
    }
}

/// Whether nothing is lost without `e`.
fn idle(e: &Expr, wanted: &Wanted) -> bool {
    !wanted.contains(&e.id)
        && match &e.kind {
            ExprKind::New { ctor, args } => {
                matches!(&e.ty, Type::Class(c, _) if wanted.makers.contains(&(c.clone(), ctor.clone())))
                    && args.iter().all(|a| idle(a, wanted))
            }
            ExprKind::NewArray(dims) => dims
                .iter()
                .all(|d| idle(d, wanted) && (!wanted.sizes || matches!(d.kind, ExprKind::Int(0..)))),
            ExprKind::Items(items) => items.iter().all(|i| idle(i, wanted)),
            // A function that nobody has is never run.
            ExprKind::Lambda { .. } => true,
            // An array of a type variable's values is made as one of any values.
            ExprKind::Cast(made) if matches!(made.kind, ExprKind::NewArray(_) | ExprKind::Items(_)) => {
                idle(made, wanted)
            }
            ExprKind::Op(name, args) if made_empty(name) || copies(name) || only_gives(name) => {
                args.iter().all(|a| idle(a, wanted))
            }
            ExprKind::Op(name, args)
                if matches!(name.as_str(), "text" | "sb.text")
                    && args.iter().all(|a| shows_itself(&a.ty)) =>
            {
                args.iter().all(|a| idle(a, wanted))
            }
            ExprKind::Concat(parts) => parts.iter().all(|x| shows_itself(&x.ty) && idle(x, wanted)),
            _ => {
                let mut all = pure(e);
                if all && !wanted.needed.is_empty() {
                    walk_expr(e, &mut |e| all &= !wanted.contains(&e.id), &mut |_| {});
                }
                all
            }
        }
}

/// Whether the operation makes a new container and does nothing else.
pub fn made_empty(name: &str) -> bool {
    matches!(
        name,
        "list.new"
            | "list.of"
            | "deque.new"
            | "heap.new"
            | "sb.new"
            | "map.new_hash"
            | "map.new_linked"
            | "map.new_concurrent"
            | "map.new_tree"
            | "map.new_identity"
            | "set.new_identity"
            | "set.new_hash"
            | "set.new_linked"
            | "set.new_tree"
    )
}

/// Whether the operation makes a container of what is in another, and asks nothing of the values but
/// their hash codes.
pub fn copies(name: &str) -> bool {
    let ordered = name.ends_with("_tree") || name.starts_with("heap.") || name.starts_with("array.");
    let (_, what) = name.split_once('.').unwrap_or(("", name));
    what.starts_with("copy") && !ordered || what == "frozen_copy" || name == "array.clone"
}

/// Whether working the value out does nothing but look at what there is and make a container of it.
fn only_made(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(op, args) if made_empty(op) => args.iter().all(only_made),
        ExprKind::Op(op, args) if copies(op) => args.iter().all(pure),
        ExprKind::Cond { c, t, e } => pure(c) && only_made(t) && only_made(e),
        _ => pure(e),
    }
}

/// Whether the operation gives a new value and can neither fail nor change anything.
fn only_gives(name: &str) -> bool {
    matches!(
        name,
        "array.clone"
            | "math.atan2"
            | "math.cbrt"
            | "math.ceil"
            | "math.cos"
            | "math.exp"
            | "math.floor"
            | "math.hypot"
            | "math.log"
            | "math.log10"
            | "math.pow"
            | "math.rint"
            | "math.round"
            | "math.sin"
            | "math.sqrt"
            | "math.tan"
            | "map.of"
            | "set.of"
            | "str.concat"
            | "str.lower"
            | "str.trim"
            | "str.upper"
    )
}

/// Whether the text of such a value is made without running anything of the program.
fn shows_itself(ty: &Type) -> bool {
    match ty {
        Type::Str | Type::Builder | Type::Boxed(_) => true,
        Type::Array(of) | Type::List(of) | Type::Set(of) | Type::Deque(of) => shows_itself(of),
        Type::Map(k, v) => shows_itself(k) && shows_itself(v),
        ty => ty.is_prim(),
    }
}

/// The methods that each call can run, looked up while the methods' bodies are being changed: by the
/// class and the name that it says, and by whether it means that one.
pub struct Targets {
    calls: HashMap<(String, String, bool), Vec<MethodKey>>,
    /// The constructors that objects are made with.
    made: HashMap<MethodKey, [MethodKey; 1]>,
}

/// What a call says, to look for it without making a key of that.
#[derive(Hash)]
pub struct Said<'a>(pub &'a str, pub &'a str, pub bool);

impl hashbrown::Equivalent<(String, String, bool)> for Said<'_> {
    fn equivalent(&self, key: &(String, String, bool)) -> bool {
        self.1 == key.1 && self.0 == key.0 && self.2 == key.2
    }
}

/// The same for a constructor.
#[derive(Clone, Copy, Hash)]
pub struct Made<'a>(pub &'a str, pub &'a str);

impl hashbrown::Equivalent<MethodKey> for Made<'_> {
    fn equivalent(&self, key: &MethodKey) -> bool {
        self.0 == key.0 && self.1 == key.1
    }
}

impl Targets {
    pub fn new(p: &Closed) -> Targets {
        // The classes that do each thing in their own way.
        let mut owners: HashMap<&str, HashSet<&str>> = HashMap::new();
        for ((class, method), _) in p.methods.iter().filter(|(_, m)| m.body.is_some()) {
            owners.entry(method).or_default().insert(class);
        }
        fn version<'a>(p: &'a Closed, own: &HashSet<&str>, class: &'a str) -> Option<&'a str> {
            if own.contains(class) {
                return Some(class);
            }
            p.nearest(p.classes.get(class)?, &|of| version(p, own, of))
        }
        let mut out = Targets { calls: HashMap::new(), made: HashMap::new() };
        each_expr(p, &mut |e| match &e.kind {
            ExprKind::Call { class, method, direct, .. }
                if !out.calls.contains_key(&Said(class, method, *direct)) =>
            {
                let found: BTreeSet<&str> = match owners.get(method.as_str()) {
                    None => BTreeSet::new(),
                    Some(own) if *direct => version(p, own, class).into_iter().collect(),
                    Some(own) => p.made(class).filter_map(|c| version(p, own, c)).collect(),
                };
                let found = found.into_iter().map(|o| (o.to_string(), method.clone())).collect();
                out.calls.insert((class.clone(), method.clone(), *direct), found);
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty
                    && !out.made.contains_key(&Made(c, ctor))
                {
                    let key = (c.clone(), ctor.clone());
                    out.made.insert(key.clone(), [key]);
                }
            }
            _ => {}
        });
        out
    }

    /// The methods that the call can run, for one that makes no object.
    pub fn called(&self, e: &Expr) -> &[MethodKey] {
        let ExprKind::Call { class, method, direct, .. } = &e.kind else { return &[] };
        self.calls.get(&Said(class, method, *direct)).map_or(&[], Vec::as_slice)
    }

    pub fn of(&self, e: &Expr) -> Vec<MethodKey> {
        self.all(e).into_owned()
    }

    /// The same, for someone who only looks at them.
    pub fn all(&self, e: &Expr) -> Cow<'_, [MethodKey]> {
        match &e.kind {
            ExprKind::Call { .. } => Cow::Borrowed(self.called(e)),
            ExprKind::New { ctor, .. } => match &e.ty {
                Type::Class(c, _) => match self.made.get(&Made(c, ctor)) {
                    Some(one) => Cow::Borrowed(one),
                    None => Cow::Owned(vec![(c.clone(), ctor.clone())]),
                },
                _ => Cow::Borrowed(&[]),
            },
            _ => Cow::Borrowed(&[]),
        }
    }
}

/// Every expression of the program.
pub fn each_expr<'a>(p: &'a Closed, f: &mut dyn FnMut(&'a Expr)) {
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), f, &mut |_| {});
    }
    for s in &p.statics {
        s.init.iter().for_each(|e| walk_expr(e, f, &mut |_| {}));
    }
    for k in p.classes.values().flat_map(|c| &c.constants) {
        k.args.iter().for_each(|e| walk_expr(e, f, &mut |_| {}));
    }
}

/// The class and constructor that a statement in a constructor runs on the same object.
pub fn constructs(s: &Stmt) -> Option<MethodKey> {
    match &s.kind {
        StmtKind::Construct { on: Type::Class(c, _), ctor, .. } => Some((c.clone(), ctor.clone())),
        _ => None,
    }
}

/// How many calls there are of each method.
fn sites(p: &Closed, targets: &Targets) -> HashMap<MethodKey, usize> {
    let mut out: HashMap<MethodKey, usize> = HashMap::new();
    each_expr(p, &mut |e| {
        for k in targets.all(e).iter() {
            *out.entry_ref(k).or_default() += 1;
        }
    });
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let Some(k) = constructs(s) {
                *out.entry(k).or_default() += 1;
            }
        });
    }
    out
}

/// Whether something other than a call in the program can run the method.
pub fn is_fixed(p: &Closed, k: &MethodKey) -> bool {
    *k == p.entry || UNSAID.contains(&k.1.as_str()) || p.classes[&k.0].kind == ClassKind::Exception
}

// ---- functions

struct Short {
    params: Vec<Param>,
    value: Expr,
    /// It is run for what it does, and gives nothing.
    void: bool,
    /// It asks for fields that can get another value.
    asks: bool,
}

/// Gives new numbers to a copy of an expression, which keeps what is known of the original.
pub struct Numbers {
    next: ExprId,
    needed: HashSet<ExprId>,
    untested: HashSet<ExprId>,
    labels: HashMap<ExprId, (String, String)>,
    /// Those of the needed ones whose lack is a failure that the program catches.
    wanted: Wanted,
}

impl Numbers {
    pub fn take(p: &mut Closed) -> Numbers {
        Numbers {
            next: p.exprs,
            wanted: wanted(p),
            needed: std::mem::take(&mut p.needed),
            untested: std::mem::take(&mut p.untested),
            labels: std::mem::take(&mut p.labels),
        }
    }

    pub fn give_back(self, p: &mut Closed) {
        (p.exprs, p.needed, p.untested, p.labels) = (self.next, self.needed, self.untested, self.labels);
    }

    pub fn id(&mut self) -> ExprId {
        self.next += 1;
        self.next
    }

    /// A name for a copy of the local `n` that no other local has.
    pub fn name(&mut self, n: &str) -> String {
        self.next += 1;
        format!("{}#{}", n.split('#').next().unwrap_or(n), self.next)
    }

    pub fn renew(&mut self, e: &mut Expr) {
        rewrite(e, &mut |e| {
            self.next += 1;
            self.copy(e.id, self.next);
            e.id = self.next;
        });
    }

    pub fn copy(&mut self, from: ExprId, to: ExprId) {
        if self.needed.contains(&from) {
            self.needed.insert(to);
        }
        if self.wanted.contains(&from) {
            self.wanted.needed.insert(to);
        }
        if self.untested.contains(&from) {
            self.untested.insert(to);
        }
        if let Some(name) = self.labels.get(&from) {
            self.labels.insert(to, name.clone());
        }
    }
}

/// The methods whose results are numbers that the program only compares, or takes bits of.
fn only_compared(p: &Closed, targets: &Targets) -> HashSet<MethodKey> {
    let (mut asked, mut calls) = (HashSet::new(), Vec::new());
    each_expr(p, &mut |e| match &e.kind {
        ExprKind::Binary { op, l, r } if *op == BinOp::And || op.turned().is_some() => {
            asked.extend([l.id, r.id]);
        }
        ExprKind::Call { .. } if e.ty.is_int() => calls.push(e),
        _ => {}
    });
    let mut out: HashSet<MethodKey> = calls.iter().flat_map(|e| targets.of(e)).collect();
    for e in calls.into_iter().filter(|e| !asked.contains(&e.id)) {
        targets.of(e).iter().for_each(|k| _ = out.remove(k));
    }
    out
}

fn inline(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let sites = sites(p, &targets);
    let compared = only_compared(p, &targets);
    let entrances = crate::waits::entrances(p, &targets);
    let mut short: BTreeMap<MethodKey, Short> = BTreeMap::new();
    for (k, m) in &p.methods {
        let (value, void) = match m.body.as_deref() {
            Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) => (e, false),
            Some(
                [Stmt { kind: StmtKind::Expr(e), .. }]
                | [Stmt { kind: StmtKind::Expr(e), .. }, Stmt { kind: StmtKind::Return(None), .. }],
            ) => (e, true),
            _ => continue,
        };
        let times = sites.get(k).copied().unwrap_or(0);
        if m.kind == MethodKind::Ctor
            || times == 0
            || is_fixed(p, k) && p.classes[&k.0].kind != ClassKind::Exception
            || void && prints(value)
            || entrances.contains(k)
            // What an iterator is asked is known as long as it is a call.
            || crate::nexts::asks(p, k)
            // rustc refuses a division by a zero that it sees.
            || matches!(value.kind, ExprKind::Int(0)) && !compared.contains(k)
            || !(is_access(m, value) && (times < 3 || is_short(m, value))
                || walks(value)
                || times == 1 && weight(m, value) <= 10 && !branches(value))
        {
            continue;
        }
        let asks = asks(p, value);
        short.insert(k.clone(), Short { params: m.params.clone(), value: value.clone(), void, asks });
    }
    // One that calls another of them waits for that one to be gone.
    let calls_one = |s: &Short| {
        let mut found = false;
        walk_expr(
            &s.value,
            &mut |e| found |= targets.all(e).iter().any(|k| short.contains_key(k)),
            &mut |_| {},
        );
        found
    };
    let waiting: Vec<MethodKey> =
        short.iter().filter(|(_, s)| calls_one(s)).map(|(k, _)| k.clone()).collect();
    waiting.iter().for_each(|k| {
        short.remove(k);
    });
    if short.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        let mut alone = HashSet::new();
        let again = given_again(&body);
        walk(&body, &mut |_| {}, &mut |s| {
            if let StmtKind::Expr(e) = &s.kind {
                alone.insert(e.id);
            }
        });
        rewrite_stmts(&mut body, &mut |e| {
            changed |= put_in(p, &targets, &short, &mut numbers, &again, alone.contains(&e.id), e);
        });
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    let mut statics = std::mem::take(&mut p.statics);
    for init in statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut |e| {
            changed |= put_in(p, &targets, &short, &mut numbers, &HashSet::new(), false, e);
        });
    }
    p.statics = statics;
    numbers.give_back(p);
    changed
}

/// Puts what the only method that `e` can call works out in the place of the call.
fn put_in(
    p: &Closed,
    targets: &Targets,
    short: &BTreeMap<MethodKey, Short>,
    numbers: &mut Numbers,
    again: &HashSet<String>,
    alone: bool,
    e: &mut Expr,
) -> bool {
    let to = targets.all(e);
    let [k] = &to[..] else { return false };
    let Some(s) = short.get(k) else { return false };
    let ExprKind::Call { recv, args, .. } = &e.kind else { return false };
    if s.void && !alone || !s.void && !fits(&s.value.ty, &e.ty) {
        return false;
    }
    let known = recv.as_ref().is_none_or(|r| matches!(&r.ty, Type::Class(c, _) if p.extends(c, &k.0)));
    if !known && !walks(&s.value) {
        return false;
    }
    if !args.iter().zip(&s.params).all(|(a, to)| fits(&a.ty, &to.ty)) {
        return false;
    }
    let mut on = recv.as_deref().cloned();
    if let Some(r) = on.as_mut().filter(|_| !known) {
        // Only objects of that class have the method, so the object is one.
        let id = numbers.id();
        numbers.untested.insert(id);
        let kind = ExprKind::Cast(Box::new(r.clone()));
        *r = Expr { id, ty: Type::Class(k.0.clone(), Vec::new()), line: r.line, kind };
    }
    let mut given: Vec<(String, Expr)> = on.into_iter().map(|r| ("this".to_string(), r)).collect();
    given.extend(s.params.iter().map(|q| q.name.clone()).zip(args.iter().cloned()));
    let Some(value) = filled(s, given, numbers, again) else { return false };
    numbers.copy(value.id, e.id);
    *e = Expr { id: e.id, ..value };
    true
}

/// The value with the arguments where the parameters are, if that gives the same.
fn filled(
    s: &Short,
    given: Vec<(String, Expr)>,
    numbers: &mut Numbers,
    again: &HashSet<String>,
) -> Option<Expr> {
    let mut value = s.value.clone();
    if !can_replace(&value, &given, again, &numbers.wanted, s.asks) {
        return None;
    }
    // The copy's own names must not meet those that are around it.
    let own = declared(&[Stmt { line: 0, kind: StmtKind::Expr(value.clone()) }]);
    numbers.renew(&mut value);
    let names = own.into_iter().map(|n| (n.clone(), ExprKind::Local(numbers.name(&n)))).collect();
    let mut body = vec![Stmt { line: value.line, kind: StmtKind::Expr(value) }];
    rename(&mut body, &names);
    let StmtKind::Expr(mut value) = body.pop()?.kind else { return None };
    let given: HashMap<String, Expr> = given.into_iter().collect();
    let mut used: HashSet<String> = HashSet::new();
    rewrite(&mut value, &mut |x| {
        let name = match &x.kind {
            ExprKind::This => "this",
            ExprKind::Local(n) => n,
            _ => return,
        };
        if let Some(a) = given.get(name) {
            let from = x.id;
            let first = used.insert(name.to_string());
            *x = a.clone();
            if !first {
                numbers.renew(x);
            }
            numbers.copy(from, x.id);
        }
    });
    Some(value)
}

/// The values with the arguments of a call where the parameters are.
pub fn all_filled(
    values: Vec<Expr>,
    params: &[Param],
    args: &[Expr],
    numbers: &mut Numbers,
    again: &HashSet<String>,
) -> Option<Vec<Expr>> {
    if !args.iter().zip(params).all(|(a, to)| fits(&a.ty, &to.ty)) {
        return None;
    }
    let given = params.iter().map(|q| q.name.clone()).zip(args.iter().cloned()).collect();
    // All of them together are one value while the arguments are put in.
    let value = Expr { id: 0, ty: Type::Void, line: 0, kind: ExprKind::Items(values) };
    let s = Short { params: params.to_vec(), value, void: false, asks: true };
    match filled(&s, given, numbers, again)?.kind {
        ExprKind::Items(values) => Some(values),
        _ => None,
    }
}

/// Whether a value of the type `from` can stand where one of the type `to` is expected.
fn fits(from: &Type, to: &Type) -> bool {
    from == to || matches!((from, to), (Type::Class(..), Type::Class(..)) | (_, Type::Any))
}

/// Whether the value is one of several, which has a better place in a function than in a line.
fn branches(e: &Expr) -> bool {
    let mut found = false;
    walk_expr(
        e,
        &mut |e| found |= matches!(e.kind, ExprKind::Match { .. } | ExprKind::Cond { .. }),
        &mut |_| {},
    );
    found
}

fn prints(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(op, _) if op.starts_with("out.") || op.starts_with("err."))
}

/// How much there is to `value` besides the parameters of its method.
fn weight(m: &Method, value: &Expr) -> usize {
    let (mut parts, mut statements) = (0, 0);
    walk_expr(
        value,
        &mut |e| {
            let bare = matches!(&e.kind, ExprKind::This)
                || matches!(&e.kind, ExprKind::Local(x) if m.params.iter().any(|p| p.name == *x));
            parts += usize::from(!bare);
        },
        &mut |_| statements += 1,
    );
    parts + statements
}

/// Whether the method only gets at something that has a name of its own already: a field, a
/// constant, another function with the same arguments, a plain question about one of them.
fn is_access(m: &Method, value: &Expr) -> bool {
    fn bare(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Field { obj, .. } => bare(obj),
            ExprKind::Local(_)
            | ExprKind::This
            | ExprKind::Static { .. }
            | ExprKind::Enum { .. }
            | ExprKind::Int(_)
            | ExprKind::Bool(_)
            | ExprKind::Null
            | ExprKind::Char(_) => true,
            _ => false,
        }
    }
    let plain = match &value.kind {
        ExprKind::Binary {
            op: BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge,
            l,
            r,
        } => {
            let through =
                matches!(l.kind, ExprKind::Field { .. }) || matches!(r.kind, ExprKind::Field { .. });
            through && bare(l) && bare(r)
        }
        ExprKind::Unary { op: UnOp::Not, e } => bare(e),
        ExprKind::Assign { target, value } => bare(target) && bare(value),
        ExprKind::Call { recv, args, .. } => recv.iter().all(|r| bare(r)) && args.iter().all(bare),
        // `new Position(line, index)`, of what the object has: where it is, says the name.
        ExprKind::New { args, .. } => {
            let parts = args.iter().filter(|a| matches!(a.kind, ExprKind::Field { .. })).count();
            args.iter().all(bare) && parts < 2
        }
        ExprKind::Op(op, args) => args.iter().all(bare) && !op.starts_with("math."),
        _ => bare(value),
    };
    plain && weight(m, value) <= 4
}

/// Whether the value goes through what is in a field, or looks through a text with a pattern: where that
/// is asked for, a loop or a test can say it.
fn walks(value: &Expr) -> bool {
    matches!(value.ty, Type::Iter(_))
        && matches!(&value.kind, ExprKind::Op(name, args) if name == "iter" && args.iter().all(pure))
        || crate::iterators::walked(value).is_some_and(|list| match &list.kind {
            ExprKind::Op(op, args) => op == "list.copy" && pure(&args[0]),
            kind => matches!(kind, ExprKind::Field { .. } | ExprKind::Local(_)) && pure(list),
        })
        || matches!(&value.kind, ExprKind::Op(name, args) if name == "matcher.new" && args.iter().all(pure))
}

/// Whether the value goes on only if there is something in the local.
fn needs(value: &Expr, name: &str, wanted: &Wanted) -> bool {
    let mut found = false;
    walk_expr(
        value,
        &mut |e| {
            let mut of = e;
            while let ExprKind::Cast(inner) = &of.kind {
                of = inner;
            }
            found |= wanted.contains(&e.id) && matches!(&of.kind, ExprKind::Local(n) if n == name);
        },
        &mut |_| {},
    );
    found
}

/// Whether the value reads as well in many places as the name of its function would.
fn is_short(m: &Method, value: &Expr) -> bool {
    let bare = |e: &Expr| match &e.kind {
        ExprKind::Local(_) | ExprKind::This => true,
        _ => weight(m, e) == 0,
    };
    match &value.kind {
        ExprKind::Index { array, index } => {
            bare(index) && matches!(&array.kind, ExprKind::Field { obj, .. } if bare(obj))
        }
        // `text.charAt(position)`: what the program is at has a name for a reason.
        ExprKind::Op(_, args)
            if args.iter().filter(|a| matches!(a.kind, ExprKind::Field { .. })).count() > 1 =>
        {
            false
        }
        ExprKind::Call { recv: Some(of), .. } if matches!(of.kind, ExprKind::Local(_)) => true,
        // The same thing made of the same constants has a name for a reason.
        ExprKind::New { args, .. } | ExprKind::Call { args, .. } => args
            .iter()
            .any(|a| matches!(a.kind, ExprKind::Local(_) | ExprKind::This | ExprKind::Field { .. })),
        _ => true,
    }
}

/// What working out a value does, in its order.
enum Step<'a> {
    /// It takes the value of a parameter: for certain, or only sometimes.
    Takes(&'a str, bool),
    /// A function that may run at any time has the parameter in it.
    Keeps(&'a str),
    /// It reads what other code can change.
    Looks,
    /// It does that, or can fail.
    Reads,
    Acts,
}

/// Whether the statement takes the value of the local before it does anything else, and in any case.
pub fn takes_first(s: &Stmt, name: &str) -> bool {
    let mut all = Vec::new();
    let mut inside = false;
    stmt_parts(s, &mut |part| match part {
        Part::Expr(e) if !inside => steps(e, true, &mut all),
        _ => inside = true,
    });
    let early = all.iter().find(|s| !matches!(s, Step::Takes(n, _) | Step::Keeps(n) if *n != name));
    matches!(early, Some(Step::Takes(_, true)))
}

fn steps<'a>(e: &'a Expr, sure: bool, out: &mut Vec<Step<'a>>) {
    let all =
        |parts: Vec<&'a Expr>, out: &mut Vec<Step<'a>>| parts.into_iter().for_each(|x| steps(x, sure, out));
    let mut parts = Vec::new();
    match &e.kind {
        ExprKind::Local(n) => out.push(Step::Takes(n, sure)),
        ExprKind::This => out.push(Step::Takes("this", sure)),
        ExprKind::Logic { l, r, .. } => {
            steps(l, sure, out);
            steps(r, false, out);
        }
        ExprKind::Cond { c, t, e } => {
            steps(c, sure, out);
            steps(t, false, out);
            steps(e, false, out);
        }
        ExprKind::Lambda { body, .. } => {
            walk(
                body,
                &mut |x| match &x.kind {
                    ExprKind::Local(n) => out.push(Step::Keeps(n)),
                    ExprKind::This => out.push(Step::Keeps("this")),
                    _ => {}
                },
                &mut |_| {},
            );
        }
        ExprKind::Match { subject, arms } => {
            steps(subject, sure, out);
            for a in arms {
                walk(
                    &a.body,
                    &mut |x| match &x.kind {
                        ExprKind::Local(n) => out.push(Step::Takes(n, false)),
                        ExprKind::This => out.push(Step::Takes("this", false)),
                        ExprKind::Call { .. }
                        | ExprKind::New { .. }
                        | ExprKind::Assign { .. }
                        | ExprKind::Update { .. }
                        | ExprKind::Op(..) => out.push(Step::Acts),
                        _ => {}
                    },
                    &mut |_| {},
                );
                a.guard.iter().for_each(|g| steps(g, false, out));
            }
        }
        ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
            children(target, &mut |x| parts.push(x), &mut |_| {});
            parts.push(value);
            all(parts, out);
            out.push(Step::Acts);
        }
        kind => {
            children(e, &mut |x| parts.push(x), &mut |_| {});
            all(parts, out);
            match kind {
                ExprKind::Field { .. } | ExprKind::Static { .. } => out.push(Step::Looks),
                ExprKind::Index { .. } => out.push(Step::Reads),
                ExprKind::Binary { op: BinOp::Div | BinOp::Rem, .. } => out.push(Step::Reads),
                ExprKind::Cast(_) if !e.ty.is_prim() => out.push(Step::Reads),
                ExprKind::Concat(_) => out.push(Step::Reads),
                ExprKind::Op(name, _) => {
                    let same = Expr {
                        id: 0,
                        ty: e.ty.clone(),
                        line: 0,
                        kind: ExprKind::Op(name.clone(), Vec::new()),
                    };
                    let reads = pure(&same)
                        || matches!(
                            name.as_str(),
                            "array.len"
                                | "list.get"
                                | "str.char_at"
                                | "str.last"
                                | "str.sub"
                                | "str.sub_from"
                                | "map.get"
                                | "map.known"
                                | "map.has"
                                | "has"
                        );
                    out.push(if reads { Step::Reads } else { Step::Acts });
                }
                ExprKind::Call { .. } | ExprKind::New { .. } => out.push(Step::Acts),
                _ => {}
            }
        }
    }
}

/// Whether the value asks for a static, a field of another object, or one that is not final.
fn asks(p: &Closed, value: &Expr) -> bool {
    let fixed = |class: &str, name: &str| {
        let of = p.classes.get(class).and_then(|c| c.fields.iter().find(|f| f.name == name));
        of.is_some_and(|f| f.is_final && !f.is_static)
    };
    let mut found = false;
    walk_expr(
        value,
        &mut |e| match &e.kind {
            ExprKind::Field { obj, class, name } => {
                let own = matches!(obj.kind, ExprKind::This | ExprKind::Field { .. });
                found |= !own || !fixed(class, name);
            }
            ExprKind::Static { .. } => found = true,
            _ => {}
        },
        &mut |_| {},
    );
    found
}

/// Whether the value divides whole numbers by something: rustc refuses a zero that it sees there.
fn divides(value: &Expr) -> bool {
    let mut found = false;
    walk_expr(
        value,
        &mut |e| {
            found |= matches!(e.kind, ExprKind::Binary { op: BinOp::Div | BinOp::Rem, .. }) && e.ty.is_int()
        },
        &mut |_| {},
    );
    found
}

pub fn is_const(a: &Expr) -> bool {
    matches!(
        a.kind,
        ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. }
    )
}

/// Whether the arguments can go where the parameters are in `value`: each is worked out once, or is
/// a name, and nothing changes places that could tell. `again` are the names that get other values;
/// `asks` says whether a field that the value asks for can get one.
fn can_replace(
    value: &Expr,
    given: &[(String, Expr)],
    again: &HashSet<String>,
    wanted: &Wanted,
    asks: bool,
) -> bool {
    let mut all = Vec::new();
    steps(value, true, &mut all);
    let quiet = given.iter().all(|(_, a)| only_made(a));
    let steady = |a: &Expr| match &a.kind {
        ExprKind::This => true,
        ExprKind::Local(n) => quiet || !again.contains(n),
        _ => is_const(a),
    };
    let mut last = 0;
    if given.iter().any(|(_, a)| matches!(a.kind, ExprKind::Int(0))) && divides(value) {
        return false;
    }
    // Nor is `null.length()` a thing to write, though a function that is given it may.
    if given.iter().any(|(n, a)| matches!(a.kind, ExprKind::Null) && needs(value, n, wanted)) {
        return false;
    }
    for (i, (name, a)) in given.iter().enumerate() {
        let kept = all.iter().any(|s| matches!(s, Step::Keeps(n) if *n == name.as_str()));
        let takes: Vec<(usize, bool)> = all
            .iter()
            .enumerate()
            .filter_map(|(at, s)| match s {
                Step::Takes(n, sure) if *n == name.as_str() => Some((at, *sure)),
                _ => None,
            })
            .collect();
        if kept
            && !is_const(a)
            && !matches!(a.kind, ExprKind::This)
            && !matches!(&a.kind, ExprKind::Local(n) if !again.contains(n))
        {
            return false;
        }
        if takes.is_empty() && wanted.contains(&a.id) {
            return false;
        }
        if steady(a) {
            continue;
        }
        if takes.is_empty() && !kept && idle(a, wanted) {
            continue;
        }
        let [(at, sure)] = takes[..] else { return false };
        let before = &all[..at];
        let ok = if only_made(a) {
            !before.iter().any(|s| matches!(s, Step::Acts))
        } else {
            let mut own = Vec::new();
            steps(a, true, &mut own);
            let acts = asks && own.iter().any(|s| matches!(s, Step::Acts));
            sure && !before.iter().any(|s| match s {
                Step::Acts | Step::Reads => true,
                Step::Looks => acts,
                _ => false,
            })
        };
        if !ok || !quiet && i > 0 && at < last {
            return false;
        }
        last = at;
    }
    true
}

/// Runs a function where it is called when it is written right there.
fn applied(p: &mut Closed) -> bool {
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    for m in p.methods.values_mut() {
        let body = m.body.get_or_insert_default();
        let again = given_again(body);
        rewrite_stmts(body, &mut |e| {
            let Some((params, body, args)) = calls_function(e) else { return };
            let [Stmt { kind: StmtKind::Return(Some(value)), .. }] = body else { return };
            let s = Short { params: params.to_vec(), value: value.clone(), void: false, asks: true };
            let given: Vec<(String, Expr)> =
                s.params.iter().map(|q| q.name.clone()).zip(args.iter().cloned()).collect();
            let ok =
                fits(&s.value.ty, &e.ty) && args.iter().zip(&s.params).all(|(a, to)| fits(&a.ty, &to.ty));
            if ok && let Some(value) = filled(&s, given, &mut numbers, &again) {
                numbers.copy(value.id, e.id);
                *e = Expr { id: e.id, ..value };
                changed = true;
            }
        });
    }
    numbers.give_back(p);
    changed
}

/// The function that is called right where it is written, and what it is given.
fn calls_function(e: &Expr) -> Option<(&[Param], &[Stmt], &[Expr])> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "call" => {
            let (f, args) = args.split_first()?;
            let ExprKind::Lambda { params, body, .. } = &f.kind else { return None };
            Some((params, body, args))
        }
        // One that stands for an object of an interface.
        ExprKind::Call { recv: Some(f), method, args, .. } => {
            let ExprKind::Lambda { params, body, method: Some(own) } = &f.kind else { return None };
            (own == method).then_some((params, body, args))
        }
        _ => None,
    }
}

/// The names that get another value after their first.
pub fn given_again(body: &[Stmt]) -> HashSet<String> {
    let mut out = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Local(n) = &target.kind
            {
                out.insert(n.clone());
            }
        },
        &mut |_| {},
    );
    out
}

/// Puts the few statements of a method that has one caller in the place of the call, where that is
/// a statement of its own.
fn in_place(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let sites = sites(p, &targets);
    let entrances = crate::waits::entrances(p, &targets);
    let filling = filling(p, &targets);
    let mut given = crate::drained::goes_on(p);
    given.retain(|k| !changes_others(p, &targets, k));
    let mut few: BTreeMap<MethodKey, Few> = BTreeMap::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let zero =
            |s: &Stmt| matches!(&s.kind, StmtKind::Return(Some(e)) if matches!(e.kind, ExprKind::Int(0)));
        let fixed = is_fixed(p, k) || entrances.contains(k);
        if m.kind == MethodKind::Ctor || fixed || body.last().is_some_and(zero) {
            continue;
        }
        let empty = body.iter().all(|s| matches!(s.kind, StmtKind::Return(None)));
        // Nor has a stream that goes on as it is asked a place to be kept, unless the method can give it.
        let stream = matches!((m.ret.clone(), body.last()), (Type::Stream(_), Some(Stmt { kind: StmtKind::Return(Some(e)), .. }))
            if crate::drained::stays(e));
        // What it does with a function that it is given is the caller's own business.
        let runs = m.params.iter().any(|q| matches!(q.ty, Type::Fn(..)) && uses_local(body, &q.name) == 1);
        let object = m.params.iter().position(|q| runs_object(q, body));
        let once = sites.get(k) == Some(&1);
        let straight = |s: &Stmt| matches!(s.kind, StmtKind::Let { .. } | StmtKind::Return(_));
        if empty
            || stream && body.iter().all(straight) && !given.contains(k)
            || (once || runs && body.len() == 1) && is_brief(body)
            || once && filling.contains(k)
        {
            few.insert(k.clone(), Few { params: m.params.clone(), body: body.clone(), function: None });
        } else if object.is_some() && body.len() <= 2 && is_brief(body) {
            few.insert(k.clone(), Few { params: m.params.clone(), body: body.clone(), function: object });
        }
    }
    let waiting: Vec<MethodKey> = few
        .iter()
        .filter(|(_, one)| {
            let mut found = false;
            walk(&one.body, &mut |_| {}, &mut |s| {
                found |= call_in(s).is_some_and(|(e, _)| targets.all(e).iter().any(|k| few.contains_key(k)));
            });
            found
        })
        .map(|(k, _)| k.clone())
        .collect();
    waiting.iter().for_each(|k| {
        few.remove(k);
    });
    let left = leaving(p, &targets, &few);
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        let again = given_again(&body);
        each_list(&mut body, &mut |list| {
            let mut out = Vec::with_capacity(list.len());
            for s in std::mem::take(list) {
                if call_in(&s).is_some_and(|(e, _)| on_leaving(&targets, &left, e)) {
                    out.push(s);
                    continue;
                }
                match run_here(p, &targets, &few, &mut numbers, &again, &s) {
                    Some(here) => {
                        changed = true;
                        out.extend(here);
                    }
                    None => out.push(s),
                }
            }
            *list = out;
        });
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    numbers.give_back(p);
    changed
}

/// The method that a call runs, with the static that has the object which it runs on.
type OnStatic = (MethodKey, String, String);

fn on_static(targets: &Targets, e: &Expr) -> Option<OnStatic> {
    let ExprKind::Call { recv: Some(r), .. } = &e.kind else { return None };
    let ExprKind::Static { class, name } = &r.kind else { return None };
    let to = targets.all(e);
    let [k] = &to[..] else { return None };
    Some((k.clone(), class.clone(), name.clone()))
}

/// Those of the methods that give the static another object than the one that they run on: `current` in
/// `void leave() { current = next; left++; }` is not the one that left.
fn leaving(p: &Closed, targets: &Targets, few: &BTreeMap<MethodKey, Few>) -> HashSet<OnStatic> {
    let mut asked: HashMap<OnStatic, &Expr> = HashMap::new();
    each_expr(p, &mut |e| {
        if let Some(on) = on_static(targets, e).filter(|on| few.contains_key(&on.0))
            && let ExprKind::Call { recv: Some(r), .. } = &e.kind
        {
            asked.insert(on, r);
        }
    });
    if asked.is_empty() {
        return HashSet::new();
    }
    let touches = crate::touches::Touches::find(p);
    asked.retain(|(k, ..), r| touches.changes(p, &few[k].body, r));
    asked.into_keys().collect()
}

fn on_leaving(targets: &Targets, left: &HashSet<OnStatic>, e: &Expr) -> bool {
    !left.is_empty() && on_static(targets, e).is_some_and(|on| left.contains(&on))
}

/// A method that is written out where it is called.
struct Few {
    params: Vec<Param>,
    body: Vec<Stmt>,
    /// The parameter that has to be a function, so that it runs where it is written.
    function: Option<usize>,
}

/// The fields that `e` reads, if it does no more than work with some of them and with locals that stay
/// what they are.
fn fields_read<'e>(e: &'e Expr, steady: &dyn Fn(&Expr) -> bool) -> Option<HashSet<&'e str>> {
    let mut out = HashSet::new();
    let mut fine = true;
    walk_expr(
        e,
        &mut |x| match &x.kind {
            ExprKind::Field { name, .. } => _ = out.insert(&name[..]),
            ExprKind::Local(_) | ExprKind::This => fine &= steady(x),
            ExprKind::Binary { op, .. } => fine &= !matches!(op, BinOp::Div | BinOp::Rem),
            ExprKind::Unary { .. } => {}
            _ => fine &= is_const(x),
        },
        &mut |_| {},
    );
    fine.then_some(out)
}

/// The fields that get a value before the first statement that uses the local, where no statement up to
/// there does anything else.
fn set_before<'b>(body: &'b [Stmt], local: &str) -> Option<HashSet<&'b str>> {
    let mut out = HashSet::new();
    for s in body {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
            return None;
        };
        let ExprKind::Field { obj, name, .. } = &target.kind else { return None };
        if !crate::infer::pure(obj) || !crate::infer::pure(value) {
            return None;
        }
        if uses_local(std::slice::from_ref(s), local) > 0 {
            return Some(out);
        }
        out.insert(&name[..]);
    }
    None
}

/// Whether the method runs the one method of the object that it is given, as a statement of its
/// own, and does nothing else with it.
fn runs_object(q: &Param, body: &[Stmt]) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if *n == q.name);
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Expr(e) | StmtKind::Return(Some(e)) | StmtKind::Let { init: Some(e), .. } = &s.kind
            && let ExprKind::Call { recv: Some(r), .. } = &e.kind
        {
            found |= is(r);
        }
    });
    found && matches!(q.ty, Type::Class(..)) && uses_local(body, &q.name) == 1
}

/// The methods that a constructor calls to give fields of the object their first values, where the
/// constructor stays short with their statements in it: the fields have a value from the start then.
fn filling(p: &Closed, targets: &Targets) -> HashSet<MethodKey> {
    const FEW: usize = 16;
    let count = |body: &[Stmt]| {
        let mut statements = 0;
        walk(body, &mut |_| {}, &mut |_| statements += 1);
        statements
    };
    let mut out = HashSet::new();
    for m in p.methods.values().filter(|m| m.kind == MethodKind::Ctor) {
        let own = m.body.as_deref().unwrap_or_default();
        let calls = own.iter().filter_map(|s| match &s.kind {
            StmtKind::Expr(e @ Expr { kind: ExprKind::Call { recv: Some(r), .. }, .. })
                if matches!(r.kind, ExprKind::This) =>
            {
                Some(targets.of(e))
            }
            _ => None,
        });
        for to in calls {
            let [k] = &to[..] else { continue };
            let Some(body) = &p.methods[k].body else { continue };
            let fills = body.iter().any(|s| {
                matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                    if !target.ty.is_prim()
                        && !matches!(value.kind, ExprKind::Null)
                        && matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This)))
            });
            let (mut returns, mut yields) = (0, false);
            walk(body, &mut |_| {}, &mut |s| {
                returns += usize::from(matches!(s.kind, StmtKind::Return(_)));
                yields |= matches!(s.kind, StmtKind::Yield(_));
            });
            let last = matches!(body.last(), Some(Stmt { kind: StmtKind::Return(_), .. }));
            if fills && !yields && returns == usize::from(last) && count(own) + count(body) <= FEW {
                out.insert(k.clone());
            }
        }
    }
    out
}

/// Whether the statements read as well without a name for what they do together: there are few, none
/// goes around, and what they return comes last.
fn is_brief(body: &[Stmt]) -> bool {
    let (mut statements, mut parts, mut returns, mut turns) = (0, 0, 0, false);
    walk(body, &mut |_| parts += 1, &mut |s| {
        statements += 1;
        returns += usize::from(matches!(s.kind, StmtKind::Return(_)));
        turns |= matches!(
            s.kind,
            StmtKind::Loop { .. }
                | StmtKind::Each { .. }
                | StmtKind::Try { .. }
                | StmtKind::Labeled { .. }
                | StmtKind::Yield(_)
        );
    });
    let last = matches!(body.last(), Some(Stmt { kind: StmtKind::Return(_), .. }));
    !turns && statements <= 4 && parts <= 30 && returns == usize::from(last)
}

/// Calls `f` on every list of statements in `body` whose returns are the method's own.
pub fn each_list(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    for s in body.iter_mut() {
        match &mut s.kind {
            StmtKind::If { t, e, .. } => {
                each_list(t, f);
                each_list(e, f);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => each_list(body, f),
            StmtKind::Try { body, catches, last, .. } => {
                each_list(body, f);
                catches.iter_mut().for_each(|c| each_list(&mut c.body, f));
                each_list(last, f);
            }
            _ => {}
        }
    }
    f(body);
}

fn is_named(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= matches!(&x.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// What is worked out first of what the expression needs.
fn first_part(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Op(_, parts) | ExprKind::Concat(parts) => parts.first(),
        ExprKind::Call { recv: Some(e), .. } | ExprKind::Cast(e) | ExprKind::Binary { l: e, .. } => Some(e),
        _ => None,
    }
}

pub fn first_part_mut(e: &mut Expr) -> Option<&mut Expr> {
    match &mut e.kind {
        ExprKind::Op(_, parts) | ExprKind::Concat(parts) => parts.first_mut(),
        ExprKind::Call { recv: Some(e), .. } | ExprKind::Cast(e) | ExprKind::Binary { l: e, .. } => Some(e),
        _ => None,
    }
}

/// How far in is the call that gives a stream, where the expression begins with one.
fn streamed(e: &Expr) -> usize {
    let (mut at, mut depth) = (e, 0);
    loop {
        if matches!((&at.kind, &at.ty), (ExprKind::Call { .. }, Type::Stream(_))) {
            return depth;
        }
        let Some(part) = first_part(at) else { return 0 };
        (at, depth) = (part, depth + 1);
    }
}

/// Whether the method, or what it calls, changes objects that it neither is given nor makes. As long as
/// a stream of it is there, nobody else could look at them.
fn changes_others(p: &Closed, targets: &Targets, k: &MethodKey) -> bool {
    let own = |t: &Type| if let Type::Class(c, _) = t { Some(c.clone()) } else { None };
    let mut known: HashSet<String> = p.methods[k].params.iter().filter_map(|q| own(&q.ty)).collect();
    let mut open = vec![k.clone()];
    let mut seen = HashSet::new();
    let mut changed = HashSet::new();
    while let Some(k) = open.pop() {
        let Some(body) = p.methods.get(&k).and_then(|m| m.body.as_ref()) else { continue };
        if !seen.insert(k) {
            continue;
        }
        walk(
            body,
            &mut |e| {
                open.extend(targets.of(e));
                match &e.kind {
                    ExprKind::New { .. } => known.extend(own(&e.ty)),
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        if let ExprKind::Field { class, .. } = &target.kind {
                            changed.insert(class.clone());
                        }
                    }
                    _ => {}
                }
            },
            &mut |_| {},
        );
    }
    changed.iter().any(|c| !known.iter().any(|o| p.extends(o, c) || p.extends(c, o)))
}

/// The call that a statement begins with, if other statements can take its place, and how far in it is.
fn call_in(s: &Stmt) -> Option<(&Expr, usize)> {
    let mut call = match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if matches!(target.kind, ExprKind::Local(_)) =>
        {
            value
        }
        StmtKind::Expr(e) | StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => e,
        StmtKind::Each { over, .. } if streamed(over) > 0 => over,
        _ => return None,
    };
    // A stream is worked out before what the statement does with it.
    let depth = streamed(call);
    (0..depth).for_each(|_| call = first_part(call).expect("a part"));
    Some((call, depth))
}

/// What `s` does with the statements of the method that it calls in the place of the call.
fn run_here(
    p: &Closed,
    targets: &Targets,
    few: &BTreeMap<MethodKey, Few>,
    numbers: &mut Numbers,
    again: &HashSet<String>,
    s: &Stmt,
) -> Option<Vec<Stmt>> {
    let (call, depth) = call_in(s)?;
    let to = targets.all(call);
    let (params, body, recv, args) = match (&call.kind, &to[..]) {
        // A function that runs where it is written.
        _ if let Some((params, body, args)) = calls_function(call) => {
            let mut returns = 0;
            walk(body, &mut |_| {}, &mut |s| returns += usize::from(matches!(s.kind, StmtKind::Return(_))));
            let last = matches!(body.last(), Some(Stmt { kind: StmtKind::Return(_), .. }));
            if returns != usize::from(last) {
                return None;
            }
            (params, body, None, args)
        }
        (ExprKind::Call { recv, args, .. }, [k]) => {
            let Few { params, body, function } = few.get(k)?;
            if function.is_some_and(|i| !matches!(args[i].kind, ExprKind::Lambda { .. })) {
                return None;
            }
            (&params[..], &body[..], recv.as_ref().map(|r| (r, k)), &args[..])
        }
        _ => return None,
    };
    // What a function needs, and is given nothing for, is only there to fail.
    let needs = |name: &str| {
        let mut found = false;
        let mut look = |e: &Expr| found |= numbers.wanted.contains(&e.id) && is_named(e, name);
        walk(body, &mut look, &mut |_| {});
        found
    };
    if args.iter().zip(params).any(|(a, to)| matches!(a.kind, ExprKind::Null) && needs(&to.name)) {
        return None;
    }
    let mut body = body.to_vec();
    let result = match body.last() {
        Some(Stmt { kind: StmtKind::Return(_), .. }) => match body.pop()?.kind {
            StmtKind::Return(e) => e,
            _ => None,
        },
        _ => None,
    };
    let alone = matches!(&s.kind, StmtKind::Expr(e) if e.id == call.id);
    if !alone && !result.as_ref().is_some_and(|e| fits(&e.ty, &call.ty)) {
        return None;
    }
    if !args.iter().zip(params).all(|(a, to)| fits(&a.ty, &to.ty)) {
        return None;
    }
    let mut names: HashMap<String, ExprKind> = HashMap::new();
    for n in declared(&body) {
        names.insert(n.clone(), ExprKind::Local(numbers.name(&n)));
    }
    // `T x = made();` gives what the statements return the name `x` from the start.
    let same = match (&s.kind, result.as_ref().map(|e| &e.kind)) {
        (StmtKind::Let { name, ty, .. }, Some(ExprKind::Local(own))) => body
            .iter()
            .any(|s| matches!(&s.kind, StmtKind::Let { name: n, ty: t, .. } if n == own && t == ty))
            .then(|| names.insert(own.clone(), ExprKind::Local(name.clone())))
            .is_some(),
        _ => false,
    };
    // Arguments that the first statement begins with stay where they are.
    let given: Vec<(String, Expr)> = params
        .iter()
        .map(|q| q.name.clone())
        .zip(args.iter().cloned())
        .filter(|(_, a)| !matches!(a.kind, ExprKind::Lambda { .. }))
        .collect();
    let head = match body.first().map(|s| &s.kind) {
        Some(StmtKind::If { c, .. }) => Some(c),
        Some(StmtKind::Expr(e) | StmtKind::Let { init: Some(e), .. } | StmtKind::Throw(e)) => Some(e),
        Some(_) => None,
        None => result.as_ref(),
    };
    let uses = |n: &str| {
        let after =
            result.iter().map(|e| Stmt { line: 0, kind: StmtKind::Expr(e.clone()) }).collect::<Vec<_>>();
        uses_local(&body, n) + uses_local(&after, n)
    };
    let steady = |a: &Expr| {
        matches!(&a.kind, ExprKind::Local(n) if !again.contains(n)) || matches!(a.kind, ExprKind::This)
    };
    let first = head.is_some_and(|head| {
        given.iter().all(|(n, a)| steady(a) || uses(n) == 1 && is_named(head, n))
            && can_replace(head, &given, again, &numbers.wanted, true)
    });
    let mut out: Vec<Stmt> = Vec::new();
    let mut receiver = None;
    if let Some((r, k)) = recv {
        let there = matches!(r.kind, ExprKind::This)
            || matches!(&r.kind, ExprKind::Local(n) if !again.contains(n))
            || matches!(&r.kind, ExprKind::Static { .. });
        let empty = body.is_empty() && result.is_none();
        let stream = matches!(call.ty, Type::Stream(_));
        if numbers.wanted.contains(&r.id) && !(stream && there) {
            return None;
        }
        if !matches!(&r.ty, Type::Class(c, _) if p.extends(c, &k.0)) {
            return None;
        }
        let mut own = (**r).clone();
        if stream && !there {
            let name = numbers.name(&crate::generate::snake(&p.classes[&k.0].short));
            own.kind = ExprKind::Local(name.clone());
            let init = Some((**r).clone());
            out.push(Stmt { line: s.line, kind: StmtKind::Let { name, ty: r.ty.clone(), init } });
        } else if !(there || empty && idle(r, &numbers.wanted)) {
            return None;
        }
        receiver = Some(own);
    }
    let mut made = Vec::new();
    let reads: Option<Vec<HashSet<&str>>> = args.iter().map(|a| fields_read(a, &steady)).collect();
    let mut stays: HashSet<&str> = HashSet::new();
    for (q, reads) in params.iter().zip(reads.iter().flatten()) {
        if set_before(&body, &q.name).is_some_and(|set| set.is_disjoint(reads)) {
            stays.insert(&q.name);
        }
    }
    for (a, q) in args.iter().zip(params) {
        let uses = uses(&q.name);
        if uses == 0 && idle(a, &numbers.wanted) {
            continue;
        }
        let once = is_const(a) || matches!(a.kind, ExprKind::Lambda { .. }) || first;
        let asked = stays.contains(&q.name[..]) && uses == 1;
        if (steady(a) || once && uses < 2 || asked) && !assigns(&body, &q.name) {
            names.insert(q.name.clone(), a.kind.clone());
            if matches!(a.kind, ExprKind::New { .. })
                || matches!(a.kind, ExprKind::Local(_)) && !a.ty.is_prim() && !matches!(a.ty, Type::Null)
            {
                made.push((&q.name, &a.ty));
            }
            continue;
        }
        let name = numbers.name(&q.name);
        names.insert(q.name.clone(), ExprKind::Local(name.clone()));
        out.push(Stmt {
            line: s.line,
            kind: StmtKind::Let { name, ty: q.ty.clone(), init: Some(a.clone()) },
        });
    }
    body.extend(result.map(|e| Stmt { line: s.line, kind: StmtKind::Return(Some(e)) }));
    // An argument can be the caller's own object, which is another one than the method's.
    if let Some(r) = receiver {
        let own = "this's";
        let mut first = numbers.wanted.contains(&r.id);
        rewrite_stmts(&mut body, &mut |x| {
            if matches!(x.kind, ExprKind::This) {
                (x.kind, x.ty) = (ExprKind::Local(own.into()), r.ty.clone());
                // It has to be there, as it had for the call.
                if std::mem::take(&mut first) {
                    x.id = r.id;
                }
            }
        });
        names.insert(own.into(), r.kind);
    }
    // An object is of its own class, whatever the parameter is of.
    rewrite_stmts(&mut body, &mut |x| {
        if let ExprKind::Local(n) = &x.kind
            && let Some((_, ty)) = made.iter().find(|m| m.0 == n)
        {
            x.ty = (*ty).clone();
        }
    });
    rename(&mut body, &names);
    rewrite_stmts(&mut body, &mut |x| {
        numbers.next += 1;
        numbers.copy(x.id, numbers.next);
        x.id = numbers.next;
    });
    if let Some(Stmt { kind: StmtKind::Return(Some(value)), .. }) = body.last() {
        let value = value.clone();
        body.pop();
        if same {
            out.extend(body);
            return Some(out);
        }
        let mut s = s.clone();
        let place = match &mut s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) if !alone => &mut **value,
            StmtKind::Expr(e)
            | StmtKind::Let { init: Some(e), .. }
            | StmtKind::Return(Some(e))
            | StmtKind::Each { over: e, .. } => e,
            _ => return None,
        };
        let mut place = place;
        for _ in 0..depth {
            place = first_part_mut(place).expect("a part");
        }
        numbers.copy(place.id, value.id);
        let gone = alone && idle(&value, &numbers.wanted);
        *place = value;
        if !gone {
            body.push(s);
        }
    }
    out.extend(body);
    Some(out)
}

/// The constructor that takes the values of all fields and does nothing else.
pub const FIELDS: &str = "fields/all";

/// How many fields there are at the most that get their values where the object is made.
const NAMED: usize = 128;

/// A constructor that works out the fields and does nothing else.
struct Literal {
    params: Vec<Param>,
    values: Vec<Expr>,
    fields: Vec<Param>,
    /// The fields in the order in which the constructor is given their values.
    order: Vec<usize>,
    /// The constructor that takes the values as they are: another one of the class can have the
    /// name already, for an order of its own.
    name: String,
}

/// The fields of the class and what the constructor gives them, in the order in which it does, if that
/// is all that it does and there are no more than `most` fields.
pub fn worked_out(class: &Class, m: &Method, most: usize) -> Option<(Vec<Param>, Vec<Expr>)> {
    let plan = crate::construct::plan(m.body.as_deref().unwrap_or_default());
    let instance: Vec<&Field> = class.fields.iter().filter(|f| !f.is_static).collect();
    if !plan.rest.is_empty() || instance.is_empty() || instance.len() > most {
        return None;
    }
    let mut fields: Vec<(&Field, Expr)> = Vec::new();
    for q in &plan.parts {
        let crate::construct::Part::Field(name, value) = q else { return None };
        let f = instance.iter().find(|f| f.name == **name)?;
        let mut value = (*value).clone();
        rewrite(&mut value, &mut |x| {
            if let ExprKind::Field { obj, name, .. } = &x.kind
                && matches!(obj.kind, ExprKind::This)
                && let Some((_, given)) = fields.iter().find(|(f, _)| f.name == *name)
                && (matches!(given.kind, ExprKind::Local(_)) || is_const(given))
            {
                *x = Expr { id: x.id, ..given.clone() };
            }
        });
        let mut whole = true;
        walk_expr(&value, &mut |x| whole &= !matches!(x.kind, ExprKind::This), &mut |_| {});
        if !whole {
            return None;
        }
        fields.push((f, value));
    }
    // Then those that it gives nothing.
    for f in instance {
        if !fields.iter().any(|(g, _)| g.name == f.name) {
            fields.push((f, first_value(&f.ty)));
        }
    }
    let param = |f: &Field| Param { name: f.name.clone(), ty: f.ty.clone() };
    Some(fields.into_iter().map(|(f, value)| (param(f), value)).unzip())
}

/// Adds the constructor of `class` that is called `name` and gives each of the fields a parameter.
pub fn add_maker(p: &mut Closed, numbers: &mut Numbers, like: &MethodKey, name: String, fields: Vec<Param>) {
    let class = &like.0;
    let mut make = |ty: &Type, kind| Expr { id: numbers.id(), ty: ty.clone(), line: 0, kind };
    let body = fields
        .iter()
        .map(|Param { name: n, ty }| {
            let obj = make(&Type::Class(class.clone(), Vec::new()), ExprKind::This);
            let field = ExprKind::Field { obj: Box::new(obj), class: class.clone(), name: n.clone() };
            let target = Box::new(make(ty, field));
            let value = Box::new(make(ty, ExprKind::Local(n.clone())));
            Stmt { line: 0, kind: StmtKind::Expr(make(ty, ExprKind::Assign { target, value })) }
        })
        .collect();
    let mut m = p.methods[like].clone();
    m.params = fields;
    m.body = Some(body);
    p.methods.insert((class.clone(), name), m);
}

/// Makes the objects of a constructor that only works out its fields, and that is called once or
/// gets every field as a parameter, by naming the fields where the object is made.
fn literals(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let sites = sites(p, &targets);
    let mut made: BTreeMap<MethodKey, Literal> = BTreeMap::new();
    for (k, m) in &p.methods {
        let class = &p.classes[&k.0];
        if m.kind != MethodKind::Ctor
            || class.kind != ClassKind::Class && !(of_builder(k) && class.kind == ClassKind::Record)
            || is_fixed(p, k)
            || sites.get(k).is_none_or(|n| *n > if of_builder(k) { 3 } else { 1 })
            || takes_fields(&k.1)
            || k.0.contains("$Lambda")
            || !stands_alone(p, &k.0)
        {
            continue;
        }
        let Some((fields, values)) = worked_out(class, m, NAMED) else { continue };
        // The order in which the class names its fields, where that is not when they are worked out.
        let mut order: Vec<usize> = (0..values.len()).collect();
        if of_builder(k) {
            let at = |i: &usize| {
                m.params.iter().position(|q| matches!(&values[*i].kind, ExprKind::Local(n) if *n == q.name))
            };
            order.sort_by_key(|i| at(i).unwrap_or(usize::MAX));
        }
        let names = |fields: &[Param]| fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        let own = names(&fields);
        let there = p.methods.get(&(k.0.clone(), FIELDS.to_string())).map(|m| names(&m.params));
        let other = made.iter().any(|(q, l)| q.0 == k.0 && names(&l.fields) != own);
        let name = match other || there.is_some_and(|there| there != own) {
            true => format!("{FIELDS}/{}", own.join(",")),
            false => FIELDS.to_string(),
        };
        made.insert(k.clone(), Literal { params: m.params.clone(), values, fields, order, name });
    }
    if made.is_empty() {
        return false;
    }
    // The names of what the constructors take that take all fields.
    let whole: HashMap<MethodKey, Vec<Param>> = p
        .methods
        .iter()
        .filter(|(k, _)| takes_fields(&k.1))
        .map(|(k, m)| (k.clone(), m.params.clone()))
        .collect();
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    let mut wanted: BTreeSet<(MethodKey, String)> = BTreeSet::new();
    let mut name = |e: &mut Expr, again: &HashSet<String>| {
        let to = targets.all(e);
        let Some(l) = to.first().and_then(|k| made.get(k)) else { return };
        let ExprKind::New { ctor, args } = &mut e.kind else { return };
        let mut whole = |values: Vec<Expr>| {
            let mut values = values;
            let (params, args) = parted(&mut values, &l.params, args, &whole);
            all_filled(values, &params, &args, &mut numbers, again)
        };
        let (name, values) = match whole(l.values.clone()) {
            Some(values) => (l.name.clone(), values),
            None => {
                let Some(values) = whole(l.order.iter().map(|i| l.values[*i].clone()).collect()) else {
                    return;
                };
                (ordered(&l.order), values)
            }
        };
        wanted.extend(to.iter().map(|k| (k.clone(), name.clone())));
        (*ctor, *args) = (name, values);
        changed = true;
    };
    for k in p.methods.keys().cloned().collect::<Vec<_>>() {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        let again = given_again(&body);
        rewrite_stmts(&mut body, &mut |e| name(e, &again));
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    for init in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut |e| name(e, &HashSet::new()));
    }
    for (k, name) in wanted {
        let Literal { fields, order, name: plain, .. } = &made[&k];
        let fields: Vec<Param> = match name == *plain {
            true => fields.clone(),
            false => order.iter().map(|i| fields[*i].clone()).collect(),
        };
        add_maker(p, &mut numbers, &k, name, fields);
    }
    numbers.give_back(p);
    changed
}

/// The parameters and what they are given, with the fields of an object in its place that is made for the
/// call and that nothing but those are read of: `new Config(new Config(range, 7), name)`, where the one
/// takes over what the other has.
fn parted(
    values: &mut [Expr],
    params: &[Param],
    args: &[Expr],
    whole: &HashMap<MethodKey, Vec<Param>>,
) -> (Vec<Param>, Vec<Expr>) {
    let (mut own, mut given) = (Vec::new(), Vec::new());
    for (q, a) in params.iter().zip(args) {
        let parts = match (&a.kind, &a.ty) {
            (ExprKind::New { ctor, args }, Type::Class(c, _)) => {
                whole.get(&(c.clone(), ctor.clone())).map(|fields| (fields, args))
            }
            _ => None,
        };
        let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if *n == q.name);
        let mut read: HashSet<String> = HashSet::new();
        let mut alone = 0_i32;
        for v in values.iter() {
            walk_expr(
                v,
                &mut |e| match &e.kind {
                    ExprKind::Field { obj, name, .. } if is_it(obj) => {
                        read.insert(name.clone());
                        alone -= 1;
                    }
                    _ => alone += i32::from(is_it(e)),
                },
                &mut |_| {},
            );
        }
        let fine = |(fields, args): &(&Vec<Param>, &Vec<Expr>)| {
            let lost = |(f, a): (&Param, &Expr)| read.contains(&f.name) || only_made(a);
            alone == 0
                && !read.is_empty()
                && read.iter().all(|n| fields.iter().any(|f| f.name == *n))
                && fields.iter().zip(*args).all(lost)
        };
        let Some((fields, args)) = parts.filter(fine) else {
            own.push(q.clone());
            given.push(a.clone());
            continue;
        };
        let name = |field: &str| format!("{}.{field}", q.name);
        for (f, a) in fields.iter().zip(args).filter(|(f, _)| read.contains(&f.name)) {
            own.push(Param { name: name(&f.name), ty: f.ty.clone() });
            given.push(a.clone());
        }
        for v in values.iter_mut() {
            rewrite(v, &mut |e| {
                if let ExprKind::Field { obj, name: field, .. } = &e.kind
                    && is_it(obj)
                {
                    e.kind = ExprKind::Local(name(field));
                }
            });
        }
    }
    (own, given)
}

/// The name of a constructor that takes all fields in another order.
fn ordered(order: &[usize]) -> String {
    let order: Vec<String> = order.iter().map(usize::to_string).collect();
    format!("{FIELDS}/{}", order.join(","))
}

/// Whether the constructor takes the values of all fields and does nothing else.
pub fn takes_fields(ctor: &str) -> bool {
    ctor.starts_with(FIELDS)
}

/// Whether the constructor is made of what a chain of calls gave a builder: the words that said what
/// each value is belong to where the object is made.
fn of_builder(k: &MethodKey) -> bool {
    k.1.contains(':')
}

/// Whether the objects of a class have nothing to do with those of another one.
pub fn stands_alone(p: &Closed, class: &str) -> bool {
    p.classes.iter().filter(|(c, _)| p.extends(class, c)).all(|(above, a)| {
        p.created.iter().all(|c| c == class || !p.extends(c, above))
            && (above == class || a.fields.iter().all(|f| f.is_static))
    })
}

/// What a field of the type holds until it is given something.
pub fn first_value(ty: &Type) -> Expr {
    let kind = match ty {
        Type::Bool => ExprKind::Bool(false),
        Type::Char => ExprKind::Char(0),
        t if t.is_int() => ExprKind::Int(0),
        t if t.is_float() => ExprKind::Float("0.0".into()),
        _ => ExprKind::Null,
    };
    let ty = if matches!(kind, ExprKind::Null) { Type::Null } else { ty.clone() };
    Expr { id: 0, ty, line: 0, kind }
}

// ---- parameters

/// The methods that some call can run in each other's place, or could: what overrides a method takes
/// and gives the same, also where nothing calls it by the name of the class above.
pub fn groups(p: &Closed, targets: &Targets) -> Vec<BTreeSet<MethodKey>> {
    let mut of: BTreeMap<MethodKey, usize> = BTreeMap::new();
    let mut all: Vec<BTreeSet<MethodKey>> = Vec::new();
    for k in p.methods.keys() {
        of.insert(k.clone(), all.len());
        all.push(BTreeSet::from([k.clone()]));
    }
    let overriding = |k: &MethodKey| -> Vec<MethodKey> {
        if p.methods[k].kind != MethodKind::Instance || k.1.starts_with('<') {
            return Vec::new();
        }
        p.targets(&k.0, &k.1).into_iter().map(|(_, owner)| (owner, k.1.clone())).chain([k.clone()]).collect()
    };
    let related: Vec<Vec<MethodKey>> = p.methods.keys().map(overriding).collect();
    for to in targets.calls.values().chain(&related) {
        let mut to = to.iter().filter_map(|k| of.get(k).copied()).collect::<Vec<_>>().into_iter();
        let Some(first) = to.next() else { continue };
        for other in to.filter(|o| *o != first).collect::<BTreeSet<_>>() {
            for k in std::mem::take(&mut all[other]) {
                of.insert(k.clone(), first);
                all[first].insert(k);
            }
        }
    }
    all.retain(|g| !g.is_empty());
    all
}

fn uses_local(body: &[Stmt], name: &str) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name)), &mut |_| {});
    n
}

pub fn same_const(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Null, ExprKind::Null) => true,
        (ExprKind::Bool(a), ExprKind::Bool(b)) => a == b,
        (ExprKind::Int(a), ExprKind::Int(b)) => a == b,
        (ExprKind::Float(a), ExprKind::Float(b)) => a == b,
        (ExprKind::Char(a), ExprKind::Char(b)) => a == b,
        (ExprKind::Str(a), ExprKind::Str(b)) => a == b,
        (ExprKind::Enum { class: a, name: x }, ExprKind::Enum { class: b, name: y }) => a == b && x == y,
        _ => false,
    }
}

fn parameters(p: &mut Closed) -> bool {
    let wanted = wanted(p);
    let targets = Targets::new(p);
    // What each parameter is given, everywhere.
    let mut given: HashMap<MethodKey, Vec<Vec<&Expr>>> = HashMap::new();
    let mut add = |k: &MethodKey, args| {
        let args: &[Expr] = args;
        let list = given.entry_ref(k).or_default();
        list.resize_with(args.len().max(list.len()), Vec::new);
        list.iter_mut().zip(args).for_each(|(to, a)| to.push(a));
    };
    let mut fixed: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| {
        if let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &e.kind {
            targets.all(e).iter().for_each(|k| add(k, args));
        }
    });
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let (Some(k), StmtKind::Construct { args, .. }) = (constructs(s), &s.kind) {
                add(&k, args);
            }
        });
    }
    for (name, c) in &p.classes {
        fixed.extend(c.constants.iter().map(|k| (name.clone(), k.ctor.clone())));
    }
    // What a record is made of stays what it is given, as long as that is something.
    let record =
        |k: &MethodKey| p.classes[&k.0].kind == ClassKind::Record && p.methods[k].kind == MethodKind::Ctor;
    let mut gone: HashMap<MethodKey, BTreeSet<usize>> = HashMap::new();
    let mut constants: Vec<(MethodKey, String, Expr)> = Vec::new();
    let several = |k: &MethodKey| {
        let own = p.methods.range((k.0.clone(), String::new())..).take_while(|(q, _)| q.0 == k.0);
        p.methods[k].kind == MethodKind::Ctor && own.filter(|(_, m)| m.kind == MethodKind::Ctor).count() > 1
    };
    // How often each method names each of its locals.
    let mut named: HashMap<&MethodKey, HashMap<&str, usize>> = HashMap::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| !m.params.is_empty()) {
        let times = named.entry(k).or_default();
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind {
                    *times.entry(n).or_default() += 1;
                }
            },
            &mut |_| {},
        );
    }
    for g in groups(p, &targets) {
        if g.iter().any(|k| {
            is_fixed(p, k) || fixed.contains(k) || p.methods[k].body.is_none() || !given.contains_key(k)
        }) {
            continue;
        }
        let first = g.first().expect("a group has a method");
        for i in 0..p.methods[first].params.len() {
            let args: Vec<&Expr> = g.iter().flat_map(|k| given[k][i].iter().copied()).collect();
            let times = |k| named[k].get(p.methods[k].params[i].name.as_str());
            let uses: usize = g.iter().filter_map(times).sum();
            let moved = || {
                g.iter().any(|k| {
                    let m = &p.methods[k];
                    assigns(m.body.as_deref().unwrap_or_default(), &m.params[i].name)
                })
            };
            let zero = || {
                args.iter().any(|a| matches!(a.kind, ExprKind::Int(0)))
                    && g.iter().any(|k| {
                        let mut found = false;
                        walk(
                            p.methods[k].body.as_deref().unwrap_or_default(),
                            &mut |e| found |= divides(e),
                            &mut |_| {},
                        );
                        found
                    })
            };
            // Nor does a function go on with what is never there.
            let never = || {
                args.iter().any(|a| matches!(a.kind, ExprKind::Null))
                    && g.iter().any(|k| {
                        let m = &p.methods[k];
                        let mut found = false;
                        walk(
                            m.body.as_deref().unwrap_or_default(),
                            &mut |e| found |= needs(e, &m.params[i].name, &wanted),
                            &mut |_| {},
                        );
                        found
                    })
            };
            // A function that does nothing need not be run.
            let nothing = |a: &&Expr| matches!(&a.kind, ExprKind::Lambda { body, .. } if body.is_empty());
            let idle_function = args.iter().all(nothing)
                && g.iter().all(|k| {
                    let m = &p.methods[k];
                    runs_object(&m.params[i], m.body.as_deref().unwrap_or_default())
                });
            let same = idle_function
                || args.windows(2).all(|w| same_const(w[0], w[1]))
                    && args.first().is_some_and(|a| same_const(a, a));
            // What a function is called with once is what it is to work on, and no setting of it.
            let setting = args.first().is_some_and(|a| match a.kind {
                ExprKind::Bool(_) | ExprKind::Null | ExprKind::Lambda { .. } => true,
                ExprKind::Str(_) => args.len() > 2,
                // Others of the class, which are made in another way, have some other number.
                _ => args.len() > if several(first) { 3 } else { 1 },
            });
            // One that takes all fields names them where the object is made.
            let constant = same
                && setting
                && !g.iter().any(record)
                && !moved()
                && !takes_fields(&first.1)
                && !zero()
                && !never()
                && (matches!(args[0].kind, ExprKind::Null | ExprKind::Lambda { .. })
                    || g.iter().all(|k| args[0].ty == p.methods[k].params[i].ty));
            if constant || uses == 0 && args.iter().all(|a| idle(a, &wanted)) {
                for k in &g {
                    gone.entry(k.clone()).or_default().insert(i);
                    if uses > 0 {
                        constants.push((k.clone(), p.methods[k].params[i].name.clone(), args[0].clone()));
                    }
                }
            }
        }
    }
    drop((given, named));
    if gone.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    for (k, name, value) in constants {
        let m = p.methods.get_mut(&k).expect("a key");
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                let (from, line) = (e.id, e.line);
                *e = value.clone();
                e.line = line;
                numbers.renew(e);
                numbers.copy(from, e.id);
            }
        });
        let missing = p.failures.get("Null").filter(|_| matches!(value.kind, ExprKind::Null));
        each_stmt(m.body.get_or_insert_default(), &mut |s| {
            // A method or a field of an object that is never there.
            let of_nothing = |e: &Expr| match &e.kind {
                ExprKind::Call { recv: Some(on), args, .. } => {
                    matches!(on.kind, ExprKind::Null) && args.iter().all(pure)
                }
                ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::Null),
                _ => false,
            };
            if let (StmtKind::Expr(e), Some(class)) = (&s.kind, missing)
                && of_nothing(e)
            {
                let mut error = |ty, kind| {
                    let mut e = Expr { id: 0, line: s.line, ty, kind };
                    numbers.renew(&mut e);
                    e
                };
                let text = error(Type::Str, ExprKind::Str("a value is missing".into()));
                let kind = ExprKind::New { ctor: "library".into(), args: vec![text] };
                s.kind = StmtKind::Throw(error(Type::Class(class.clone(), Vec::new()), kind));
            }
        });
    }
    numbers.give_back(p);
    let without = |list: &mut Vec<Expr>, k: &MethodKey| {
        if let Some(gone) = gone.get(k) {
            let mut i = 0;
            list.retain(|_| {
                i += 1;
                !gone.contains(&(i - 1))
            });
        }
    };
    let shorten = |e: &mut Expr| {
        let to = targets.all(e);
        if let (Some(k), ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = (to.first(), &mut e.kind)
        {
            without(args, k);
        }
    };
    for (k, m) in &mut p.methods {
        if let Some(gone) = gone.get(k) {
            let mut i = 0;
            m.params.retain(|_| {
                i += 1;
                !gone.contains(&(i - 1))
            });
        }
        let body = m.body.get_or_insert_default();
        each_stmt(body, &mut |s| {
            let k = constructs(s);
            if let (Some(k), StmtKind::Construct { args, .. }) = (k, &mut s.kind) {
                without(args, &k);
            }
        });
        rewrite_stmts(body, &mut |e| shorten(e));
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut |e| shorten(e)));
    for k in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        k.args.iter_mut().for_each(|e| rewrite(e, &mut |e| shorten(e)));
    }
    true
}

/// Every statement under `body`, those in functions and matches left out.
pub fn each_stmt(body: &mut [Stmt], f: &mut dyn FnMut(&mut Stmt)) {
    for s in body {
        f(s);
        match &mut s.kind {
            StmtKind::If { t, e, .. } => {
                each_stmt(t, f);
                each_stmt(e, f);
            }
            StmtKind::Loop { update, body, .. } => {
                each_stmt(body, f);
                each_stmt(update, f);
            }
            StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => {
                each_stmt(body, f)
            }
            StmtKind::Try { body, catches, last, .. } => {
                each_stmt(body, f);
                catches.iter_mut().for_each(|c| each_stmt(&mut c.body, f));
                each_stmt(last, f);
            }
            _ => {}
        }
    }
}

// ---- fields

/// Fields that hold the same constant in every object are not part of the objects: what reads one
/// gets the constant, by a name of the class if it says nothing by itself.
fn constants(p: &mut Closed) -> bool {
    let mut given: BTreeMap<(String, String), Vec<Expr>> = BTreeMap::new();
    let mut kept: HashSet<(String, String)> = HashSet::new();
    // What the constructors that take all fields are given is what the fields get.
    let mut passed: HashSet<ExprId> = HashSet::new();
    for (_, m) in p.methods.iter().filter(|(k, _)| takes_fields(&k.1)) {
        let mut pass = |e: &Expr| {
            passed.insert(e.id);
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut pass, &mut |_| {});
    }
    each_expr(p, &mut |e| {
        if let ExprKind::New { ctor, args } = &e.kind
            && takes_fields(ctor)
            && let Type::Class(c, _) = &e.ty
            && let Some(m) = p.methods.get(&(c.clone(), ctor.clone()))
        {
            for (q, a) in m.params.iter().zip(args) {
                given.entry((c.clone(), q.name.clone())).or_default().push(a.clone());
            }
        }
    });
    // Reading one is also what finds out that there is no object, if the program can tell.
    let missing = crate::simplify::caught(p, "Null");
    each_expr(p, &mut |e| match &e.kind {
        _ if passed.contains(&e.id) => {}
        ExprKind::Field { obj, class, name }
            if !pure(obj) || missing && !matches!(obj.kind, ExprKind::This | ExprKind::New { .. }) =>
        {
            kept.insert((class.clone(), name.clone()));
        }
        ExprKind::Assign { target, value } => {
            if let ExprKind::Field { class, name, .. } = &target.kind {
                given.entry((class.clone(), name.clone())).or_default().push((**value).clone());
            }
        }
        ExprKind::Update { target, .. } => {
            if let ExprKind::Field { class, name, .. } = &target.kind {
                kept.insert((class.clone(), name.clone()));
            }
        }
        ExprKind::Match { arms, .. } => {
            arms.iter().flat_map(|a| &a.pats).for_each(|q| in_pattern(q, &mut kept));
        }
        _ => {}
    });
    let mut same: BTreeMap<(String, String), Expr> = BTreeMap::new();
    let classes = p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class);
    for (class, field) in classes.flat_map(|(n, c)| c.fields.iter().map(move |f| (n, f))) {
        let key = &(class.clone(), field.name.clone());
        if field.is_static || kept.contains(key) {
            continue;
        }
        let first = first_value(&field.ty);
        let values = given.get(key).map_or(std::slice::from_ref(&first), |v| &v[..]);
        let value = &values[0];
        if !values.iter().all(|v| same_const(v, value))
            || !matches!(value.kind, ExprKind::Null) && value.ty != field.ty
            || field.init.as_ref().is_some_and(|v| !same_const(v, value))
        {
            continue;
        }
        // An object holds it from its beginning on if every constructor starts by giving it.
        let starts = |(k, m): (&MethodKey, &Method)| {
            let body = m.body.as_deref().unwrap_or_default();
            takes_fields(&k.1)
                || body.first().and_then(constructs).is_some_and(|k| k.0 == key.0)
                || crate::construct::plan(body)
                    .parts
                    .iter()
                    .any(|q| matches!(q, crate::construct::Part::Field(n, v) if *n == key.1 && is_const(v)))
        };
        let made = p.methods.iter().filter(|(k, m)| k.0 == key.0 && m.kind == MethodKind::Ctor);
        if same_const(value, &first) || made.clone().count() > 0 && made.clone().all(starts) {
            same.insert(key.clone(), Expr { id: 0, ..value.clone() });
        }
    }
    let mut changed = false;
    let mut named: BTreeSet<(String, String)> = BTreeSet::new();
    let wanted = wanted(p);
    for m in p.methods.values_mut() {
        let mut written = HashSet::new();
        let body = m.body.get_or_insert_default();
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, .. } = &e.kind {
                    written.insert(target.id);
                }
            },
            &mut |_| {},
        );
        let constant = |e: &Expr| -> Option<((String, String), &Expr)> {
            let ExprKind::Field { class, name, obj } = &e.kind else { return None };
            let key = (class.clone(), name.clone());
            // Where nothing asks for the object any more, nothing finds out that it is missing.
            let free = !written.contains(&e.id) && idle(obj, &wanted);
            let value = same.get(&key).filter(|_| free)?;
            Some((key, value))
        };
        // `limit > 0`, where it is always 0.
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Binary { op, l, r } = &e.kind
                && let (Some((_, Expr { kind: ExprKind::Int(a), .. })), ExprKind::Int(b)) =
                    (constant(l), &r.kind)
                && let Some(is) = op.of(*a, *b)
            {
                changed = true;
                e.kind = ExprKind::Bool(is);
            }
            // `charset.equals("UTF-8")`, where there is no other
            if let ExprKind::Op(op, args) = &e.kind
                && op == "equals"
                && let [text, Expr { kind: ExprKind::Str(b), .. }] = &args[..]
                && let Some((_, Expr { kind: ExprKind::Str(a), .. })) = constant(text)
            {
                changed = true;
                e.kind = ExprKind::Bool(a == b);
            }
        });
        rewrite_stmts(body, &mut |e| {
            let Some((key, value)) = constant(e) else { return };
            changed = true;
            if matches!(value.kind, ExprKind::Null | ExprKind::Bool(_) | ExprKind::Enum { .. }) {
                (e.ty, e.kind) = (value.ty.clone(), value.kind.clone());
            } else {
                e.kind = ExprKind::Static { class: key.0.clone(), name: key.1.clone() };
                named.insert(key);
            }
        });
    }
    name_constants(p, named, &|key| same[key].clone());
    changed
}

/// Gives the classes the constants that something asks for by these names.
pub fn name_constants(
    p: &mut Closed,
    named: BTreeSet<(String, String)>,
    value: &dyn Fn(&(String, String)) -> Expr,
) {
    for key in named {
        if !p.statics.iter().any(|s| (&s.class, &s.name) == (&key.0, &key.1)) {
            let mut value = value(&key);
            p.exprs += 1;
            value.id = p.exprs;
            let (ty, (class, name)) = (value.ty.clone(), key);
            p.statics.push(crate::specialize::Static { class, name, ty, init: Some(value), is_final: true });
        }
    }
}

/// Takes away the fields that are only ever given values.
fn fields(p: &mut Closed) -> bool {
    // What a record holds is also read where two of them are compared, or one becomes a text.
    let all = p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class);
    let own = |(name, c): (&String, &Class)| -> Vec<(String, String)> {
        c.fields.iter().filter(|f| !f.is_static).map(|f| (name.clone(), f.name.clone())).collect()
    };
    let all: HashSet<(String, String)> = all.flat_map(own).collect();
    without_statics(p) | without_fields(p, all)
}

/// Takes away the statics that are only ever given values: what a lone object keeps and never looks at
/// is one of them.
fn without_statics(p: &mut Closed) -> bool {
    let mut given: HashSet<*const Expr> = HashSet::new();
    let mut gone: HashSet<(String, String)> = HashSet::new();
    let of = |e: &Expr| match &e.kind {
        ExprKind::Static { class, name } => Some((class.clone(), name.clone())),
        _ => None,
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &s.kind
                && let Some(place) = of(target)
            {
                given.insert(&raw const **target);
                gone.insert(place);
            }
        });
    }
    each_expr(p, &mut |e| {
        if let Some(place) = of(e)
            && !given.contains(&std::ptr::from_ref(e))
        {
            gone.remove(&place);
        }
    });
    for s in p.statics.iter().filter(|s| s.init.as_ref().is_some_and(|e| !pure(e))) {
        gone.remove(&(s.class.clone(), s.name.clone()));
    }
    if gone.is_empty() {
        return false;
    }
    let wanted = wanted(p);
    for m in p.methods.values_mut() {
        drop_stmts(m.body.get_or_insert_default(), &|s| match &s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if of(target).is_some_and(|place| gone.contains(&place)) =>
            {
                Some((!idle(value, &wanted)).then(|| (**value).clone()))
            }
            _ => None,
        });
    }
    p.statics.retain(|s| !gone.contains(&(s.class.clone(), s.name.clone())));
    true
}

/// The program without the fields that rustc says nothing reads.
pub fn without(p: &Closed, unread: &[(String, String)]) -> Option<Closed> {
    let mut out = p.clone();
    let unread: HashSet<(String, String)> = unread.iter().cloned().collect();
    // What another method changes, a constructor can have it change.
    let mut inside = unread.clone();
    for m in p.methods.values().filter(|m| m.kind != MethodKind::Ctor) {
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Field { class, name, .. } = &target.kind
            {
                inside.remove(&(class.clone(), name.clone()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    let methods = out.methods.iter_mut().filter(|(_, m)| m.kind == MethodKind::Ctor);
    methods.for_each(|(_, m)| from_arguments(m, &inside));
    // Those that read such a field are not called, or rustc would know.
    without_unsaid(&mut out, &unread, &HashSet::new());
    without_fields(&mut out, unread).then(|| {
        crate::simplify::simplify(&mut out);
        crate::specialize::dissolved(&mut out);
        out
    })
}

/// Reads the arguments of a constructor where it reads those of the fields that it gives them to. One
/// that gets another value there, while the argument is still asked for, is a local instead.
fn from_arguments(m: &mut Method, fields: &HashSet<(String, String)>) {
    let own = |e: &Expr| match &e.kind {
        ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
            Some((class.clone(), name.clone())).filter(|f| fields.contains(f))
        }
        _ => None,
    };
    let mut names = crate::tidy::names(&m.params, m.body.as_deref().unwrap_or_default());
    let body = m.body.get_or_insert_default();
    let mut times: HashMap<(String, String), usize> = HashMap::new();
    let mut see = |e: &Expr| {
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
            && let Some(field) = own(target)
        {
            *times.entry(field).or_default() += 1;
        }
    };
    walk(body, &mut see, &mut |_| {});
    let mut given: HashMap<(String, String), Option<Expr>> = HashMap::new();
    let mut kept: HashMap<usize, String> = HashMap::new();
    for (i, s) in body.iter().enumerate() {
        if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
            && let Some(field) = own(target)
        {
            let argument = match &value.kind {
                ExprKind::Local(n) if m.params.iter().any(|q| q.name == *n) && !assigns(body, n) => Some(n),
                _ => None,
            };
            let first = argument.filter(|_| !given.contains_key(&field));
            let place = first.map(|n| {
                if times[&field] == 1 || uses_local(&body[i + 1..], n) == 0 {
                    return (**value).clone();
                }
                let mut others = (1..).map(|k| format!("{}#own{k}", field.1));
                let name = others.find(|n| names.insert(n.clone())).expect("there is no end of them");
                kept.insert(i, name.clone());
                Expr { id: 0, ty: target.ty.clone(), line: s.line, kind: ExprKind::Local(name) }
            });
            given.insert(field, place);
        }
    }
    if given.values().flatten().next().is_none() {
        return;
    }
    let read = |(i, mut s): (usize, Stmt)| {
        if let Some(name) = kept.get(&i)
            && let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
        {
            let (ty, init) = (target.ty.clone(), Some((**value).clone()));
            return Stmt { line: s.line, kind: StmtKind::Let { name: name.clone(), ty, init } };
        }
        let gives = matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. })
            if own(target).is_some_and(|field| times[&field] == 1));
        if !gives {
            rewrite_stmt(&mut s, &mut |e| {
                if let Some(Some(argument)) = own(e).and_then(|field| given.get(&field)) {
                    e.kind = argument.kind.clone();
                }
            });
        }
        s
    };
    *body = std::mem::take(body).into_iter().enumerate().map(read).collect();
}

/// The program without the fields that nothing reads, given the classes whose objects are looked at as
/// a whole and the methods that something asks for.
pub fn unasked(p: &Closed, looked_at: &HashSet<String>, asked: &HashSet<MethodKey>) -> Option<Closed> {
    let fields = |p: &Closed| -> HashSet<(String, String)> {
        let all = p.classes.iter().filter(|(name, c)| {
            matches!(c.kind, ClassKind::Class | ClassKind::Record) && !looked_at.contains(*name)
        });
        let own = |(name, c): (&String, &Class)| -> Vec<(String, String)> {
            c.fields.iter().filter(|f| !f.is_static).map(|f| (name.clone(), f.name.clone())).collect()
        };
        all.flat_map(own).collect()
    };
    let mut out = p.clone();
    without_unsaid(&mut out, &fields(p), asked);
    let mut any = false;
    loop {
        let all = fields(&out);
        if !without_fields(&mut out, all) {
            return any.then_some(out);
        }
        any = true;
        crate::simplify::simplify(&mut out);
        crate::specialize::dissolved(&mut out);
    }
}

/// Takes away the methods that are kept because the library would call them, but that nothing asks for,
/// if they read one of the fields.
fn without_unsaid(p: &mut Closed, fields: &HashSet<(String, String)>, asked: &HashSet<MethodKey>) {
    let targets = Targets::new(p);
    let called: HashSet<MethodKey> = targets.calls.values().flatten().cloned().collect();
    p.methods.retain(|k, m| {
        if !UNSAID.contains(&k.1.as_str()) || called.contains(k) || asked.contains(k) {
            return true;
        }
        let mut reads = false;
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                reads |= matches!(&e.kind, ExprKind::Field { class, name, .. }
                    if fields.contains(&(class.clone(), name.clone())));
            },
            &mut |_| {},
        );
        !reads
    });
}

fn without_fields(p: &mut Closed, mut gone: HashSet<(String, String)>) -> bool {
    let wanted = wanted(p);
    // The places that are given something: by where they are, since a copy can have the same number.
    let mut given: HashSet<*const Expr> = HashSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Expr(Expr {
                kind: ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. },
                ..
            }) = &s.kind
                && let ExprKind::Field { obj, class, name } = &target.kind
                && idle(obj, &wanted)
                && (pure(value) || matches!(obj.kind, ExprKind::This))
            {
                given.insert(&raw const **target);
                if hands_on(value, class, name) {
                    given.insert(&raw const **value);
                }
            }
        });
    }
    each_expr(p, &mut |e| {
        if let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty)
            && takes_fields(ctor)
            && let Some(m) = p.methods.get(&(c.clone(), ctor.clone()))
        {
            let same = m.params.iter().zip(args).filter(|(q, a)| hands_on(a, c, &q.name));
            given.extend(same.map(|(_, a)| std::ptr::from_ref(a)));
        }
    });
    each_expr(p, &mut |e| {
        if let ExprKind::Field { class, name, .. } = &e.kind
            && !given.contains(&std::ptr::from_ref(e))
        {
            gone.remove(&(class.clone(), name.clone()));
        }
        if let ExprKind::Match { arms, .. } = &e.kind {
            for q in arms.iter().flat_map(|a| &a.pats) {
                in_pattern(q, &mut gone);
            }
        }
    });
    gone.retain(|(class, name)| {
        p.classes.get(class).is_some_and(|c| c.fields.iter().any(|f| !f.is_static && f.name == *name))
    });
    if gone.is_empty() {
        return false;
    }
    for c in p.classes.values_mut() {
        let class = c.name.clone();
        c.fields.retain(|f| f.is_static || !gone.contains(&(class.clone(), f.name.clone())));
    }
    for m in p.methods.values_mut() {
        drop_stmts(m.body.get_or_insert_default(), &|s| match &s.kind {
            StmtKind::Expr(Expr {
                kind: ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. },
                ..
            }) => match &target.kind {
                ExprKind::Field { class, name, .. } if gone.contains(&(class.clone(), name.clone())) => {
                    // An element that was only kept there is not looked for any more.
                    let found = match &value.kind {
                        ExprKind::Index { array, index } if !wanted.places => {
                            idle(array, &wanted) && idle(index, &wanted)
                        }
                        ExprKind::Op(name, args) if name == "list.get" && !wanted.places => {
                            args.iter().all(|a| idle(a, &wanted))
                        }
                        _ => idle(value, &wanted),
                    };
                    Some((!found).then(|| (**value).clone()))
                }
                _ => None,
            },
            _ => None,
        });
    }
    true
}

/// Whether the value is what the field of another object of the class has.
fn hands_on(value: &Expr, class: &str, name: &str) -> bool {
    matches!(&value.kind, ExprKind::Field { obj, class: c, name: n } if c == class && n == name && pure(obj))
}

fn in_pattern(p: &Pat, gone: &mut HashSet<(String, String)>) {
    if let Pat::Record { class: Type::Class(c, _), fields, subs } = p {
        fields.iter().for_each(|f| {
            gone.remove(&(c.clone(), f.clone()));
        });
        subs.iter().for_each(|q| in_pattern(q, gone));
    }
}

/// Takes the statements away for which `f` gives something, but for the value that it gives.
pub fn drop_stmts(body: &mut Vec<Stmt>, f: &dyn Fn(&Stmt) -> Option<Option<Expr>>) {
    body.retain_mut(|s| match f(s) {
        Some(None) => false,
        Some(Some(e)) => {
            s.kind = StmtKind::Expr(e);
            true
        }
        None => true,
    });
    for s in body {
        match &mut s.kind {
            StmtKind::If { t, e, .. } => {
                drop_stmts(t, f);
                drop_stmts(e, f);
            }
            StmtKind::Loop { update, body, .. } => {
                drop_stmts(body, f);
                drop_stmts(update, f);
            }
            StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => {
                drop_stmts(body, f)
            }
            StmtKind::Try { body, catches, last, .. } => {
                drop_stmts(body, f);
                catches.iter_mut().for_each(|c| drop_stmts(&mut c.body, f));
                drop_stmts(last, f);
            }
            _ => {}
        }
        inner_bodies(s, &mut |body| drop_stmts(body, f));
    }
}

// ---- locals

/// The part of a value that nobody asks for that does something all the same.
pub fn what_acts<'e>(e: &'e Expr, wanted: &Wanted) -> Option<&'e Expr> {
    match &e.kind {
        _ if idle(e, wanted) => None,
        ExprKind::Cast(of) | ExprKind::Unary { e: of, .. } if of.ty.is_prim() && !wanted.contains(&e.id) => {
            what_acts(of, wanted)
        }
        ExprKind::Field { obj, .. } if !wanted.contains(&e.id) => what_acts(obj, wanted),
        ExprKind::Binary { op, l, r } if !matches!(op, BinOp::Div | BinOp::Rem) => {
            match (what_acts(l, wanted), what_acts(r, wanted)) {
                (one, None) | (None, one) => one,
                _ => Some(e),
            }
        }
        _ => Some(e),
    }
}

/// The container that a statement only puts something into, and what it puts there.
pub fn put_into(e: &Expr) -> Option<(&Expr, &[Expr])> {
    const PUTS: [&str; 20] = [
        "clear",
        "array.push",
        "deque.clear",
        "deque.offer",
        "deque.offer_front",
        "deque.push",
        "deque.push_back",
        "deque.push_front",
        "heap.push",
        "list.clear",
        "list.push",
        "list.push_all",
        "list.push_first",
        "map.clear",
        "map.put",
        "map.put_all",
        "map.put_if_absent",
        "sb.push",
        "set.add",
        "set.clear",
    ];
    let ExprKind::Op(op, args) = &e.kind else { return None };
    let (on, what) = args.split_first()?;
    PUTS.contains(&op.as_str()).then_some((on, what))
}

/// Takes away the locals that are only given values, or read for nothing but the next one, as a sum
/// that nobody asks for is, the containers of their own that things are only put into, and the loops
/// that then do nothing.
fn unread(p: &mut Closed) -> bool {
    let wanted = wanted(p);
    let mut any = false;
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        let mut names: HashSet<String> = HashSet::new();
        // The places that a value is given to, and those that are read for it.
        let mut given: HashSet<*const Expr> = HashSet::new();
        // A cast that can fail says so by the local.
        let tests = |e: &Expr| matches!(&e.kind, ExprKind::Cast(_) if !e.ty.is_prim() && !idle(e, &wanted));
        let mut tested: HashSet<String> = HashSet::new();
        // The containers that others can have too, and those that something is put into.
        let made = |e: &Expr| idle(e, &wanted) && matches!(&e.kind, ExprKind::Op(op, _) if made_empty(op));
        let (mut others, mut filled) = (HashSet::new(), HashSet::new());
        walk(&body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Expr(e) if put_into(e).is_some() => {
                let Some((Expr { kind: ExprKind::Local(n), .. }, what)) = put_into(e) else { return };
                if what.iter().filter(|a| what_acts(a, &wanted).is_some()).count() < 2 {
                    let ExprKind::Op(_, args) = &e.kind else { return };
                    given.insert(&raw const args[0]);
                    filled.insert(n.clone());
                }
            }
            // What a guard is given is there for all who take the lock.
            StmtKind::Let { init: Some(e), .. } if crate::guards::is_lock(e) => {}
            StmtKind::Let { name, init, .. } => {
                names.insert(name.clone());
                if !init.as_ref().is_some_and(made) {
                    others.insert(name.clone());
                }
                if init.as_ref().is_some_and(tests) {
                    tested.insert(name.clone());
                }
            }
            StmtKind::Expr(Expr {
                kind: ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. },
                ..
            }) => {
                if let ExprKind::Local(n) = &target.kind {
                    given.insert(&raw const **target);
                    if !made(value) {
                        others.insert(n.clone());
                    }
                    if tests(value) {
                        tested.insert(n.clone());
                    }
                    if idle(value, &wanted) {
                        walk_expr(
                            value,
                            &mut |e| _ = is_named(e, n) && given.insert(&raw const *e),
                            &mut |_| {},
                        );
                    }
                }
            }
            _ => {}
        });
        walk(
            &body,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind
                    && !given.contains(&std::ptr::from_ref(e))
                {
                    names.remove(n);
                }
            },
            &mut |_| {},
        );
        names.retain(|n| !tested.contains(n) && !(filled.contains(n) && others.contains(n)));
        // What is only named, and asked for nothing.
        drop_stmts(&mut body, &|s| match &s.kind {
            StmtKind::Expr(e) if matches!(e.kind, ExprKind::Binary { .. } | ExprKind::Field { .. }) => {
                Some(what_acts(e, &wanted).cloned())
            }
            StmtKind::Expr(e) => idle(e, &wanted).then_some(None),
            StmtKind::If { c, t, e } if t.is_empty() && e.is_empty() => Some(what_acts(c, &wanted).cloned()),
            _ => None,
        });
        if !names.is_empty() {
            let left = |e: &Expr| what_acts(e, &wanted).cloned();
            drop_stmts(&mut body, &|s| match &s.kind {
                StmtKind::Let { name, init, .. } if names.contains(name) => {
                    Some(init.as_ref().and_then(left))
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. },
                    ..
                }) if matches!(&target.kind, ExprKind::Local(n) if names.contains(n)) => Some(left(value)),
                StmtKind::Expr(e) => {
                    let (on, what) = put_into(e)?;
                    let gone = matches!(&on.kind, ExprKind::Local(n) if names.contains(n));
                    gone.then(|| what.iter().find_map(left))
                }
                _ => None,
            });
            drop_stmts(&mut body, &|s| match &s.kind {
                StmtKind::Each { over, body, .. } if body.is_empty() => idle(over, &wanted).then_some(None),
                StmtKind::If { c, t, e } if t.is_empty() && e.is_empty() => {
                    Some(what_acts(c, &wanted).cloned())
                }
                _ => None,
            });
            any = true;
        }
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    any
}

/// Takes away the loops over a list that is made empty, and that nothing but such loops names.
fn over_nothing(p: &mut Closed) -> bool {
    let any = std::cell::Cell::new(false);
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let (mut empty, mut named) = (HashSet::new(), HashMap::new());
        let mut loops = false;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind {
                    *named.entry(n.clone()).or_insert(0) += 1;
                }
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, init: Some(e), .. } if crate::infer::fresh_empty(e) => {
                    empty.insert(name.clone());
                }
                StmtKind::Each { .. } => loops = true,
                _ => {}
            },
        );
        if !loops {
            continue;
        }
        let mut walked: HashMap<String, usize> = HashMap::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Each { over: Expr { kind: ExprKind::Local(n), .. }, .. } = &s.kind {
                *walked.entry(n.clone()).or_default() += 1;
            }
        });
        empty.retain(|n| walked.get(n) == named.get(n));
        drop_stmts(body, &|s| match &s.kind {
            StmtKind::Each { over, .. }
                if crate::infer::fresh_empty(over)
                    || matches!(&over.kind, ExprKind::Local(n) if empty.contains(n)) =>
            {
                any.set(true);
                Some(None)
            }
            _ => None,
        });
    }
    any.get()
}

/// Takes away the calls of methods that do nothing.
fn quiet(p: &mut Closed) -> bool {
    let nothing = |m: &Method| {
        let body = m.body.as_deref();
        m.kind != MethodKind::Ctor
            && body.is_some_and(|b| b.iter().all(|s| matches!(s.kind, StmtKind::Return(None))))
    };
    let quiet: HashSet<MethodKey> =
        p.methods.iter().filter(|(_, m)| nothing(m)).map(|(k, _)| k.clone()).collect();
    if quiet.is_empty() {
        return false;
    }
    let (targets, wanted) = (Targets::new(p), wanted(p));
    let any = std::cell::Cell::new(false);
    let is_quiet = |e: &Expr| {
        let ExprKind::Call { recv, args, .. } = &e.kind else { return false };
        let to = targets.all(e);
        let is = !to.is_empty()
            && to.iter().all(|k| quiet.contains(k))
            && recv.iter().all(|r| idle(r, &wanted))
            && args.iter().all(|a| idle(a, &wanted));
        any.set(any.get() || is);
        is
    };
    for m in p.methods.values_mut() {
        let body = m.body.get_or_insert_default();
        drop_stmts(body, &|s| match &s.kind {
            StmtKind::Expr(e) => is_quiet(e).then_some(None),
            _ => None,
        });
        // What does nothing when it is closed is a local.
        each_stmt(body, &mut |s| {
            let StmtKind::Try { resources, body, catches, last } = &mut s.kind else { return };
            if resources.is_empty() || !resources.iter().all(|r| is_quiet(&r.close)) {
                return;
            }
            let made = std::mem::take(resources).into_iter().map(|r| Stmt {
                line: r.init.line,
                kind: StmtKind::Let { name: r.name, ty: r.ty, init: Some(r.init) },
            });
            body.splice(..0, made);
            if catches.is_empty() && last.is_empty() {
                s.kind = StmtKind::Block(std::mem::take(body));
            }
        });
    }
    any.get()
}

fn stores(p: &mut Closed) -> bool {
    let wanted = wanted(p);
    crate::stores::stores(p, &wanted)
}

// ---- results

/// Lets the methods whose result nobody takes give none.
fn results(p: &mut Closed) -> bool {
    let wanted = wanted(p);
    let targets = Targets::new(p);
    let mut alone: HashSet<ExprId> = HashSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Expr(e) = &s.kind {
                alone.insert(e.id);
            }
        });
    }
    let mut taken: HashSet<MethodKey> = HashSet::new();
    let mut called: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| {
        let to = targets.all(e);
        called.extend(to.iter().cloned());
        if !alone.contains(&e.id) {
            taken.extend(to.iter().cloned());
        }
    });
    let mut idle: HashSet<MethodKey> = HashSet::new();
    for g in groups(p, &targets) {
        let ok = g.iter().all(|k| {
            let m = &p.methods[k];
            m.kind != MethodKind::Ctor
                && m.ret != Type::Void
                && m.body.is_some()
                && called.contains(k)
                && !taken.contains(k)
                && !is_fixed(p, k)
        });
        if ok {
            idle.extend(g);
        }
    }
    if idle.is_empty() {
        return false;
    }
    for k in &idle {
        let m = p.methods.get_mut(k).expect("a key");
        m.ret = Type::Void;
        no_result(m.body.get_or_insert_default(), &wanted);
    }
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if targets.all(e).iter().any(|k| idle.contains(k)) {
                e.ty = Type::Void;
            }
        });
    }
    true
}

/// Leaves the values of the returns out.
fn no_result(body: &mut Vec<Stmt>, wanted: &Wanted) {
    let mut out = Vec::with_capacity(body.len());
    for mut s in std::mem::take(body) {
        if let StmtKind::Return(value) = &mut s.kind
            && let Some(value) = value.take()
            && let Some(e) = what_acts(&value, wanted)
        {
            out.push(Stmt { line: s.line, kind: StmtKind::Expr(e.clone()) });
        }
        match &mut s.kind {
            StmtKind::If { t, e, .. } => {
                no_result(t, wanted);
                no_result(e, wanted);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => no_result(body, wanted),
            StmtKind::Try { body, catches, last, .. } => {
                no_result(body, wanted);
                catches.iter_mut().for_each(|c| no_result(&mut c.body, wanted));
                no_result(last, wanted);
            }
            StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) => {
                arms.iter_mut().for_each(|a| no_result(&mut a.body, wanted));
            }
            _ => {}
        }
        out.push(s);
    }
    *body = out;
}

// ---- receivers

/// Lets the methods that never look at their object, or only for others of these, do without one.
fn receivers(p: &mut Closed) -> bool {
    let wanted = wanted(p);
    let targets = Targets::new(p);
    let mut asked: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| {
        if let ExprKind::Call { recv, .. } = &e.kind {
            let to = targets.all(e);
            if recv.as_ref().is_none_or(|r| !idle(r, &wanted)) || to.len() > 1 {
                asked.extend(to.iter().cloned());
            }
        }
    });
    // The methods that ask their object for nothing else than to run these.
    let mut runs: HashMap<MethodKey, HashSet<MethodKey>> = HashMap::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        if m.kind != MethodKind::Instance || asked.contains(k) || is_fixed(p, k) {
            continue;
        }
        let (mut uses, mut given) = (0, 0);
        let mut called = HashSet::new();
        walk(
            body,
            &mut |e| {
                uses += usize::from(matches!(e.kind, ExprKind::This));
                if let ExprKind::Call { recv: Some(r), .. } = &e.kind
                    && matches!(r.kind, ExprKind::This)
                {
                    given += 1;
                    called.extend(targets.of(e));
                }
            },
            &mut |_| {},
        );
        if uses == given {
            runs.insert(k.clone(), called);
        }
    }
    let mut free: HashSet<MethodKey> = runs.keys().cloned().collect();
    loop {
        let before = free.len();
        let still = free.clone();
        free.retain(|k| runs[k].iter().all(|to| still.contains(to)));
        if free.len() == before {
            break;
        }
    }
    if free.is_empty() {
        return false;
    }
    for k in &free {
        let m = p.methods.get_mut(k).expect("a key");
        m.kind = MethodKind::Static;
        // An order that was a class is called what the class was.
        if k.1 == "compare/2" {
            let class = &p.classes[&k.0].short;
            m.short = class.strip_suffix("Comparator").map_or(class.clone(), |of| format!("compare{of}"));
        }
    }
    let without = |e: &mut Expr| {
        let to = targets.all(e);
        if let [k] = &to[..]
            && free.contains(k)
            && let ExprKind::Call { class, on, recv, direct, .. } = &mut e.kind
        {
            (*class, *on, *recv, *direct) = (k.0.clone(), None, None, true);
        }
    };
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| without(e));
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut |e| without(e)));
    for k in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        k.args.iter_mut().for_each(|e| rewrite(e, &mut |e| without(e)));
    }
    true
}
