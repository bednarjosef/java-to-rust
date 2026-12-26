//! What is there however the program runs. Java fails where something is missing that it needs, and
//! a program can catch that; but where only what is there ever gets, nothing is missing: in a field
//! that each constructor gives an object before anything can look at it, a parameter that no call
//! leaves out, what a method gives back.

use crate::dissolve::{Targets, each_expr, is_fixed, made_empty};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

type Fields = HashSet<(String, String)>;

/// Forgets that the program needs what it always has, and does not ask whether it is there.
pub fn always(p: &mut Closed) {
    let mut known = Known::new(p);
    while known.lose(p) {}
    if known.answer(p) {
        crate::simplify::simplify(p);
    }
    if p.needed.is_empty() {
        return;
    }
    if stop_at_nothing(p) {
        crate::simplify::simplify(p);
    }
    let mut sure: HashSet<ExprId> = HashSet::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let locals = known.locals(k, m);
        let mut look = |e: &Expr| {
            if p.needed.contains(&e.id) && known.is_there(e, &locals) {
                sure.insert(e.id);
            }
        };
        walk(body, &mut look, &mut |_| {});
    }
    // `Objects.requireNonNull(x)`, too.
    let mut tested: HashSet<ExprId> = HashSet::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let locals = known.locals(k, m);
        let mut look = |e: &Expr| {
            if let ExprKind::Op(name, args) = &e.kind
                && name == "non_null"
                && e.id > 0
                && args[1..].iter().all(pure)
                && known.is_there(&args[0], &locals)
            {
                tested.insert(e.id);
            }
        };
        walk(body, &mut look, &mut |_| {});
    }
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| {
            if tested.contains(&e.id)
                && let ExprKind::Op(name, args) = &mut e.kind
                && name == "non_null"
            {
                *e = args.swap_remove(0);
            }
        });
    }
    p.needed.retain(|id| !sure.contains(id));
}

/// What is taken to be always there until something shows that it is not.
struct Known {
    fields: Fields,
    params: HashSet<(MethodKey, usize)>,
    results: HashSet<MethodKey>,
    targets: Targets,
}

