//! An object that threads wait for, `while (count == 0) wait();`: all that changes in it is behind one
//! lock, `state: Mutex<BufferState>`, and beside that is a `Condvar` for those who wait for something
//! in it. Its methods hold the lock where the program says that no other thread comes between.

use crate::dissolve::{Numbers, Targets};
use crate::guards::{MARK, first_value, is_mark};
use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};

/// Waits until another thread says that something in the object has changed, or for so long.
pub const WAIT: &str = "monitor.wait";
/// Waits with the lock of what the first operand is, at the `Condvar` that is the second one.
pub const WAITED: &str = "guard.wait";
/// What those wait at.
const CONDVAR: &str = "Condvar";

/// Whether an object can have changed in every way after the operation.
pub fn lets_others(op: &str) -> bool {
    op == WAIT || op == WAITED
}

/// Whether the statements wait with the lock that the local stands for.
pub fn waits_with(body: &[Stmt], local: &str) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            if let ExprKind::Op(name, args) = &e.kind {
                found |= name == WAITED && matches!(&args[0].kind, ExprKind::Local(n) if n == local);
            }
        },
        &mut |_| {},
    );
    found
}

/// The program with such locks, or `None` where nothing waits or it cannot be done.
/// The methods of what threads share that others call: each takes the lock for its caller, so none of
/// them is written out where it is called.
pub fn entrances(p: &Closed, targets: &Targets) -> HashSet<MethodKey> {
    let mut threads = false;
    let mut classes: HashSet<&String> = HashSet::new();
    for (k, m) in &p.methods {
        let own = |e: &Expr| matches!(&e.kind, ExprKind::Op(name, _) if name.starts_with("monitor.") || name == MARK);
        let see = &mut |e: &Expr| {
            threads |=
                matches!(&e.kind, ExprKind::Op(name, _) if name == "task.spawn" || name.starts_with("pool."));
            if m.kind == MethodKind::Instance && own(e) {
                classes.insert(&k.0);
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), see, &mut |_| {});
    }
    let mut found = HashSet::new();
    if !threads || classes.is_empty() {
        return found;
    }
    for (k, m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if matches!(e.kind, ExprKind::Call { .. }) {
                    found.extend(targets.of(e).into_iter().filter(|c| c.0 != k.0 && classes.contains(&c.0)));
                }
            },
            &mut |_| {},
        );
    }
    // A class without fields only has names for what others do.
    found.retain(|k| p.methods[k].kind == MethodKind::Instance && !p.classes[&k.0].fields.is_empty());
    found
}

/// Whether the statements wait for an object, or tell those that do: the business of its class.
pub fn asks_monitor(body: &[Stmt]) -> bool {
    let mut asks = false;
    walk(
        body,
        &mut |e| asks |= matches!(&e.kind, ExprKind::Op(name, _) if name.starts_with("monitor.")),
        &mut |_| {},
    );
    asks
}

pub fn improve(p: &Closed, _: &Facts) -> Option<Closed> {
    let mut waits = false;
    crate::dissolve::each_expr(p, &mut |e| waits |= matches!(&e.kind, ExprKind::Op(n, _) if n == WAIT));
    if !waits {
        return None;
    }
    let mut out = p.clone();
    without_hands(&mut out);
    let mut found: BTreeMap<String, Monitors> = BTreeMap::new();
    let mut known = true;
    for (k, m) in &out.methods {
        let mut look = |e: &Expr| {
            let ExprKind::Op(name, args) = &e.kind else { return };
            if !name.starts_with("monitor.") {
                return;
            }
            let at = match &args[0].kind {
                ExprKind::This => (k.0.clone(), None),
                ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
                    (out.declaring(class, name).unwrap_or(class).to_string(), Some(name.clone()))
                }
                _ => return known = false,
            };
            let of = found.entry(at.0).or_default();
            if name == WAIT { &mut of.waits } else { &mut of.told }.insert(at.1);
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    if !known {
        crate::explained("no conditions: something waits for an object from outside of its class");
        return None;
    }
    let mut numbers = Numbers::take(&mut out);
    for (class, monitors) in &found {
        let done = if monitors.waits.is_empty() {
            let ours = out.methods.iter_mut().filter(|(k, _)| k.0 == *class);
            ours.filter_map(|(_, m)| m.body.as_mut()).for_each(untold);
            Ok(())
        } else {
            Split::find(&out, class, monitors).map(|s| s.done(&mut out, &mut numbers))
        };
        if let Err(why) = done {
            crate::explained(&format!("no conditions in {class}: {why}"));
            return None;
        }
    }
    numbers.give_back(&mut out);
    out.settle();
    Some(out)
}

/// The fields of a class that its methods wait at, or the object itself, and those that they tell others at.
#[derive(Default)]
struct Monitors {
    waits: BTreeSet<Option<String>>,
    told: BTreeSet<Option<String>>,
}

fn is_this(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::This)
}

