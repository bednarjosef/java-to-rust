//! What several threads of a scope share and change is in a `Mutex`. The program says which of its
//! blocks go together, by the words of its own language for that: there the lock is held for the whole
//! block. Everywhere else it is held for a statement, which is a way for the threads to take turns as
//! good as any other: nothing waits for another thread while it holds a lock.
//!
//! What is behind a lock is found by its node: all that it flows into holds the same `Mutex`, so that
//! a value is put behind the lock where it is made, and the lock is taken where something looks at it.

use crate::again::free_after;
use crate::generate::same_place;
use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, Static};
use crate::threads::SCOPE;
use crate::touches;
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};

/// Puts a value behind a lock.
pub const NEW: &str = "guard.new";
/// The value behind a lock, which is held for the statement, or as long as a local stands for it.
pub const LOCK: &str = "guard.lock";

/// The number behind a lock, which is held only to read it.
pub const READ: &str = "guard.read";

/// Takes the value out from behind its lock, once nobody else has it.
pub const OPEN: &str = "guard.open";

/// Says that a block is one for all threads that lock the same object.
pub const MARK: &str = "lock.known";

pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut roots = HashSet::new();
    // What somebody waits for is behind a lock in any case.
    let mut fields: HashSet<Field> = p.waits.iter().cloned().collect();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        let mut names = None;
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Labeled { label, body: steps } = &s.kind
                && label == SCOPE
            {
                let written = Written::find(p, f, steps);
                let names = names.get_or_insert_with(|| Names::find(body));
                for root in shared(p, f, k, names, steps, &written) {
                    match parts_of_circle(p, f, root, &written) {
                        Some(parts) => fields.extend(parts),
                        None => _ = roots.insert(root),
                    }
                }
                fields.extend(shared_fields(p, f, steps, &written));
            }
        });
    }
    let at = |s: &Static| f.root(f.statics[&(s.class.clone(), s.name.clone())].node);
    let node = |k: &Field| f.fields.get(k).or(f.statics.get(k)).map(|t| f.root(t.node));
    fields.retain(|k| node(k).is_some_and(|n| !roots.contains(&n)));
    if roots.is_empty() && fields.is_empty() || p.statics.iter().any(|s| roots.contains(&at(s))) {
        return None;
    }
    let mut out = p.clone();
    let mut behind = Behind {
        p,
        f,
        roots: &roots,
        fields: &fields,
        ctor: false,
        method: MethodKey::default(),
        next: p.exprs,
        failed: None,
    };
    for (k, m) in &mut out.methods {
        behind.method = k.clone();
        behind.ctor = m.kind == MethodKind::Ctor;
        for q in &mut m.params {
            q.ty = behind.local(&q.name, &q.ty);
        }
        if let Some(t) = f.returns.get(k) {
            m.ret = behind.ty(&m.ret, *t);
        }
        behind.list(m.body.as_mut().unwrap_or(&mut Vec::new()));
    }
    behind.with_defaults(&mut out);
    for (class, c) in &mut out.classes {
        for x in &mut c.fields {
            if let Some(t) = f.fields.get(&(class.clone(), x.name.clone())) {
                x.ty = behind.ty(&x.ty, *t);
            }
            if fields.contains(&(class.clone(), x.name.clone())) {
                x.ty = Type::Guarded(x.ty.clone().into());
            }
        }
    }
    for s in &mut out.statics {
        let alone = fields.contains(&(s.class.clone(), s.name.clone()));
        if alone {
            s.ty = Type::Guarded(s.ty.clone().into());
        }
        if let Some(e) = &mut s.init {
            behind.expr(e, Want::Same);
            if alone {
                behind.wrap(e, NEW, s.ty.clone());
            }
        }
    }
    if let Some(why) = behind.failed {
        crate::explained(&format!("no locks: {why}"));
        return None;
    }
    let mut locks = Locks {
        f,
        fields: fields.iter().cloned().collect(),
        takes: HashMap::new(),
        first: Vec::new(),
        waiting: HashSet::new(),
        after: BTreeMap::new(),
        names: BTreeSet::new(),
        next: behind.next,
        failed: None,
    };
    locks.find(&out);
    let keys: Vec<MethodKey> = out.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = out.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        locks.method(&out, &mut body);
        out.methods.get_mut(&k).expect("one of the program's").body = Some(body);
    }
    out.exprs = locks.next;
    let round = locks.goes_round().then_some("threads could wait for one another's");
    let failed = locks.failed.or(round);
    if let Some(why) = failed {
        crate::explained(&format!("no locks: {why}"));
    }
    failed.is_none().then_some(out)
}

/// A field or a static, by the class that declares it and its name.
type Field = (String, String);

/// Whether values of the type can change where others see it.
fn changes(ty: &Type) -> bool {
    match ty {
        Type::Str | Type::Void | Type::Null | Type::Lib(_) | Type::Boxed(_) | Type::Fn(..) => false,
        Type::Opt(_) | Type::Entry(..) | Type::Tuple(_) => ty.parts().iter().any(changes),
        t => !t.is_prim(),
    }
}

/// The nodes of the locals from around the scope that several of its threads have, or one and the
/// scope itself, and in which something changes meanwhile.
fn shared(
    p: &Closed,
    f: &Facts,
    method: &MethodKey,
    names: &Names,
    steps: &[Stmt],
    written: &Written,
) -> BTreeSet<u32> {
    let mut inside: HashSet<&str> = HashSet::new();
    walk(steps, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
            inside.insert(name);
        }
    });
    let mut times: BTreeMap<String, usize> = BTreeMap::new();
    let mut user = |body: &[Stmt], many: bool| {
        let mut used = BTreeSet::new();
        walk(
            body,
            &mut |e| used.extend(if let ExprKind::Local(n) = &e.kind { Some(n.clone()) } else { None }),
            &mut |_| {},
        );
        for n in names.reach(used) {
            if !inside.contains(n.as_str()) {
                *times.entry(n).or_default() += if many { 2 } else { 1 };
            }
        }
    };
    spawned(steps, false, &mut user);
    user(&rest(steps), false);
    let mut out = BTreeSet::new();
    for (n, times) in times {
        if let Some(t) = f.locals.get(&(method.clone(), n))
            && times > 1
            && !matches!(f.shape(*t), Shape::Str | Shape::Prim(_) | Shape::Fn | Shape::Lib(_) | Shape::Task)
            && inner(p, f, f.root(t.node)).iter().any(|n| written.roots.contains(n))
        {
            out.insert(f.root(t.node));
        }
    }
    out
}