impl Known {
    fn new(p: &Closed) -> Known {
        let targets = Targets::new(p);
        // A function that a value stands for says nothing of itself here.
        let mut functions: HashSet<&str> = HashSet::new();
        // What nothing in the program calls can be the library's to call.
        let mut called: HashSet<MethodKey> = HashSet::new();
        each_expr(p, &mut |e| {
            called.extend(targets.of(e));
            if let (ExprKind::Lambda { .. }, Type::Class(c, _)) = (&e.kind, &e.ty) {
                functions.insert(c);
            }
        });
        // So does what makes the constants of an enum, and a constructor that another one hands on to.
        called.extend(constants(p).map(|(k, _)| k));
        for m in p.methods.values() {
            walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
                called.extend(handed_on(s).map(|(k, _)| k));
            });
        }
        let function = |k: &MethodKey| functions.iter().any(|f| p.extends(f, &k.0));
        let mut params = HashSet::new();
        let mut results = HashSet::new();
        for (k, m) in &p.methods {
            if m.body.is_none() || is_fixed(p, k) {
                continue;
            }
            if called.contains(k) {
                let objects = (0..m.params.len()).filter(|i| !m.params[*i].ty.is_prim());
                params.extend(objects.map(|i| (k.clone(), i)));
            }
            if m.kind != MethodKind::Ctor && !function(k) {
                results.insert(k.clone());
            }
        }
        Known { fields: fields(p), params, results, targets }
    }

    /// Whether the value is an object in any case.
    fn is_there(&self, e: &Expr, locals: &HashSet<&str>) -> bool {
        match &e.kind {
            ExprKind::This
            | ExprKind::New { .. }
            | ExprKind::NewArray(_)
            | ExprKind::Items(_)
            | ExprKind::Str(_)
            | ExprKind::Concat(_)
            | ExprKind::Enum { .. }
            | ExprKind::Lambda { .. } => true,
            ExprKind::Op(name, _) => made_empty(name),
            ExprKind::Cast(of) => of.ty.is_prim() || self.is_there(of, locals),
            ExprKind::Cond { t, e, .. } => self.is_there(t, locals) && self.is_there(e, locals),
            ExprKind::Local(n) => locals.contains(n.as_str()),
            ExprKind::Field { class, name, .. } => self.fields.contains(&(class.clone(), name.clone())),
            ExprKind::Call { .. } => {
                let to = self.targets.of(e);
                !to.is_empty() && to.iter().all(|k| self.results.contains(k))
            }
            _ => e.ty.is_prim(),
        }
    }

    /// The locals of the method that have something in them.
    fn locals<'a>(&self, k: &MethodKey, m: &'a Method) -> HashSet<&'a str> {
        let body = m.body.as_deref().unwrap_or_default();
        let given = m.params.iter().enumerate().filter(|(i, _)| self.params.contains(&(k.clone(), *i)));
        let mut out: HashSet<&str> = given.map(|(_, q)| q.name.as_str()).collect();
        let mut values: Vec<(&str, &Expr)> = Vec::new();
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { name, init, .. } => {
                out.insert(name);
                values.extend(init.iter().map(|e| (name.as_str(), e)));
            }
            StmtKind::Try { catches, .. } => out.extend(catches.iter().map(|c| c.name.as_str())),
            _ => {}
        });
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, value } = &e.kind
                    && let ExprKind::Local(n) = &target.kind
                {
                    values.push((n, value));
                }
            },
            &mut |_| {},
        );
        // What one of its values may leave missing is not there, nor is what gets its value from that.
        loop {
            let lost = values.iter().find(|(n, e)| out.contains(n) && !self.is_there(e, &out));
            let Some((name, _)) = lost else { return out };
            out.remove(*name);
        }
    }

    /// Answers the questions whether something is missing that never is; says whether there were any.
    fn answer(&self, p: &mut Closed) -> bool {
        let mut asked: HashMap<MethodKey, HashSet<Place>> = HashMap::new();
        for (k, m) in &p.methods {
            let Some(body) = &m.body else { continue };
            let mut found: Vec<&Expr> = Vec::new();
            walk(body, &mut |e| found.extend(asks(e)), &mut |_| {});
            if found.is_empty() {
                continue;
            }
            let locals = self.locals(k, m);
            let there: HashSet<Place> =
                found.iter().filter(|e| self.is_there(e, &locals)).filter_map(|e| place(e)).collect();
            if !there.is_empty() {
                asked.insert(k.clone(), there);
            }
        }
        for (k, places) in &asked {
            let body = p.methods.get_mut(k).and_then(|m| m.body.as_mut()).expect("it asks for something");
            rewrite_stmts(body, &mut |e| {
                let there = asks(e).and_then(place).is_some_and(|of| places.contains(&of));
                if there && let ExprKind::Binary { op, .. } = &e.kind {
                    e.kind = ExprKind::Bool(*op == BinOp::Ne);
                }
            });
        }
        !asked.is_empty()
    }

    /// Drops what something in the program shows to be missing at times; says whether there was any.
    fn lose(&mut self, p: &Closed) -> bool {
        let mut fields = Vec::new();
        let mut params = Vec::new();
        let mut results = Vec::new();
        let mut made: Vec<(MethodKey, usize)> = Vec::new();
        let mut look = |e: &Expr, locals: &HashSet<&str>| {
            let args = match &e.kind {
                ExprKind::Assign { target, value } => {
                    if let ExprKind::Field { class, name, .. } = &target.kind
                        && !self.is_there(value, locals)
                    {
                        fields.push((class.clone(), name.clone()));
                    }
                    return;
                }
                ExprKind::Call { args, .. } | ExprKind::New { args, .. } => args,
                _ => return,
            };
            for k in self.targets.of(e) {
                let missing = (0..args.len()).filter(|i| !self.is_there(&args[*i], locals));
                params.extend(missing.map(|i| (k.clone(), i)));
            }
        };
        let none = HashSet::new();
        for s in &p.statics {
            s.init.iter().for_each(|e| walk_expr(e, &mut |e| look(e, &none), &mut |_| {}));
        }
        let missing = |args: &[Expr], locals: &HashSet<&str>| -> Vec<usize> {
            (0..args.len()).filter(|i| !self.is_there(&args[*i], locals)).collect()
        };
        for (k, args) in constants(p) {
            args.iter().for_each(|e| walk_expr(e, &mut |e| look(e, &none), &mut |_| {}));
            made.extend(missing(args, &none).into_iter().map(|i| (k.clone(), i)));
        }
        for (k, m) in &p.methods {
            let Some(body) = &m.body else { continue };
            let locals = self.locals(k, m);
            walk(body, &mut |e| look(e, &locals), &mut |s| {
                if let Some((k, args)) = handed_on(s) {
                    made.extend(missing(args, &locals).into_iter().map(|i| (k.clone(), i)));
                }
            });
            if self.results.contains(k) && !returns(body, &mut |e| self.is_there(e, &locals)) {
                results.push(k.clone());
            }
        }
        let mut changed = false;
        fields.iter().for_each(|f| changed |= self.fields.remove(f));
        params.iter().chain(&made).for_each(|q| changed |= self.params.remove(q));
        results.iter().for_each(|k| changed |= self.results.remove(k));
        changed
    }
}