/// Writes what a method does that only waits, or tells others, or makes an object to wait at, in place
/// of the calls of it: `notEmpty.await()` is one.
fn without_hands(p: &mut Closed) {
    let mut hands: HashMap<MethodKey, Expr> = HashMap::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Instance) {
        let Some([Stmt { kind: StmtKind::Expr(e) | StmtKind::Return(Some(e)), .. }]) = m.body.as_deref()
        else {
            continue;
        };
        let given = |a: &Expr| matches!(&a.kind, ExprKind::Local(n) if m.params.iter().any(|q| q.name == *n));
        let is = match &e.kind {
            ExprKind::Op(name, args) => {
                name.starts_with("monitor.") && is_this(&args[0]) && args[1..].iter().all(given)
            }
            ExprKind::New { args, .. } => args.is_empty() && m.params.is_empty(),
            _ => false,
        };
        if is {
            hands.insert(k.clone(), e.clone());
        }
    }
    let kept: HashMap<MethodKey, Vec<Param>> =
        hands.keys().map(|k| (k.clone(), p.methods[k].params.clone())).collect();
    let mut calls: HashMap<ExprId, MethodKey> = HashMap::new();
    crate::dissolve::each_expr(p, &mut |e| {
        if let ExprKind::Call { class, method, .. } = &e.kind {
            let mut all = p.targets(class, method);
            all.dedup_by(|a, b| a.1 == b.1);
            if let [(_, of)] = &all[..]
                && hands.contains_key(&(of.clone(), method.clone()))
            {
                calls.insert(e.id, (of.clone(), method.clone()));
            }
        }
    });
    let mut next = p.exprs;
    for m in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(m, &mut |e| {
            let Some(k) = calls.get(&e.id) else { return };
            let ExprKind::Call { recv, args, .. } = &e.kind else { return };
            let mut does = hands[k].clone();
            let (recv, args) = (recv.as_deref().cloned(), args.clone());
            rewrite(&mut does, &mut |x| {
                next += 1;
                match &x.kind {
                    ExprKind::This => *x = recv.clone().unwrap_or(x.clone()),
                    ExprKind::Local(n) => {
                        if let Some(i) = kept[k].iter().position(|q| q.name == *n) {
                            *x = args[i].clone();
                        }
                    }
                    _ => (x.id, x.line) = (next, e.line),
                }
            });
            *e = does;
        });
    }
    p.exprs = next;
}

/// Nobody waits: nobody has to be told.
fn untold(body: &mut Vec<Stmt>) {
    body.retain(|s| {
        !matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Op(name, _), .. })
            if name.starts_with("monitor.notify"))
    });
    body.iter_mut().for_each(|s| own_bodies(s, &mut untold));
}

/// How the fields of a class part into those that change and the others.
struct Split {
    class: String,
    /// What is behind the lock.
    state: BTreeSet<String>,
    /// The field that all of it is in, and the class of that, unless there is only one.
    whole: Option<(String, String)>,
    /// The `Condvar`s: the field, or for the object itself a new one.
    at: BTreeMap<Option<String>, String>,
    /// The methods that others call which hold the lock: they belong to what is behind it.
    within: BTreeSet<String>,
}