/// An object that leads to itself again, `shelf.depot.shelves`, has no owner who could keep it behind
/// a lock. What changes in it and in those that it leads to is behind one instead, field by field.
fn parts_of_circle(p: &Closed, f: &Facts, root: u32, written: &Written) -> Option<Vec<Field>> {
    let Shape::Class(class) = &f.nodes[root as usize].shape else { return None };
    let of = |c: &str, class: &str| class == c || p.extends(class, c) || p.extends(c, class);
    let own = f.fields.iter().filter(|((c, _), _)| of(class, c)).map(|(_, t)| f.root(t.node));
    let again = |n: u32| {
        inner(p, f, n).iter().any(|n| matches!(&f.nodes[*n as usize].shape, Shape::Class(c) if c == class))
    };
    if !own.filter(|n| *n != root).any(again) {
        return None;
    }
    let all = inner(p, f, root);
    let classes: BTreeSet<&String> = all
        .iter()
        .filter_map(|n| match &f.nodes[*n as usize].shape {
            Shape::Class(c) => Some(c),
            _ => None,
        })
        .collect();
    let changed = |k: &Field, t: &Ty| {
        let object = matches!(f.shape(*t), Shape::Class(_));
        written.fields.contains(k) || !object && written.roots.contains(&f.root(t.node))
    };
    let parts = f.fields.iter().filter(|(k, _)| classes.iter().any(|c| of(c, &k.0)));
    Some(parts.filter(|(k, t)| changed(k, t)).map(|(k, _)| k.clone()).collect())
}

/// The statics, and the fields of the object that starts the threads, that several of these have, or
/// one and the scope itself, and in which something changes meanwhile.
fn shared_fields(p: &Closed, f: &Facts, steps: &[Stmt], written: &Written) -> HashSet<Field> {
    let mut times: BTreeMap<Field, usize> = BTreeMap::new();
    let mut user = |body: &[Stmt], many: bool| {
        for of in used(p, body) {
            *times.entry(of).or_default() += if many { 2 } else { 1 };
        }
    };
    spawned(steps, false, &mut user);
    user(&rest(steps), false);
    times.retain(|_, n| *n > 1);
    let changes = |k: &Field| {
        let Some(t) = f.fields.get(k).or(f.statics.get(k)) else { return false };
        let closed = matches!(f.shape(*t), Shape::Str | Shape::Prim(_) | Shape::Fn | Shape::Lib(_));
        written.fields.contains(k)
            || !closed && inner(p, f, f.root(t.node)).iter().any(|n| written.roots.contains(n))
    };
    times.into_keys().filter(changes).collect()
}

