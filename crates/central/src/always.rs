//! What is there however the program runs. Java fails where something is missing that it needs, and
//! a program can catch that; but where only what is there ever gets, nothing is missing: in a field
//! that each constructor gives an object before anything can look at it, a parameter that no call
//! leaves out, what a method gives back.

use crate::dissolve::{Targets, each_expr, given_again, is_fixed, made_empty};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

type Fields = HashSet<(String, String)>;

/// Forgets that the program needs what it always has.
pub fn always(p: &mut Closed) {
    if p.needed.is_empty() {
        return;
    }
    let mut known = Known::new(p);
    while known.lose(p) {}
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
    /// The names that a method gives another value.
    again: HashMap<MethodKey, HashSet<String>>,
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
        // Nothing looks at what constructors give each other, nor at that of the constants of enums.
        let mut drop = |class: &str, ctor: &str, args: &[Expr]| {
            let k = (class.to_string(), ctor.to_string());
            (0..args.len()).for_each(|i| _ = params.remove(&(k.clone(), i)));
        };
        for (class, c) in &p.classes {
            c.constants.iter().for_each(|of| drop(of.class.as_ref().unwrap_or(class), &of.ctor, &of.args));
        }
        for m in p.methods.values() {
            walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, args } = &s.kind {
                    drop(c, ctor, args);
                }
            });
        }
        let again = p.methods.iter().filter_map(|(k, m)| Some((k.clone(), given_again(m.body.as_ref()?))));
        Known { fields: fields(p), params, results, targets, again: again.collect() }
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
        let again = &self.again[k];
        let given = m.params.iter().enumerate().filter(|(i, _)| self.params.contains(&(k.clone(), *i)));
        let mut out: HashSet<&str> = given.map(|(_, q)| q.name.as_str()).collect();
        out.retain(|n| !again.contains(*n));
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } if !again.contains(name) && self.is_there(e, &out) => {
                out.insert(name);
            }
            StmtKind::Try { catches, .. } => {
                out.extend(catches.iter().map(|c| c.name.as_str()).filter(|n| !again.contains(*n)));
            }
            _ => {}
        });
        out
    }

    /// Drops what something in the program shows to be missing at times; says whether there was any.
    fn lose(&mut self, p: &Closed) -> bool {
        let mut fields = Vec::new();
        let mut params = Vec::new();
        let mut results = Vec::new();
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
        for of in p.classes.values().flat_map(|c| &c.constants) {
            of.args.iter().for_each(|e| walk_expr(e, &mut |e| look(e, &none), &mut |_| {}));
        }
        for (k, m) in &p.methods {
            let Some(body) = &m.body else { continue };
            let locals = self.locals(k, m);
            walk(body, &mut |e| look(e, &locals), &mut |_| {});
            if self.results.contains(k) && !returns(body, &mut |e| self.is_there(e, &locals)) {
                results.push(k.clone());
            }
        }
        let mut changed = false;
        fields.iter().for_each(|f| changed |= self.fields.remove(f));
        params.iter().for_each(|q| changed |= self.params.remove(q));
        results.iter().for_each(|k| changed |= self.results.remove(k));
        changed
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