/// The constructors that make the constants of enums, with what each constant gives them.
fn constants(p: &Closed) -> impl Iterator<Item = (MethodKey, &[Expr])> {
    p.classes.iter().flat_map(|(class, c)| {
        c.constants.iter().flat_map(move |of| {
            let classes = [Some(class), of.class.as_ref()].into_iter().flatten();
            classes.map(|c| ((c.clone(), of.ctor.clone()), of.args.as_slice()))
        })
    })
}

/// The constructor that this one hands on to, and what that one gets.
fn handed_on(s: &Stmt) -> Option<(MethodKey, &[Expr])> {
    match &s.kind {
        StmtKind::Construct { on: Type::Class(c, _), ctor, args } => Some(((c.clone(), ctor.clone()), args)),
        _ => None,
    }
}

/// A name or a field of an object with a name.
type Place = Vec<String>;

fn place(e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::This => Some(vec!["this".into()]),
        ExprKind::Local(n) => Some(vec![n.clone()]),
        ExprKind::Field { obj, class, name } => {
            let mut of = place(obj)?;
            of.extend([class.clone(), name.clone()]);
            Some(of)
        }
        _ => None,
    }
}

/// What the expression asks for being missing or there.
fn asks(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => match (&l.kind, &r.kind) {
            (ExprKind::Null, _) => Some(r),
            (_, ExprKind::Null) => Some(l),
            _ => None,
        },
        _ => None,
    }
}

/// Whether all that the method itself gives back is of a kind.
fn returns(body: &[Stmt], ok: &mut dyn FnMut(&Expr) -> bool) -> bool {
    body.iter().all(|s| match &s.kind {
        StmtKind::Return(Some(e)) => ok(e),
        StmtKind::If { t, e, .. } => returns(t, ok) && returns(e, ok),
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => returns(body, ok),
        StmtKind::Try { body, catches, last, .. } => {
            returns(body, ok) && catches.iter().all(|c| returns(&c.body, ok)) && returns(last, ok)
        }
        _ => {
            let mut all = true;
            // A switch gives back what one of its arms does.
            walk(std::slice::from_ref(s), &mut |_| {}, &mut |s| {
                if let StmtKind::Return(Some(e)) = &s.kind {
                    all &= ok(e);
                }
            });
            all
        }
    })
}

/// The fields that each constructor gives an object something in.
fn fields(p: &Closed) -> Fields {
    let mut made: HashMap<&str, Fields> = HashMap::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let mut gets = Fields::new();
        first_values(m.body.as_deref().unwrap_or_default(), &mut gets);
        match made.get_mut(k.0.as_str()) {
            Some(all) => all.retain(|f| gets.contains(f)),
            None => _ = made.insert(&k.0, gets),
        }
    }
    let mut out: Fields = made.values().flatten().cloned().collect();
    out.retain(|place| {
        let mut of = p.created.iter().filter(|c| p.extends(c, &place.0));
        of.all(|c| made.get(c.as_str()).is_some_and(|gets| gets.contains(place)))
    });
    out
}