/// The statics that the statements, and all that they call, look at, and the fields of the object that
/// they belong to.
fn used(p: &Closed, body: &[Stmt]) -> HashSet<Field> {
    let mut out = HashSet::new();
    // The methods that run, and those of them that run on the same object.
    let mut seen: HashSet<(MethodKey, bool)> = HashSet::new();
    let mut open: Vec<(&[Stmt], bool)> = vec![(body, true)];
    while let Some((body, same)) = open.pop() {
        let mut on: HashSet<MethodKey> = HashSet::new();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Static { class, name } => _ = out.insert((class.clone(), name.clone())),
                ExprKind::Field { obj, class, name } if same && matches!(obj.kind, ExprKind::This) => {
                    let class = p.declaring(class, name).unwrap_or(class);
                    out.insert((class.to_string(), name.clone()));
                }
                ExprKind::Call { class, method, recv, direct, .. }
                    if same && recv.as_ref().is_none_or(|r| matches!(r.kind, ExprKind::This)) =>
                {
                    on.insert((class.clone(), method.clone()));
                    if !direct {
                        on.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        let all = touches::calls(p, body);
        for k in all.into_iter().chain(on.iter().cloned()) {
            let same = on.contains(&k);
            if let Some((k, m)) = p.methods.get_key_value(&k)
                && seen.insert((k.clone(), same))
            {
                open.push((m.body.as_deref().unwrap_or_default(), same));
            }
        }
    }
    out
}

/// The statements without what the threads run.
fn rest(steps: &[Stmt]) -> Vec<Stmt> {
    let mut rest = steps.to_vec();
    rewrite_stmts(&mut rest, &mut |e| {
        if let ExprKind::Op(name, args) = &mut e.kind
            && name == "task.spawn"
        {
            args.clear();
        }
    });
    rest
}

/// Calls `f` on what each thread that the statements start runs, and whether there are several of them.
fn spawned(steps: &[Stmt], many: bool, f: &mut dyn FnMut(&[Stmt], bool)) {
    for s in steps {
        let mut inner: Vec<&Stmt> = Vec::new();
        stmt_parts(s, &mut |part| match part {
            Part::Expr(e) => walk_expr(
                e,
                &mut |e| {
                    if let ExprKind::Op(name, args) = &e.kind
                        && name == "task.spawn"
                        && let [Expr { kind: ExprKind::Lambda { body, .. }, .. }] = &args[..]
                    {
                        f(body, many);
                    }
                },
                &mut |_| {},
            ),
            Part::Stmt(s) => inner.push(s),
        });
        let many = many || matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
        for s in inner {
            spawned(std::slice::from_ref(s), many, f);
        }
    }
}

/// The node and those of all that is in it.
fn inner(p: &Closed, f: &Facts, root: u32) -> HashSet<u32> {
    let mut out = HashSet::new();
    let mut open = vec![root];
    while let Some(n) = open.pop() {
        if !out.insert(n) {
            continue;
        }
        let node = &f.nodes[n as usize];
        open.extend(node.args.iter().map(|a| f.root(a.node)));
        if let Shape::Class(c) = &node.shape {
            for (k @ (class, _), t) in &f.fields {
                if !p.waits.contains(k) && (class == c || p.extends(class, c) || p.extends(c, class)) {
                    open.push(f.root(t.node));
                }
            }
        }
    }
    out
}

/// What the statements, and all that they call, change: the nodes of the objects and containers.
struct Written {
    roots: HashSet<u32>,
    /// The fields and statics that get another value.
    fields: HashSet<Field>,
    /// The methods that change the object that they are called on.
    own: HashSet<MethodKey>,
}

impl Written {
    fn find(p: &Closed, f: &Facts, steps: &[Stmt]) -> Written {
        let mut running = touches::calls(p, steps);
        let mut open: Vec<MethodKey> = running.iter().cloned().collect();
        let code = |k: &MethodKey| p.methods.get(k).and_then(|m| m.body.as_deref()).unwrap_or_default();
        while let Some(k) = open.pop() {
            open.extend(touches::calls(p, code(&k)).into_iter().filter(|c| running.insert(c.clone())));
        }
        let mut out = Written { roots: HashSet::new(), fields: HashSet::new(), own: HashSet::new() };
        loop {
            out.look(p, f, steps);
            let before = out.own.len();
            for k in &running {
                if out.look(p, f, code(k)) {
                    out.own.insert(k.clone());
                }
            }
            if out.own.len() == before {
                return out;
            }
        }
    }

    /// Whether the statements change the object that they belong to; the others are remembered.
    fn look(&mut self, p: &Closed, f: &Facts, body: &[Stmt]) -> bool {
        let mut own = false;
        let mut found = Vec::new();
        let mut fields = Vec::new();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    let place = |class: &str, name: &str| {
                        (p.declaring(class, name).unwrap_or(class).to_string(), name.to_string())
                    };
                    match &target.kind {
                        // It is behind a lock of its own.
                        ExprKind::Field { class, name, .. } if p.waits.contains(&place(class, name)) => {}
                        ExprKind::Field { obj: of, .. } | ExprKind::Index { array: of, .. } => {
                            found.push(&**of)
                        }
                        _ => {}
                    }
                    if let ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } =
                        &target.kind
                    {
                        fields.push((p.declaring(class, name).unwrap_or(class).to_string(), name.clone()));
                    }
                }
                ExprKind::Op(name, args) if touches::changes(name) => {
                    found.extend(touches::changed(name, args))
                }
                ExprKind::Call { class, method, recv, direct, .. } => {
                    let key = |c: String| (c, method.clone());
                    let changes = self.own.contains(&key(class.clone()))
                        || !direct
                            && p.targets(class, method).into_iter().any(|(_, o)| self.own.contains(&key(o)));
                    match recv {
                        Some(r) if changes => found.push(r),
                        None => own |= changes,
                        _ => {}
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        self.fields.extend(fields);
        for e in found {
            if matches!(e.kind, ExprKind::This) {
                own = true;
            } else {
                self.roots.insert(f.root(f.of(e).node));
            }
        }
        own
    }
}

/// What the locals of a method can be a part of, or hold.
struct Names {
    of: HashMap<String, BTreeSet<String>>,
    /// The elements that loops go through, with what those go through.
    elements: HashMap<String, BTreeSet<String>>,
}

impl Names {
    fn find(body: &[Stmt]) -> Names {
        let mut names = Names { of: HashMap::new(), elements: HashMap::new() };
        let mut found: Vec<(String, BTreeSet<String>)> = Vec::new();
        walk(body, &mut |e| kept(e, &mut found), &mut |_| {});
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => found.push((name.clone(), origins(e))),
            StmtKind::Each { name, over, .. } => _ = names.elements.insert(name.clone(), origins(over)),
            _ => {}
        });
        for (name, of) in found {
            names.of.entry(name).or_default().extend(of);
        }
        names
    }

    /// The locals, and what they are parts of, or hold.
    fn reach(&self, from: BTreeSet<String>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut open: Vec<String> = from.into_iter().collect();
        while let Some(n) = open.pop() {
            if out.contains(&n) {
                continue;
            }
            open.extend(self.of.get(&n).into_iter().flatten().cloned());
            // Each thread has an element of its own, but what several of them hold is the same.
            let over = self.elements.get(&n).into_iter().flatten();
            open.extend(over.filter_map(|o| self.of.get(o)).flatten().cloned());
            out.insert(n);
        }
        out
    }
}

/// What gets a part, or is one, where the expression runs.
fn kept(e: &Expr, out: &mut Vec<(String, BTreeSet<String>)>) {
    match &e.kind {
        ExprKind::Assign { target, value } if changes(&value.ty) => {
            out.extend(origins(target).into_iter().map(|n| (n, origins(value))));
        }
        ExprKind::Op(name, args) => {
            if let Some(to) = touches::changed(name, args).filter(|_| touches::changes(name)) {
                let others = args.iter().filter(|a| !std::ptr::eq(*a, to));
                let given: BTreeSet<String> = others.flat_map(origins).collect();
                if !given.is_empty() {
                    out.extend(origins(to).into_iter().map(|n| (n, given.clone())));
                }
            }
            let of: BTreeSet<String> = args.iter().flat_map(origins).collect();
            for a in args {
                if let ExprKind::Lambda { params, .. } = &a.kind {
                    let params = params.iter().filter(|q| changes(&q.ty));
                    out.extend(params.map(|q| (q.name.clone(), of.clone())));
                }
            }
        }
        _ => {}
    }
}

/// The locals that the value is, is a part of, or holds.
fn origins(e: &Expr) -> BTreeSet<String> {
    let all = |of: &[Expr]| of.iter().flat_map(origins).collect::<BTreeSet<_>>();
    if !changes(&e.ty) {
        return BTreeSet::new();
    }
    match &e.kind {
        ExprKind::Local(n) => BTreeSet::from([n.clone()]),
        ExprKind::Field { obj: e, .. } | ExprKind::Index { array: e, .. } | ExprKind::Cast(e) => origins(e),
        ExprKind::Assign { value, .. } => origins(value),
        ExprKind::Cond { t, e, .. } => origins(t).into_iter().chain(origins(e)).collect(),
        ExprKind::Call { recv, args, .. } => recv.iter().flat_map(|r| origins(r)).chain(all(args)).collect(),
        ExprKind::New { args, .. } | ExprKind::Items(args) | ExprKind::Op(_, args) => all(args),
        _ => BTreeSet::new(),
    }
}

/// How something wants a value that may be behind a lock.
#[derive(Clone, Copy, PartialEq)]
enum Want {
    /// As the place has it that it goes to.
    Same,
    /// The value itself.
    Plain,
    /// It does not matter.
    Any,
}