/// Calls `f` on each list of statements of the body for which the lock is held.
fn held<'a>(body: &'a [Stmt], f: &mut dyn FnMut(&'a [Stmt])) {
    if body.first().is_some_and(is_mark) {
        return f(body);
    }
    let mut go = |s: &'a Stmt| {
        if let StmtKind::Block(steps) = &s.kind
            && steps.first().is_some_and(is_mark)
        {
            f(steps);
        }
    };
    walk(body, &mut |_| {}, &mut |s| go(s));
}

/// What the statements call on the object that they belong to.
fn on_itself(p: &Closed, class: &str, body: &[Stmt]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Call { class: c, method, recv, .. } = &e.kind
                && (c == class || p.extends(class, c))
                && recv.as_deref().is_none_or(is_this)
                && p.methods
                    .get(&(class.to_string(), method.clone()))
                    .is_some_and(|m| m.kind == MethodKind::Instance)
            {
                out.insert(method.clone());
            }
        },
        &mut |_| {},
    );
    out
}

impl Split {
    fn find(p: &Closed, class: &str, monitors: &Monitors) -> Result<Split, &'static str> {
        let c = &p.classes[class];
        let above = c.supers.iter().filter_map(|s| match s {
            Type::Class(n, _) => p.classes.get(n),
            _ => None,
        });
        if above.into_iter().any(|s| s.kind != ClassKind::Interface)
            || p.classes.keys().any(|o| o != class && p.extends(o, class))
        {
            return Err("it is one of a family");
        }
        let body = |k: &str| {
            let m = p.methods.get(&(class.to_string(), k.to_string()));
            m.and_then(|m| m.body.as_deref()).unwrap_or_default()
        };
        let calls = |(of, _): &MethodKey, m: &Method| {
            of == class
                && m.kind == MethodKind::Ctor
                && !on_itself(p, class, m.body.as_deref().unwrap_or_default()).is_empty()
        };
        if p.methods.iter().any(|(k, m)| calls(k, m)) {
            return Err("its constructor calls its methods");
        }
        // What the methods call while they hold the lock.
        let mut within = BTreeSet::new();
        let mut open: Vec<String> = Vec::new();
        for ((of, _), m) in &p.methods {
            if of == class && m.kind != MethodKind::Ctor {
                let steps = m.body.as_deref().unwrap_or_default();
                held(steps, &mut |steps| open.extend(on_itself(p, class, steps)));
            }
        }
        while let Some(m) = open.pop() {
            if within.insert(m.clone()) {
                open.extend(on_itself(p, class, body(&m)));
            }
        }
        let mut waits = false;
        for m in &within {
            walk(
                body(m),
                &mut |e| waits |= matches!(&e.kind, ExprKind::Op(n, _) if n.starts_with("monitor.")),
                &mut |_| {},
            );
        }
        if waits {
            return Err("a method that waits is called with the lock held");
        }
        let monitor = |name: &String| {
            let at = Some(name.clone());
            monitors.waits.contains(&at) || monitors.told.contains(&at)
        };
        // How often each field is asked for, given a value, and that after the object is made.
        let mut uses: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
        let mut inner = BTreeSet::new();
        for ((of, name), m) in &p.methods {
            let made = of == class && m.kind == MethodKind::Ctor;
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| match &e.kind {
                    ExprKind::Field { class: c, name: x, .. } if p.declaring(c, x) == Some(class) => {
                        uses.entry(x).or_default().0 += 1;
                        if of == class && within.contains(name) {
                            inner.insert(x.clone());
                        }
                    }
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        if let ExprKind::Field { class: c, name: x, .. } = &target.kind
                            && p.declaring(c, x) == Some(class)
                        {
                            let times = uses.entry(x).or_default();
                            times.1 += usize::from(matches!(e.kind, ExprKind::Assign { .. }));
                            times.2 += usize::from(!made);
                        }
                    }
                    _ => {}
                },
                &mut |_| {},
            );
        }
        let mut state = BTreeSet::new();
        for x in c.fields.iter().filter(|x| !x.is_static && !monitor(&x.name)) {
            let (all, given, later) = uses.get(x.name.as_str()).copied().unwrap_or_default();
            let fixed = x.ty.is_prim() || matches!(x.ty, Type::Str | Type::Fn(..) | Type::Boxed(_));
            // Nothing reads a field that is only given values.
            if all > given && (!fixed || later > 0 || inner.contains(&x.name)) {
                state.insert(x.name.clone());
            }
        }
        if state.is_empty() {
            return Err("nothing in it changes");
        }
        let taken = |n: &str| c.fields.iter().any(|x| x.name == n);
        let free = |n: &str| if taken(n) { format!("{n}Now") } else { n.to_string() };
        let whole = (state.len() > 1 || !within.is_empty()).then(|| {
            let mut name = format!("{}State", c.short);
            while p.classes.values().any(|c| c.name == name || c.short == name) {
                name.push('s');
            }
            (free("state"), name)
        });
        let at = monitors
            .waits
            .iter()
            .map(|m| (m.clone(), m.clone().unwrap_or_else(|| free("changed"))))
            .collect();
        Ok(Split { class: class.to_string(), state, whole, at, within })
    }

    /// What is behind the lock, of the object `of`.
    fn place(&self, of: Expr, name: &str, ty: &Type, numbers: &mut Numbers) -> Expr {
        let line = of.line;
        let (name, ty) = match &self.whole {
            Some((field, class)) => (field.clone(), Type::Class(class.clone(), Vec::new())),
            None => (name.to_string(), ty.clone()),
        };
        let kind = ExprKind::Field { obj: of.into(), class: self.class.clone(), name };
        Expr { id: numbers.id(), ty, line, kind }
    }

    fn done(self, p: &mut Closed, numbers: &mut Numbers) {
        let fields = p.classes[&self.class].fields.clone();
        self.with_values(p, numbers);
        let ty = |name: &str| fields.iter().find(|x| x.name == name).map_or(Type::Void, |x| x.ty.clone());
        let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
        for k in keys {
            let ours = k.0 == self.class;
            let ctor = ours && p.methods[&k].kind == MethodKind::Ctor;
            let mut m = p.methods.remove(&k).expect("one of its keys");
            let Some(mut body) = m.body.take() else {
                p.methods.insert(k, m);
                continue;
            };
            if ctor {
                self.made(&fields, &mut body, numbers);
            } else if ours && self.within.contains(&k.1) {
                self.moved(p, &k, &m, body);
                body = self.handed_on(&k.1, &m, numbers);
            } else {
                if ours {
                    self.calls(p, &mut body, numbers);
                }
                self.places(p, ours, &ty, &mut body, numbers);
            }
            m.body = Some(body);
            p.methods.insert(k, m);
        }
        self.without_unused(p);
        self.classes(p, &fields, numbers);
        let field = self
            .whole
            .as_ref()
            .map_or_else(|| self.state.first().cloned().unwrap_or_default(), |w| w.0.clone());
        p.waits.insert((self.class.clone(), field));
    }

    /// Says of all places where the fields are now, and what waiting is.
    fn places(
        &self,
        p: &Closed,
        ours: bool,
        ty: &dyn Fn(&str) -> Type,
        body: &mut Vec<Stmt>,
        numbers: &mut Numbers,
    ) {
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Field { obj, class, name } = &mut e.kind
                && self.state.contains(name)
                && p.declaring(class, name) == Some(&self.class)
                && let Some((_, inner)) = &self.whole
            {
                *class = inner.clone();
                let nothing = Expr { id: 0, ty: Type::Void, line: e.line, kind: ExprKind::Null };
                let of = std::mem::replace(&mut **obj, nothing);
                **obj = self.place(of, "", &Type::Void, numbers);
                return;
            }
            let ExprKind::Op(name, args) = &mut e.kind else { return };
            if !ours || !name.starts_with("monitor.") {
                return;
            }
            let (of, at) = match &args[0].kind {
                ExprKind::This => (args[0].clone(), None),
                ExprKind::Field { obj, name, .. } => ((**obj).clone(), Some(name.clone())),
                _ => return,
            };
            let Some(field) = self.at.get(&at) else { return };
            let of = Expr { ty: Type::Class(self.class.clone(), Vec::new()), ..of };
            let condvar = self.condvar(of.clone(), field, numbers);
            if name == WAIT {
                let first = self.state.first().cloned().unwrap_or_default();
                let state = self.place(of, &first, &ty(&first), numbers);
                *name = WAITED.to_string();
                args.splice(..1, [state, condvar]);
            } else {
                *name = name.replacen("monitor.", "condvar.", 1);
                args[0] = condvar;
            }
        });
        // Nobody waits at the others.
        if ours {
            untold(body);
        }
    }

    fn condvar(&self, of: Expr, field: &str, numbers: &mut Numbers) -> Expr {
        let line = of.line;
        let kind = ExprKind::Field { obj: of.into(), class: self.class.clone(), name: field.to_string() };
        Expr { id: numbers.id(), ty: Type::Lib(CONDVAR.into()), line, kind }
    }

    /// What holds the lock calls the methods of what is behind it.
    fn calls(&self, p: &Closed, body: &mut Vec<Stmt>, numbers: &mut Numbers) {
        let Some((_, inner)) = &self.whole else { return };
        let mut change = |steps: &mut Vec<Stmt>| {
            rewrite_stmts(steps, &mut |e| {
                let line = e.line;
                if let ExprKind::Call { class, method, recv, on, .. } = &mut e.kind
                    && self.within.contains(method)
                    && (*class == self.class || p.extends(&self.class, class))
                    && recv.as_deref().is_none_or(is_this)
                {
                    let own = Type::Class(self.class.clone(), Vec::new());
                    let this = Expr { id: numbers.id(), ty: own, line, kind: ExprKind::This };
                    (*class, *on) = (inner.clone(), None);
                    *recv = Some(self.place(this, "", &Type::Void, numbers).into());
                }
            });
        };
        if body.first().is_some_and(is_mark) {
            return change(body);
        }
        fn go(body: &mut [Stmt], change: &mut dyn FnMut(&mut Vec<Stmt>)) {
            for s in body {
                if let StmtKind::Block(steps) = &mut s.kind
                    && steps.first().is_some_and(is_mark)
                {
                    change(steps);
                } else {
                    own_bodies(s, &mut |b| go(b, change));
                }
            }
        }
        go(body, &mut change);
    }

    /// The method, for the class of what is behind the lock.
    fn moved(&self, p: &mut Closed, k: &MethodKey, m: &Method, mut body: Vec<Stmt>) {
        let Some((_, inner)) = &self.whole else { return };
        body.retain(|s| !is_mark(s));
        rewrite_stmts(&mut body, &mut |e| match &mut e.kind {
            ExprKind::This => e.ty = Type::Class(inner.clone(), Vec::new()),
            ExprKind::Field { class, name, .. }
                if self.state.contains(name) && p.declaring(class, name) == Some(&self.class) =>
            {
                *class = inner.clone();
            }
            ExprKind::Call { class, method, recv, on, .. }
                if self.within.contains(method)
                    && (*class == self.class || p.extends(&self.class, class))
                    && recv.as_deref().is_none_or(|r| matches!(r.kind, ExprKind::This)) =>
            {
                (*class, *on) = (inner.clone(), None);
            }
            _ => {}
        });
        let k = (inner.clone(), k.1.clone());
        p.declared.insert(k.clone());
        p.methods.insert(k, Method { body: Some(body), ..m.clone() });
    }

    /// `return this.state.size();`
    fn handed_on(&self, key: &str, m: &Method, numbers: &mut Numbers) -> Vec<Stmt> {
        let Some((_, inner)) = &self.whole else { return Vec::new() };
        let line = m.line;
        let own = Type::Class(self.class.clone(), Vec::new());
        let this = Expr { id: numbers.id(), ty: own, line, kind: ExprKind::This };
        let state = self.place(this, "", &Type::Void, numbers);
        let args = m.params.iter().map(|q| {
            let kind = ExprKind::Local(q.name.clone());
            Expr { id: numbers.id(), ty: q.ty.clone(), line, kind }
        });
        let args = args.collect();
        let kind = ExprKind::Call {
            class: inner.clone(),
            on: None,
            method: key.to_string(),
            recv: Some(state.into()),
            args,
            direct: false,
            targs: Vec::new(),
        };
        let call = Expr { id: numbers.id(), ty: m.ret.clone(), line, kind };
        let kind = if m.ret == Type::Void { StmtKind::Expr(call) } else { StmtKind::Return(Some(call)) };
        vec![Stmt { line, kind }]
    }

    /// Leaves out what only those called that are methods of what is behind the lock now.
    fn without_unused(&self, p: &mut Closed) {
        let mut called: BTreeSet<String> = BTreeSet::new();
        crate::dissolve::each_expr(p, &mut |e| {
            if let ExprKind::Call { class, method, .. } = &e.kind
                && self.within.contains(method)
                && (*class == self.class || p.extends(&self.class, class))
            {
                called.insert(method.clone());
            }
        });
        for m in self.within.iter().filter(|m| !called.contains(*m)) {
            let k = (self.class.clone(), m.clone());
            p.methods.remove(&k);
            p.declared.remove(&k);
        }
    }

    /// What each `new` hands to a constructor alike is worked out there: an empty list, or 0.
    fn with_values(&self, p: &mut Closed, numbers: &mut Numbers) {
        let ctors = p.methods.iter().filter(|(k, m)| k.0 == self.class && m.kind == MethodKind::Ctor);
        let ctors: Vec<String> = ctors.map(|(k, _)| k.1.clone()).collect();
        for ctor in ctors {
            let is_it = |e: &Expr| {
                matches!(&e.ty, Type::Class(c, _) if *c == self.class)
                    && matches!(&e.kind, ExprKind::New { ctor: c, .. } if *c == ctor)
            };
            let mut given: Vec<Vec<Expr>> = Vec::new();
            crate::dissolve::each_expr(p, &mut |e| {
                if let (true, ExprKind::New { args, .. }) = (is_it(e), &e.kind) {
                    given.push(args.clone());
                }
            });
            let mut others = false;
            for m in p.methods.values() {
                walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
                    others |= matches!(&s.kind, StmtKind::Construct { on: Type::Class(c, _), .. } if *c == self.class);
                });
            }
            let key = (self.class.clone(), ctor.clone());
            let Some(first) = given.first().cloned().filter(|_| !others) else { continue };
            let m = &p.methods[&key];
            let body = m.body.as_deref().unwrap_or_default();
            let times = |n: &str| {
                let mut times = 0;
                walk(
                    body,
                    &mut |e| times += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == n)),
                    &mut |_| {},
                );
                times
            };
            let same = |i: usize| {
                plain_text(&first[i]).filter(|a| given.iter().all(|g| plain_text(&g[i]).as_ref() == Some(a)))
            };
            let gone: Vec<usize> = (0..first.len())
                .filter(|i| {
                    same(*i).is_some()
                        && times(&m.params[*i].name) < 2
                        && !crate::specialize::assigns(body, &m.params[*i].name)
                })
                .collect();
            let m = p.methods.get_mut(&key).expect("looked up above");
            for i in gone.iter().rev() {
                let name = m.params.remove(*i).name;
                rewrite_stmts(m.body.as_mut().unwrap_or(&mut Vec::new()), &mut |e| {
                    if matches!(&e.kind, ExprKind::Local(x) if *x == name) {
                        *e = first[*i].clone();
                        e.id = numbers.id();
                    }
                });
            }
            let mut without = |e: &mut Expr| {
                if is_it(e)
                    && let ExprKind::New { args, .. } = &mut e.kind
                {
                    gone.iter().rev().for_each(|i| _ = args.remove(*i));
                }
            };
            p.methods
                .values_mut()
                .filter_map(|m| m.body.as_mut())
                .for_each(|b| rewrite_stmts(b, &mut without));
            p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut without));
        }
    }

    /// A constructor gives the fields their values together.
    fn made(&self, fields: &[Field], body: &mut Vec<Stmt>, numbers: &mut Numbers) {
        let line = body.first().map_or(0, |s| s.line);
        let own = Type::Class(self.class.clone(), Vec::new());
        // Another constructor does it.
        let other = |s: &Stmt| matches!(&s.kind, StmtKind::Construct { on: Type::Class(c, _), .. } if *c == self.class);
        if body.iter().any(other) {
            return;
        }
        let this =
            |numbers: &mut Numbers| Expr { id: numbers.id(), ty: own.clone(), line, kind: ExprKind::This };
        let is_field = |e: &Expr, names: &dyn Fn(&str) -> bool| match &e.kind {
            ExprKind::Field { obj, name, .. } if is_this(obj) && names(name) => Some(name.clone()),
            _ => None,
        };
        // Whatever stood for what others wait at.
        body.retain(|s| {
            let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &s.kind else {
                return true;
            };
            is_field(target, &|n| self.at.contains_key(&Some(n.to_string()))).is_none()
        });
        let mut last = Vec::new();
        if let Some((_, inner)) = &self.whole {
            let mut args = Vec::new();
            let mut first = Vec::new();
            for x in fields.iter().filter(|x| self.state.contains(&x.name)) {
                let name = numbers.name(&x.name);
                let gives = |s: &Stmt| match &s.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) => {
                        is_field(target, &|n| n == x.name).is_some()
                    }
                    _ => false,
                };
                let mut times = 0;
                walk(
                    body,
                    &mut |e| times += usize::from(is_field(e, &|n| n == x.name).is_some()),
                    &mut |_| {},
                );
                let at = body.iter().position(gives);
                let mut before = 0;
                for s in &body[..at.unwrap_or(0)] {
                    walk_stmt(
                        s,
                        &mut |e| before += usize::from(is_field(e, &|n| n == x.name).is_some()),
                        &mut |_| {},
                    );
                }
                let local = |numbers: &mut Numbers| Expr {
                    id: numbers.id(),
                    ty: x.ty.clone(),
                    line,
                    kind: ExprKind::Local(name.clone()),
                };
                if times == 0 {
                    args.push(default(&x.ty, line, numbers));
                    continue;
                }
                match at.filter(|_| before == 0) {
                    // Nothing changes it before the others are there.
                    Some(at)
                        if times == 1
                            && let Some(value) = kept_until(&body[at], &body[at + 1..]) =>
                    {
                        args.push(value);
                        body.remove(at);
                        continue;
                    }
                    Some(at) => {
                        let s = &mut body[at];
                        let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &s.kind
                        else {
                            unreachable!("looked for above")
                        };
                        let init = Some((**value).clone());
                        s.kind = StmtKind::Let { name: name.clone(), ty: x.ty.clone(), init };
                    }
                    None => {
                        let init = Some(default(&x.ty, line, numbers));
                        let kind = StmtKind::Let { name: name.clone(), ty: x.ty.clone(), init };
                        first.push(Stmt { line, kind });
                    }
                }
                rewrite_stmts(body, &mut |e| {
                    if is_field(e, &|n| n == x.name).is_some() {
                        e.kind = ExprKind::Local(name.clone());
                    }
                });
                args.push(local(numbers));
            }
            body.splice(..0, first);
            let ty = Type::Class(inner.clone(), Vec::new());
            let kind = ExprKind::New { ctor: format!("<init>/{}", args.len()), args };
            let new = Expr { id: numbers.id(), ty: ty.clone(), line, kind };
            last.push((self.place(this(numbers), "", &ty, numbers), new));
        }
        for field in self.at.values() {
            let kind = ExprKind::Op("condvar.new".into(), Vec::new());
            let new = Expr { id: numbers.id(), ty: Type::Lib(CONDVAR.into()), line, kind };
            last.push((self.condvar(this(numbers), field, numbers), new));
        }
        for (target, value) in last {
            let ty = target.ty.clone();
            let kind = ExprKind::Assign { target: target.into(), value: value.into() };
            let kind = StmtKind::Expr(Expr { id: numbers.id(), ty, line, kind });
            body.push(Stmt { line, kind });
        }
    }

    /// The class without what is behind the lock, and that of what is.
    fn classes(&self, p: &mut Closed, fields: &[Field], numbers: &mut Numbers) {
        let class = p.classes.get_mut(&self.class).expect("one of the program's");
        let condvar = Type::Lib(CONDVAR.into());
        for (of, field) in &self.at {
            match of {
                Some(name) => {
                    class.fields.iter_mut().filter(|x| x.name == *name).for_each(|x| x.ty = condvar.clone());
                }
                None => class.fields.push(own_field(field, condvar.clone())),
            }
        }
        let Some((field, name)) = &self.whole else { return };
        let ty = Type::Class(name.clone(), Vec::new());
        class.fields.retain(|x| !self.state.contains(&x.name));
        class.fields.insert(0, own_field(field, ty.clone()));
        let (file, source, place) = (class.file.clone(), class.source.clone(), class.place);
        let state: Vec<Field> = fields.iter().filter(|x| self.state.contains(&x.name)).cloned().collect();
        let line = 0;
        let params: Vec<Param> =
            state.iter().map(|x| Param { name: x.name.clone(), ty: x.ty.clone() }).collect();
        let body = params.iter().map(|q| {
            let this = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::This };
            let target = ExprKind::Field { obj: this.into(), class: name.clone(), name: q.name.clone() };
            let target = Expr { id: numbers.id(), ty: q.ty.clone(), line, kind: target };
            let value =
                Expr { id: numbers.id(), ty: q.ty.clone(), line, kind: ExprKind::Local(q.name.clone()) };
            let kind = ExprKind::Assign { target: target.into(), value: value.into() };
            Stmt { line, kind: StmtKind::Expr(Expr { id: numbers.id(), ty: q.ty.clone(), line, kind }) }
        });
        let body = Some(body.collect());
        let key = format!("<init>/{}", params.len());
        let ctor = Method {
            name: key.clone(),
            short: "<init>".into(),
            kind: MethodKind::Ctor,
            params,
            ret: ty,
            body,
            tparams: Vec::new(),
            tests: Vec::new(),
            line,
        };
        p.methods.insert((name.clone(), key.clone()), ctor);
        p.declared.insert((name.clone(), key));
        let class = Class {
            name: name.clone(),
            short: name.clone(),
            kind: ClassKind::Class,
            params: Vec::new(),
            is_abstract: false,
            absent: false,
            supers: Vec::new(),
            fields: state,
            methods: Vec::new(),
            constants: Vec::new(),
            file,
            source,
            place,
        };
        p.classes.insert(name.clone(), class);
        p.kinds.insert(name.clone(), (name.clone(), Vec::new()));
        p.created.insert(name.clone());
    }
}