/// The fields that a constructor gives the object before anything else sees it; says whether it
/// goes on that way.
fn first_values(body: &[Stmt], out: &mut Fields) -> bool {
    body.iter().all(|s| match &s.kind {
        StmtKind::Block(b) => first_values(b, out),
        StmtKind::Try { resources, body, catches, .. }
            if resources.is_empty()
                && catches
                    .iter()
                    .all(|c| matches!(c.body.last().map(|s| &s.kind), Some(StmtKind::Throw(_)))) =>
        {
            first_values(body, out)
        }
        kind => {
            if shows_itself(s) || !returns(std::slice::from_ref(s), &mut |_| false) || ends(s) {
                return false;
            }
            if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = kind
                && let ExprKind::Field { obj, class, name } = &target.kind
                && matches!(obj.kind, ExprKind::This)
            {
                out.insert((class.clone(), name.clone()));
            }
            true
        }
    })
}

/// Whether the statement does more with the object than ask its fields and give it some.
fn shows_itself(s: &Stmt) -> bool {
    let (mut all, mut parts) = (0, 0);
    let mut look = |e: &Expr| match &e.kind {
        ExprKind::This => all += 1,
        ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This) => parts += 1,
        _ => {}
    };
    walk(std::slice::from_ref(s), &mut look, &mut |_| {});
    all > parts || matches!(s.kind, StmtKind::Construct { .. })
}

/// Whether the constructor can end there.
fn ends(s: &Stmt) -> bool {
    let mut found = false;
    walk(std::slice::from_ref(s), &mut |_| {}, &mut |s| found |= matches!(s.kind, StmtKind::Return(_)));
    found
}

/// `copy(null, 0, to, 0, 8);`: all that a statement does is to fail, where a field that is never
/// given anything stood for what it needs. Nothing after it runs.
pub fn stop_at_nothing(p: &mut Closed) -> bool {
    let mut gone: HashSet<ExprId> = HashSet::new();
    each_expr(p, &mut |e| {
        if matches!(e.kind, ExprKind::Null) && p.needed.contains(&e.id) {
            gone.insert(e.id);
        }
    });
    if gone.is_empty() {
        return false;
    }
    let mut any = false;
    for m in p.methods.values_mut() {
        if let Some(body) = &mut m.body {
            any |= stop(body, &gone);
        }
    }
    any
}

/// Ends each list of statements at one that surely needs something of `gone`.
pub fn stop(body: &mut Vec<Stmt>, gone: &HashSet<ExprId>) -> bool {
    let mut any = false;
    for i in 0..body.len() {
        let s = &mut body[i];
        let e = match &s.kind {
            StmtKind::Let { init: Some(e), .. } | StmtKind::Expr(e) | StmtKind::Return(Some(e)) => Some(e),
            _ => None,
        };
        if e.is_some_and(|e| fails(e, gone)) {
            let missing = Expr { id: 0, ty: Type::Null, line: s.line, kind: ExprKind::Null };
            let kind = ExprKind::Op("non_null".into(), vec![missing]);
            s.kind = StmtKind::Throw(Expr { id: 0, ty: Type::Null, line: s.line, kind });
            body.truncate(i + 1);
            return true;
        }
        own_bodies(s, &mut |b| any |= stop(b, gone));
        inner_bodies(s, &mut |b| any |= stop(b, gone));
    }
    any
}

/// Whether something that the expression surely needs is missing, before anything else happens.
fn fails(e: &Expr, gone: &HashSet<ExprId>) -> bool {
    if gone.contains(&e.id) {
        return true;
    }
    let mut parts: Vec<&Expr> = Vec::new();
    match &e.kind {
        ExprKind::Logic { l, .. } => parts.push(l),
        ExprKind::Cond { c, .. } => parts.push(c),
        ExprKind::Lambda { .. } | ExprKind::Match { .. } => {}
        _ => children(e, &mut |part| parts.push(part), &mut |_| {}),
    }
    parts.iter().any(|part| fails(part, gone)) && parts.iter().all(|part| pure(part) || fails(part, gone))
}