/// Gives all places of what is behind a lock their type, and takes the lock where something looks at it.
struct Behind<'a> {
    p: &'a Closed,
    f: &'a Facts,
    roots: &'a HashSet<u32>,
    /// The fields and statics that are behind locks of their own.
    fields: &'a HashSet<Field>,
    ctor: bool,
    method: MethodKey,
    next: ExprId,
    /// Why it cannot be done, if it cannot.
    failed: Option<&'static str>,
}

impl Behind<'_> {
    fn is(&self, t: Ty) -> bool {
        self.roots.contains(&self.f.root(t.node))
    }

    fn ty(&self, ty: &Type, t: Ty) -> Type {
        let inner = self.inner(ty, t);
        if self.is(t) { Type::Guarded(inner.into()) } else { inner }
    }

    fn inner(&self, ty: &Type, t: Ty) -> Type {
        let args = self.f.args_as(t, ty);
        match ty {
            Type::Fn(params, ret) if args.len() > params.len() => {
                let ps = params.iter().zip(&args).map(|(q, t)| self.ty(q, *t)).collect();
                Type::Fn(ps, self.ty(ret, args[params.len()]).into())
            }
            Type::Boxed(_) | Type::Class(..) | Type::Fn(..) => ty.clone(),
            _ => {
                let mut args = args.into_iter();
                ty.map(&mut |ty| args.next().map_or_else(|| ty.clone(), |t| self.ty(ty, t)))
            }
        }
    }

    fn alone(&self, class: &str, name: &str) -> bool {
        let class = self.p.declaring(class, name).unwrap_or(class);
        self.fields.contains(&(class.to_string(), name.to_string()))
    }

    fn local(&self, name: &str, ty: &Type) -> Type {
        self.f
            .locals
            .get(&(self.method.clone(), name.to_string()))
            .map_or_else(|| ty.clone(), |t| self.ty(ty, *t))
    }

    fn list(&mut self, body: &mut [Stmt]) {
        body.iter_mut().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                *ty = self.local(name, ty);
                init.iter_mut().for_each(|e| self.expr(e, Want::Same));
            }
            StmtKind::Expr(e) => self.expr(e, Want::Any),
            StmtKind::If { c, .. } => self.expr(c, Want::Plain),
            StmtKind::Loop { cond, .. } => cond.iter_mut().for_each(|e| self.expr(e, Want::Plain)),
            StmtKind::Each { name, ty, over, .. } => {
                *ty = self.local(name, ty);
                self.expr(over, Want::Plain);
            }
            StmtKind::Return(e) => e.iter_mut().for_each(|e| self.expr(e, Want::Same)),
            StmtKind::Yield(e) => self.expr(e, Want::Same),
            StmtKind::Throw(e) => self.expr(e, Want::Plain),
            StmtKind::Try { resources, catches, .. } => {
                for r in resources {
                    r.ty = self.local(&r.name, &r.ty);
                    self.expr(&mut r.init, Want::Same);
                    self.expr(&mut r.close, Want::Any);
                }
                for c in catches {
                    c.ty = self.local(&c.name, &c.ty);
                }
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                let key = (c.clone(), ctor.clone());
                self.args(args, Some(key));
            }
            _ => {}
        }
        own_bodies(s, &mut |body| self.list(body));
    }

    /// What a method, or an unknown one, is given.
    fn args(&mut self, args: &mut [Expr], to: Option<MethodKey>) {
        let params =
            to.as_ref().and_then(|k| self.p.methods.get(k)).map(|m| &m.params[..]).unwrap_or_default();
        for (i, a) in args.iter_mut().enumerate() {
            let kept = params
                .get(i)
                .zip(to.as_ref())
                .and_then(|(q, k)| self.f.locals.get(&(k.clone(), q.name.clone())).map(|t| self.is(*t)));
            self.expr(a, if kept == Some(false) { Want::Plain } else { Want::Same });
        }
    }

    fn expr(&mut self, e: &mut Expr, want: Want) {
        let t = self.f.of(e);
        let behind = self.is(t);
        let plain = |s: &mut Self, all: &mut [&mut Expr]| all.iter_mut().for_each(|e| s.expr(e, Want::Plain));
        let missing = self.f.null(t);
        // Whether the value comes as its place has it, and is not made here.
        let mut there = true;
        match &mut e.kind {
            ExprKind::Field { obj, .. } => self.expr(obj, Want::Plain),
            ExprKind::Index { array, index } => plain(self, &mut [array, index]),
            ExprKind::Assign { target, value } => {
                self.expr(value, Want::Same);
                if let ExprKind::Field { obj, class, name } = &target.kind
                    && self.ctor
                    && matches!(obj.kind, ExprKind::This)
                    && self.alone(class, name)
                {
                    target.ty = Type::Guarded(self.ty(&target.ty, self.f.of(target)).into());
                    self.wrap(value, NEW, target.ty.clone());
                } else {
                    self.expr(target, Want::Any);
                }
            }
            ExprKind::Update { target, value, .. } => {
                self.expr(target, Want::Any);
                self.expr(value, Want::Plain);
            }
            ExprKind::Unary { e, .. } | ExprKind::Is { e, .. } => self.expr(e, Want::Plain),
            ExprKind::Cast(e) => {
                self.expr(e, Want::Plain);
                refuse(&mut self.failed, behind, "a cast of what is behind one");
            }
            ExprKind::Binary { l, r, .. } | ExprKind::Logic { l, r, .. } => plain(self, &mut [l, r]),
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c, Want::Plain);
                // One of two objects has one lock, which is taken once it is known which of them it is.
                let one_lock = behind && !missing;
                let each = if want == Want::Any || one_lock { Want::Same } else { want };
                let one = self.f.of(t);
                self.expr(t, each);
                self.expr(other, each);
                there = each == Want::Same;
                if behind && !there {
                    e.ty = self.inner(&e.ty, one);
                    return;
                }
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                recv.iter_mut().for_each(|r| self.expr(r, Want::Plain));
                let own = (class.clone(), method.clone());
                let made =
                    || self.p.targets(class, method).into_iter().next().map(|(_, o)| (o, method.clone()));
                let key = if *direct || recv.is_none() { Some(own) } else { made().or(Some(own)) };
                self.args(args, key);
            }
            ExprKind::New { ctor, args } => {
                let Type::Class(c, _) = &e.ty else { unreachable!("an object is one of a class") };
                self.args(args, Some((c.clone(), ctor.clone())));
                there = false;
            }
            ExprKind::Lambda { params, body, .. } => {
                for q in params {
                    q.ty = self.local(&q.name, &q.ty);
                }
                self.list(body);
            }
            ExprKind::Op(name, args) if matches!(name.as_str(), "needed" | "non_null" | "same_value") => {
                if behind && want != Want::Plain && !self.f.null(self.f.of(&args[0])) {
                    let mut inner = args.swap_remove(0);
                    self.expr(&mut inner, want);
                    *e = inner;
                    return;
                }
                args.iter_mut().for_each(|a| self.expr(a, Want::Plain));
                there = false;
            }
            ExprKind::Op(_, args) => {
                let holds = |s: &Self, t: Ty, n: Ty| {
                    s.f.node(t).args.iter().any(|a| s.f.root(a.node) == s.f.root(n.node))
                };
                let first = args.first().map(|a| self.f.of(a));
                there = first.is_some_and(|c| holds(self, c, t));
                for (i, a) in args.iter_mut().enumerate() {
                    let own = self.f.of(a);
                    let kept = holds(self, t, own) || i > 0 && first.is_some_and(|c| holds(self, c, own));
                    self.expr(a, if kept || !self.is(own) { Want::Same } else { Want::Plain });
                }
            }
            ExprKind::Items(args) => {
                args.iter_mut().for_each(|a| self.expr(a, Want::Same));
                there = false;
            }
            ExprKind::NewArray(args) | ExprKind::Concat(args) => {
                args.iter_mut().for_each(|a| self.expr(a, Want::Plain));
                there = false;
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject, Want::Plain);
                for a in arms {
                    a.guard.iter_mut().for_each(|e| self.expr(e, Want::Plain));
                    self.list(&mut a.body);
                }
            }
            ExprKind::This | ExprKind::Enum { .. } => {
                refuse(&mut self.failed, behind, "an object that hands itself on")
            }
            ExprKind::Null | ExprKind::Str(_) => there = false,
            _ => {}
        }
        e.ty = self.inner(&e.ty, t);
        if let ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } = &e.kind
            && self.alone(class, name)
        {
            let ty = e.ty.clone();
            e.ty = Type::Guarded(ty.clone().into());
            self.wrap(e, LOCK, ty);
            return;
        }
        if !behind {
            return;
        }
        let guarded = Type::Guarded(e.ty.clone().into());
        if there {
            let ty = std::mem::replace(&mut e.ty, guarded);
            if want == Want::Plain {
                self.wrap(e, LOCK, ty);
            }
        } else if want == Want::Same {
            self.wrap(e, NEW, guarded);
        }
    }

    /// Gives the fields with locks of their own that a constructor leaves out what they begin as.
    fn with_defaults(&mut self, out: &mut Closed) {
        for ((class, _), m) in out.methods.iter_mut().filter(|(_, m)| m.kind == MethodKind::Ctor) {
            let Some(body) = &mut m.body else { continue };
            let mut given = HashSet::new();
            walk(body, &mut |_| {}, &mut |s| self.others(s, &mut given));
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Assign { target, .. } = &e.kind
                        && let ExprKind::Field { class, name, .. } = &target.kind
                    {
                        given.insert((
                            self.p.declaring(class, name).unwrap_or(class).to_string(),
                            name.clone(),
                        ));
                    }
                },
                &mut |_| {},
            );
            let mut open: Vec<&Field> = self.fields.iter().filter(|k| !given.contains(*k)).collect();
            open.retain(|(c, _)| c == class || self.p.extends(class, c));
            open.sort();
            for (owner, name) in open {
                let Some(x) = self.p.classes[owner].fields.iter().find(|x| x.name == *name && !x.is_static)
                else {
                    continue;
                };
                let mut value = self.make(x.ty.clone(), m.line, first_value(&x.ty));
                let guarded = Type::Guarded(x.ty.clone().into());
                self.wrap(&mut value, NEW, guarded.clone());
                let this = self.make(Type::Class(class.clone(), Vec::new()), m.line, ExprKind::This);
                let field = ExprKind::Field { obj: this.into(), class: owner.clone(), name: name.clone() };
                let target = self.make(guarded.clone(), m.line, field);
                let assign = ExprKind::Assign { target: target.into(), value: value.into() };
                let assign = self.make(guarded, m.line, assign);
                body.insert(0, Stmt { line: m.line, kind: StmtKind::Expr(assign) });
            }
        }
    }

    /// Another constructor gives all fields their values.
    fn others(&self, s: &Stmt, given: &mut HashSet<Field>) {
        if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind
            && self.p.methods.contains_key(&(c.clone(), ctor.clone()))
        {
            given.extend(self.fields.iter().filter(|(of, _)| of == c || self.p.extends(c, of)).cloned());
        }
    }

    fn make(&mut self, ty: Type, line: u32, kind: ExprKind) -> Expr {
        self.next += 1;
        Expr { id: self.next - 1, ty, line, kind }
    }

    fn wrap(&mut self, e: &mut Expr, op: &str, ty: Type) {
        self.next += 1;
        let new = Expr { id: self.next - 1, ty, line: e.line, kind: ExprKind::Null };
        let inner = std::mem::replace(e, new);
        e.kind = ExprKind::Op(op.into(), vec![inner]);
    }
}