/// The text of a value that is the same wherever it is worked out: a number, an empty list.
fn plain_text(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_) => Some(format!("{:?}", e.kind)),
        ExprKind::Enum { class, name } => Some(format!("{class}::{name}")),
        ExprKind::Op(name, args) if args.is_empty() && name.contains(".new") => Some(name.clone()),
        ExprKind::New { args, .. } if args.is_empty() => Some(format!("{:?}", e.ty)),
        ExprKind::NewArray(sizes) => {
            let sizes: Option<Vec<String>> = sizes.iter().map(plain_text).collect();
            sizes.map(|s| format!("{:?} {}", e.ty, s.join(" ")))
        }
        _ => None,
    }
}

/// What the statement gives a field, if that is the same after the others that follow.
fn kept_until(s: &Stmt, rest: &[Stmt]) -> Option<Expr> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &s.kind else { return None };
    let is = match &value.kind {
        ExprKind::Local(n) => !crate::specialize::assigns(rest, n),
        _ => plain_text(value).is_some(),
    };
    is.then(|| (**value).clone())
}

fn own_field(name: &str, ty: Type) -> Field {
    Field { name: name.to_string(), ty, is_static: false, is_final: true, at: 0, init: None }
}

/// What a field has before it is given anything.
fn default(ty: &Type, line: u32, numbers: &mut Numbers) -> Expr {
    Expr { id: numbers.id(), ty: ty.clone(), line, kind: first_value(ty) }
}