/// Where the locks are taken, and for how long.
struct Locks<'a> {
    f: &'a Facts,
    /// The fields and statics with locks of their own.
    fields: BTreeSet<Field>,
    /// The nodes behind the locks that each method takes, or those that it calls.
    takes: HashMap<MethodKey, BTreeSet<u32>>,
    /// Those that one statement takes several of, in the order that it does so.
    first: Vec<u32>,
    /// The methods that wait for what another thread does.
    waiting: HashSet<MethodKey>,
    /// The locks that something takes while it holds one.
    after: BTreeMap<u32, BTreeSet<u32>>,
    names: BTreeSet<String>,
    next: ExprId,
    /// Why it cannot be done, if it cannot.
    failed: Option<&'static str>,
}

/// What a lock is taken of, with its node.
type Taken = (Expr, u32);

impl Locks<'_> {
    fn find(&mut self, p: &Closed) {
        let mut calls: HashMap<&MethodKey, HashSet<MethodKey>> = HashMap::new();
        for (k, m) in &p.methods {
            let body = m.body.as_deref().unwrap_or_default();
            calls.insert(k, touches::calls(p, body));
            self.takes.insert(k.clone(), self.taken(body, true).into_iter().map(|t| t.1).collect());
            walk(
                body,
                &mut |e| {
                    if matches!(&e.kind, ExprKind::Op(name, _) if crate::waits::lets_others(name)) {
                        self.waiting.insert(k.clone());
                    }
                },
                &mut |_| {},
            );
            // A statement that asks for several of them takes the locks in the order that it says them.
            walk(body, &mut |_| {}, &mut |s| {
                if let StmtKind::Expr(e) = &s.kind {
                    let mut own = Vec::new();
                    self.taken_in(e, false, &mut own);
                    own.retain(|t| !self.first.contains(&t.1));
                    if own.len() > 1 {
                        self.first.extend(own.into_iter().map(|t| t.1));
                    }
                }
            });
        }
        loop {
            let mut more = false;
            for (k, calls) in &calls {
                if calls.iter().any(|c| self.waiting.contains(c)) {
                    more |= self.waiting.insert((*k).clone());
                }
                let found: BTreeSet<u32> =
                    calls.iter().filter_map(|c| self.takes.get(c)).flatten().copied().collect();
                let own = self.takes.get_mut(*k).expect("filled above");
                let before = own.len();
                own.extend(found);
                more |= own.len() > before;
            }
            if !more {
                return;
            }
        }
    }

    /// The locks that the statements take themselves, in their order; those of the threads that they
    /// start only where `all` are wanted.
    fn taken(&self, body: &[Stmt], all: bool) -> Vec<Taken> {
        let mut out = Vec::new();
        body.iter().for_each(|s| self.taken_by(s, all, &mut out));
        out
    }

    fn taken_by(&self, s: &Stmt, all: bool, out: &mut Vec<Taken>) {
        stmt_parts(s, &mut |part| match part {
            Part::Expr(e) => self.taken_in(e, all, out),
            Part::Stmt(s) => self.taken_by(s, all, out),
        });
    }

    /// What tells the locks apart: the node behind it, or a number of the field's own.
    fn node(&self, e: &Expr) -> u32 {
        match &e.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                let own = self.fields.iter().position(|(c, n)| c == class && n == name);
                own.map_or_else(|| self.f.root(self.f.of(e).node), |i| u32::MAX - i as u32)
            }
            _ => self.f.root(self.f.of(e).node),
        }
    }

    fn taken_in(&self, e: &Expr, all: bool, out: &mut Vec<Taken>) {
        if let ExprKind::Op(name, args) = &e.kind {
            if name == LOCK || name == READ {
                out.push((args[0].clone(), self.node(&args[0])));
            }
            if name == "task.spawn" && !all {
                return;
            }
        }
        let mut inner: Vec<Taken> = Vec::new();
        let mut stmts = Vec::new();
        children(e, &mut |e| self.taken_in(e, all, &mut inner), &mut |s| stmts.push(s));
        stmts.into_iter().for_each(|s| self.taken_by(s, all, &mut inner));
        out.extend(inner);
    }

    fn method(&mut self, p: &Closed, body: &mut Vec<Stmt>) {
        self.names.clear();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
                self.names.insert(name.clone());
            }
        });
        if body.first().is_some_and(is_mark) { self.hold(p, body) } else { self.list(p, body) }
    }

    /// What a statement that takes a lock asks for with a call that waits, it gets before that: who is
    /// waited for could want the lock.
    fn waited_first(&mut self, p: &Closed, s: &mut Stmt) -> Vec<Stmt> {
        let mut first = Vec::new();
        let (StmtKind::Expr(e) | StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e))) =
            &mut s.kind
        else {
            return first;
        };
        let args: Vec<&mut Expr> = match &mut e.kind {
            ExprKind::Op(_, args) | ExprKind::Call { args, .. } => args.iter_mut().collect(),
            ExprKind::Assign { value, .. } | ExprKind::Update { value, .. } => vec![value],
            _ => return first,
        };
        for a in args {
            let asked = [Stmt { line: a.line, kind: StmtKind::Expr(a.clone()) }];
            if self.waits(p, &asked) && self.taken(&asked, false).is_empty() {
                let name = (1..).map(|i| match i {
                    1 => "next".to_string(),
                    _ => format!("next{i}"),
                });
                let name = name.into_iter().find(|n| self.names.insert(n.clone())).expect("one is free");
                let local = self.make(a.ty.clone(), a.line, ExprKind::Local(name.clone()));
                let init = Some(std::mem::replace(a, local));
                let kind = StmtKind::Let { name, ty: a.ty.clone(), init };
                first.push(Stmt { line: s.line, kind });
            }
        }
        first
    }

    /// The numbers that a statement reads behind several locks, one after the other: it has none of
    /// them any longer when it goes on to the next one.
    fn read_first(&mut self, p: &Closed, s: &mut Stmt) -> Vec<Stmt> {
        let mut first = Vec::new();
        let line = s.line;
        let (StmtKind::Expr(e)
        | StmtKind::Let { init: Some(e), .. }
        | StmtKind::Return(Some(e))
        | StmtKind::If { c: e, .. }) = &mut s.kind
        else {
            return first;
        };
        let mut before = Vec::new();
        if self.reads(p, e, true, &mut before) {
            for (e, name) in before {
                self.next += 1;
                let name = format!("{name}#{}", self.next);
                let local = self.make(e.ty.clone(), line, ExprKind::Local(name.clone()));
                let mut init = std::mem::replace(e, local);
                if let ExprKind::Op(op, _) = &mut init.kind
                    && op == LOCK
                {
                    *op = READ.into();
                }
                first
                    .push(Stmt { line, kind: StmtKind::Let { name, ty: init.ty.clone(), init: Some(init) } });
            }
        }
        first
    }

    /// Finds the numbers in what is worked out in one go, each with a name for it; `false` where
    /// something else needs a lock, or does something in between.
    fn reads<'e>(
        &self,
        p: &Closed,
        e: &'e mut Expr,
        all: bool,
        out: &mut Vec<(&'e mut Expr, String)>,
    ) -> bool {
        let one = [Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }];
        let own = self.taken(&one, false).len();
        let calls = touches::calls(p, &one)
            .iter()
            .filter(|c| self.takes.get(*c).is_some_and(|t| !t.is_empty()))
            .count();
        if own + calls == 0 {
            return crate::infer::pure(e);
        }
        if own + calls == 1 && e.ty.is_prim() {
            let name = match &e.kind {
                ExprKind::Field { name, .. } => Some(name.clone()),
                ExprKind::Call { method, .. } => Some(method.clone()),
                ExprKind::Op(op, args) if op == LOCK => Some(last(&args[0])),
                _ => None,
            };
            if let Some(name) = name.map(|n| n.split(['/', '#', '\'']).next().unwrap_or_default().to_string())
                && !name.is_empty()
            {
                out.push((e, name));
                return true;
            }
        }
        match &mut e.kind {
            ExprKind::Binary { l, r, .. } => self.reads(p, l, false, out) && self.reads(p, r, false, out),
            ExprKind::Unary { e, .. } | ExprKind::Cast(e) => self.reads(p, e, false, out),
            ExprKind::Op(name, _)
                if !all && !["str.", "char.", "math."].iter().any(|n| name.starts_with(n)) =>
            {
                false
            }
            ExprKind::Concat(args) | ExprKind::Op(_, args) => {
                args.iter_mut().all(|a| self.reads(p, a, false, out))
            }
            ExprKind::Assign { value, .. } => self.reads(p, value, false, out),
            ExprKind::Call { recv, args, .. } if all && calls == 1 && own > 0 => {
                recv.iter_mut().all(|r| crate::infer::pure(r))
                    && args.iter_mut().all(|a| self.reads(p, a, false, out))
            }
            _ => false,
        }
    }

    /// Whether the statements call something that waits for another thread.
    fn waits(&self, p: &Closed, body: &[Stmt]) -> bool {
        !self.waiting.is_empty() && touches::calls(p, body).iter().any(|c| self.waiting.contains(c))
    }

    /// The nodes behind the locks that the calls in the statements take.
    fn called(&self, p: &Closed, body: &[Stmt]) -> BTreeSet<u32> {
        touches::calls(p, body).iter().filter_map(|c| self.takes.get(c)).flatten().copied().collect()
    }

    fn list(&mut self, p: &Closed, body: &mut Vec<Stmt>) {
        for mut s in std::mem::take(body) {
            if let StmtKind::Block(steps) = &mut s.kind
                && steps.first().is_some_and(is_mark)
            {
                steps.remove(0);
                self.hold(p, steps);
                body.push(s);
                continue;
            }
            // What the statement itself does, and what is in it.
            let mut head = s.clone();
            own_bodies(&mut head, &mut Vec::clear);
            let one = std::slice::from_ref(&head);
            let own = self.taken(one, false);
            // The functions in it run when they are called, with locks of their own.
            let mut itself = head.clone();
            inner_bodies(&mut itself, &mut Vec::clear);
            let itself = std::slice::from_ref(&itself);
            if !self.waiting.is_empty() && !self.taken(itself, false).is_empty() && self.waits(p, itself) {
                let first = self.waited_first(p, &mut s);
                if !first.is_empty() {
                    let mut steps = first;
                    steps.push(s);
                    self.list(p, &mut steps);
                    body.append(&mut steps);
                    continue;
                }
                refuse(&mut self.failed, true, "a statement that takes one, and waits");
            }
            let calls = self.called(p, one);
            let mut parts = Vec::new();
            own_bodies(&mut s.clone(), &mut |b| parts.append(b));
            let within = matches!(s.kind, StmtKind::If { .. } | StmtKind::Each { .. });
            let twice = |n: u32| own.iter().filter(|t| t.1 == n).count() > 1;
            let inside: BTreeSet<u32> = if within {
                self.taken(&parts, false).into_iter().map(|t| t.1).chain(self.called(p, &parts)).collect()
            } else {
                BTreeSet::new()
            };
            let again = own.iter().any(|t| calls.contains(&t.1));
            let several = own.iter().any(|t| !same_place(&t.0, &own[0].0));
            if again || several {
                let mut steps = self.read_first(p, &mut s);
                if !steps.is_empty() {
                    steps.push(s);
                    self.list(p, &mut steps);
                    body.append(&mut steps);
                    continue;
                }
            }
            if again {
                crate::explained(&format!("line {} takes a lock, and calls what takes it", s.line));
            }
            refuse(&mut self.failed, again, "a statement that takes one, and calls what takes it");
            if own.iter().any(|t| twice(t.1) || inside.contains(&t.1)) {
                // A loop that waits for what another thread does would wait for ever.
                let waits = matches!(&s.kind, StmtKind::Loop { .. }) && !steps_on(&s);
                refuse(&mut self.failed, waits, "a loop that waits");
                match s.kind {
                    StmtKind::Let { name, ty, init: Some(init) } => {
                        let target = self.make(ty.clone(), s.line, ExprKind::Local(name.clone()));
                        let assign = ExprKind::Assign { target: target.into(), value: init.into() };
                        let assign = StmtKind::Expr(self.make(Type::Void, s.line, assign));
                        let mut steps = vec![Stmt { line: s.line, kind: assign }];
                        self.hold(p, &mut steps);
                        body.push(Stmt { line: s.line, kind: StmtKind::Let { name, ty, init: None } });
                        body.push(Stmt { line: s.line, kind: StmtKind::Block(steps) });
                    }
                    _ => {
                        let line = s.line;
                        let mut steps = vec![s];
                        self.hold(p, &mut steps);
                        body.push(Stmt { line, kind: StmtKind::Block(steps) });
                    }
                }
                continue;
            }
            for (i, (_, n)) in own.iter().enumerate() {
                let later = own[i + 1..].iter().map(|t| t.1).chain(calls.iter().copied());
                self.after.entry(*n).or_default().extend(later);
            }
            own_bodies(&mut s, &mut |b| self.list(p, b));
            inner_bodies(&mut s, &mut |b| self.list(p, b));
            body.push(s);
        }
    }

    fn make(&mut self, ty: Type, line: u32, kind: ExprKind) -> Expr {
        self.next += 1;
        Expr { id: self.next - 1, ty, line, kind }
    }

    /// Takes all locks that the statements need at their start, or as soon as there is what they are
    /// of, and holds them to the end of the statements.
    fn hold(&mut self, p: &Closed, body: &mut Vec<Stmt>) {
        body.retain(|s| !is_mark(s));
        let mut places: Vec<Taken> = Vec::new();
        for (place, n) in self.taken(body, true) {
            if places.iter().any(|(q, _)| same_place(q, &place)) {
                continue;
            }
            // Two objects of one kind can be the same one, and others can take them the other way round.
            let same = places.iter().any(|(_, m)| *m == n);
            refuse(&mut self.failed, same, "two objects of one kind");
            if !steady(&place) {
                crate::explained(&format!("line {} locks {:?}", place.line, place.kind));
            }
            refuse(&mut self.failed, !steady(&place), "a place that is worked out");
            places.push((place, n));
        }
        let rank = |n: &u32| self.first.iter().position(|f| f == n).unwrap_or(usize::MAX);
        places.sort_by_key(|(_, n)| (rank(n), *n));
        let calls = self.called(p, body);
        let held: BTreeSet<u32> = places.iter().map(|t| t.1).collect();
        let again = held.iter().any(|n| calls.contains(n));
        refuse(&mut self.failed, again, "a block that takes one, and calls what takes it");
        for (i, (_, n)) in places.iter().enumerate() {
            let later = places[i + 1..].iter().map(|t| t.1).chain(calls.iter().copied());
            self.after.entry(*n).or_default().extend(later);
        }
        for (place, _) in places.into_iter().rev() {
            let name = base(&place).unwrap_or_default();
            let new = free_after(&last(&place), &self.names);
            self.names.insert(new.clone());
            if !self.within(body, &place, &name, &new) {
                self.lock(body, 0, &place, &new);
            }
        }
        let ours =
            |e: &Expr| matches!(&e.kind, ExprKind::Op(name, _) if name == "task.spawn" || name == MARK);
        let mut found = false;
        walk(body, &mut |e| found |= ours(e), &mut |_| {});
        refuse(&mut self.failed, found, "threads that start within a block of one");
    }

    /// Takes the lock where the local that it is of begins, if that is in the statements.
    fn within(&mut self, body: &mut Vec<Stmt>, place: &Expr, name: &str, new: &str) -> bool {
        let starts = |s: &Stmt| matches!(&s.kind, StmtKind::Let { name: n, init: Some(_), .. } if n == name);
        if let Some(i) = body.iter().position(starts) {
            self.lock(body, i + 1, place, new);
            return true;
        }
        let mut found = false;
        for s in body {
            let element = matches!(&s.kind, StmtKind::Each { name: n, .. } if n == name);
            own_bodies(s, &mut |b| {
                if element && !found {
                    self.lock(b, 0, place, new);
                    found = true;
                }
                found = found || self.within(b, place, name, new);
            });
        }
        found
    }

    /// `let new = guard.lock(place);` at the position, for the statements after it.
    fn lock(&mut self, body: &mut Vec<Stmt>, at: usize, place: &Expr, new: &str) {
        let Type::Guarded(ty) = place.ty.clone() else { unreachable!("it is behind a lock") };
        for s in &mut body[at..] {
            rewrite_stmt(s, &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind
                    && name == LOCK
                    && same_place(&args[0], place)
                {
                    e.kind = ExprKind::Local(new.to_string());
                }
            });
        }
        let line = place.line;
        let mut place = place.clone();
        rewrite(&mut place, &mut |e| {
            self.next += 1;
            e.id = self.next - 1;
        });
        let init = Some(self.make((*ty).clone(), line, ExprKind::Op(LOCK.into(), vec![place])));
        body.insert(at, Stmt { line, kind: StmtKind::Let { name: new.to_string(), ty: *ty, init } });
    }

    /// Whether threads can wait for one another's locks for ever.
    fn goes_round(&self) -> bool {
        self.after.keys().any(|from| {
            let mut seen = BTreeSet::new();
            let mut open = vec![*from];
            while let Some(n) = open.pop() {
                for next in self.after.get(&n).into_iter().flatten() {
                    if next == from {
                        return true;
                    }
                    if seen.insert(*next) {
                        open.push(*next);
                    }
                }
            }
            false
        })
    }
}

/// What a field of the type has before it is given anything.
pub fn first_value(ty: &Type) -> ExprKind {
    match ty {
        Type::Bool => ExprKind::Bool(false),
        Type::Char => ExprKind::Char(0),
        t if t.is_float() => ExprKind::Float("0.0".into()),
        t if t.is_number() => ExprKind::Int(0),
        _ => ExprKind::Null,
    }
}

/// Forgets which blocks go together: no two threads run them.
pub fn unmark(p: &mut Closed) {
    fn go(body: &mut Vec<Stmt>) {
        body.retain(|s| !is_mark(s));
        for s in body {
            own_bodies(s, &mut go);
            inner_bodies(s, &mut go);
        }
    }
    p.methods.values_mut().filter_map(|m| m.body.as_mut()).for_each(go);
}

/// Whether `e` takes a lock: a local that begins with it stands for what is behind the lock.
pub fn is_lock(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, _) if name == LOCK)
}

/// Whether the statement says so of the block that it begins.
pub fn is_mark(s: &Stmt) -> bool {
    matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Op(name, _), .. }) if name == MARK)
}

/// The local that a path of fields begins at, or the object that the method belongs to.
fn base(place: &Expr) -> Option<String> {
    match &place.kind {
        ExprKind::Local(n) => Some(n.clone()),
        ExprKind::This => Some("this".into()),
        ExprKind::Field { obj, .. } => base(obj),
        _ => None,
    }
}

/// Whether the place is found by names alone.
fn steady(place: &Expr) -> bool {
    matches!(place.kind, ExprKind::Static { .. }) || base(place).is_some()
}

fn last(place: &Expr) -> String {
    match &place.kind {
        ExprKind::Local(n) | ExprKind::Field { name: n, .. } | ExprKind::Static { name: n, .. } => n.clone(),
        _ => String::new(),
    }
}

/// Whether the loop changes a local that its condition asks for.
fn steps_on(s: &Stmt) -> bool {
    let StmtKind::Loop { cond: Some(c), update, body, .. } = &s.kind else { return false };
    let mut asked = HashSet::new();
    walk_expr(
        c,
        &mut |e| asked.extend(if let ExprKind::Local(n) = &e.kind { Some(n) } else { None }),
        &mut |_| {},
    );
    let mut found = false;
    let mut look = |e: &Expr| {
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
            && let ExprKind::Local(n) = &target.kind
        {
            found |= asked.contains(n);
        }
    };
    walk(update, &mut look, &mut |_| {});
    walk(body, &mut look, &mut |_| {});
    found
}

fn refuse(failed: &mut Option<&'static str>, bad: bool, why: &'static str) {
    if bad {
        failed.get_or_insert(why);
    }
}
