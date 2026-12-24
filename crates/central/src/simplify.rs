//! What the types of the closed program already decide: a test whose answer no object can change, a
//! branch that is never taken, a shortcut that only repeats what follows it, code after the end.
//! Then the methods that nothing calls any more go.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::BTreeSet;

pub fn simplify(p: &mut Closed) {
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        rewrite_stmts(&mut body, &mut |e| expr(p, k.1 == "equals/1", e));
        chains(&mut body);
        stmts(&mut body);
        Casts { p, known: Vec::new(), there: None, checks: Vec::new() }.stmts(&mut body);
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    let mut next = p.exprs;
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if e.id == 0 {
                next += 1;
                e.id = next;
            }
        });
    }
    p.exprs = next + 1;
    prune(p);
}

/// `text.insert(0, "a").append("b").reverse()` on a text that has a name: each change becomes a
/// statement of its own. Chains that only append stay whole: they are one `write!`.
fn chains(body: &mut Vec<Stmt>) {
    let mut out = Vec::with_capacity(body.len());
    for mut s in std::mem::take(body) {
        let mut before = Vec::new();
        match &mut s.kind {
            StmtKind::Let { init: Some(e), .. }
            | StmtKind::Return(Some(e))
            | StmtKind::Expr(e)
            | StmtKind::Throw(e)
            | StmtKind::Yield(e) => first_chain(e, &mut before),
            StmtKind::If { c, t, e } => {
                first_chain(c, &mut before);
                chains(t);
                chains(e);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => chains(body),
            StmtKind::Try { body, catches, last, .. } => {
                chains(body);
                catches.iter_mut().for_each(|c| chains(&mut c.body));
                chains(last);
            }
            _ => {}
        }
        rewrite_stmt(&mut s, &mut |e| match &mut e.kind {
            ExprKind::Lambda { body, .. } => chains(body),
            ExprKind::Match { arms, .. } => arms.iter_mut().for_each(|a| chains(&mut a.body)),
            _ => {}
        });
        out.extend(before);
        // What is left of a chain that was all of its statement.
        if !matches!(&s.kind, StmtKind::Expr(e) if pure(e) && !matches!(e.kind, ExprKind::Assign { .. })) {
            out.push(s);
        }
    }
    *body = out;
}

/// Takes the changes out of the chain that `e` starts with, if there is one.
fn first_chain(e: &mut Expr, before: &mut Vec<Stmt>) {
    let changes = |e: &Expr| {
        matches!(&e.kind, ExprKind::Op(name, _) if matches!(name.as_str(),
            "sb.push" | "sb.push_range" | "sb.insert" | "sb.reverse" | "sb.delete" | "sb.delete_at" | "sb.replace"))
    };
    if !changes(e) {
        let mut first = None;
        children_mut(e, &mut |x| first = first.or(Some(std::ptr::from_mut(x))), &mut |_| {});
        if let Some(x) = first {
            // SAFETY: a part of `e`, which nothing else looks at.
            first_chain(unsafe { &mut *x }, before);
        }
        return;
    }
    let (mut root, mut links, mut plain) = (&*e, 0, true);
    while changes(root) {
        let ExprKind::Op(name, args) = &root.kind else { return };
        plain &= name.starts_with("sb.push");
        links += 1;
        root = &args[0];
    }
    if plain || links < 2 || !pure(root) || matches!(root.kind, ExprKind::Null | ExprKind::Str(_)) {
        return;
    }
    let root = root.clone();
    let mut steps = Vec::new();
    let mut at = std::mem::replace(e, root.clone());
    while changes(&at) {
        let ExprKind::Op(_, args) = &mut at.kind else { return };
        let inner = std::mem::replace(&mut args[0], root.clone());
        steps.push(Stmt { line: at.line, kind: StmtKind::Expr(at) });
        at = inner;
    }
    before.extend(steps.into_iter().rev());
}

/// A cast that a test before it proves is no more than a name for the object. One that nothing
/// proves becomes the test that Java makes, before the statement it is in.
struct Casts<'a> {
    p: &'a Closed,
    /// The locals whose class is known here, and the class.
    known: Vec<(String, String)>,
    /// The local that is not missing here, by the test of the expression around.
    there: Option<String>,
    checks: Vec<Stmt>,
}

impl Casts<'_> {
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        let before = self.known.len();
        let mut out = Vec::with_capacity(body.len());
        for mut s in std::mem::take(body) {
            let outer = std::mem::take(&mut self.checks);
            let mut after = Vec::new();
            match &mut s.kind {
                StmtKind::If { c, t, e } => {
                    self.expr(c, true);
                    let (yes, no) = (proves(c, true), proves(c, false));
                    self.under(yes.clone(), |s| s.stmts(t));
                    self.under(no.clone(), |s| s.stmts(e));
                    if t.last().is_some_and(ends) {
                        after = no;
                    } else if e.last().is_some_and(ends) {
                        after = yes;
                    }
                }
                StmtKind::Loop { cond, update, body, .. } => {
                    self.forget(body);
                    self.forget(update);
                    let mut yes = Vec::new();
                    if let Some(c) = cond {
                        self.expr(c, false);
                        yes = proves(c, true);
                    }
                    self.under(yes, |s| s.stmts(body));
                    self.stmts(update);
                }
                StmtKind::Each { over, body, .. } => {
                    self.expr(over, true);
                    self.forget(body);
                    self.stmts(body);
                }
                StmtKind::Let { init, .. } => init.iter_mut().for_each(|e| self.expr(e, true)),
                StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => self.expr(e, true),
                StmtKind::Return(e) => e.iter_mut().for_each(|e| self.expr(e, true)),
                StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => self.stmts(b),
                StmtKind::Try { resources, body, catches, last } => {
                    for r in resources {
                        self.expr(&mut r.init, false);
                    }
                    self.stmts(body);
                    catches.iter_mut().for_each(|c| self.stmts(&mut c.body));
                    self.stmts(last);
                }
                StmtKind::Construct { args, .. } => args.iter_mut().for_each(|e| self.expr(e, true)),
                StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
            }
            out.extend(std::mem::replace(&mut self.checks, outer));
            self.forget(std::slice::from_ref(&s));
            self.known.extend(after);
            out.push(s);
        }
        self.known.truncate(before);
        *body = out;
    }

    fn under(&mut self, known: Vec<(String, String)>, f: impl FnOnce(&mut Self)) {
        let before = self.known.len();
        self.known.extend(known);
        f(self);
        self.known.truncate(before);
    }

    fn forget(&mut self, body: &[Stmt]) {
        for k in &mut self.known {
            if crate::specialize::assigns(body, &k.0) {
                k.1.clear();
            }
        }
    }

    /// `first`: nothing with an effect runs before the expression in its statement.
    fn expr(&mut self, e: &mut Expr, first: bool) {
        match &mut e.kind {
            ExprKind::Logic { and, l, r } => {
                self.expr(l, first);
                let yes = proves(l, *and);
                return self.under(yes, |s| s.expr(r, false));
            }
            ExprKind::Cond { c, t, e } => {
                self.expr(c, first);
                let (yes, no) = (proves(c, true), proves(c, false));
                self.under(yes, |s| s.expr(t, false));
                let there = match (&c.kind, &t.kind) {
                    (ExprKind::Binary { op: BinOp::Eq, l, r }, ExprKind::Null) if first => {
                        match (&l.kind, &r.kind) {
                            (ExprKind::Local(n), ExprKind::Null) => Some(n.clone()),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let outer = std::mem::replace(&mut self.there, there);
                self.under(no, |s| s.expr(e, false));
                self.there = outer;
                return;
            }
            _ => {}
        }
        let mut parts = Vec::new();
        let mut bodies = Vec::new();
        children_mut(e, &mut |e| parts.push(std::ptr::from_mut(e)), &mut |b| {
            bodies.push(std::ptr::from_mut(b))
        });
        for x in parts {
            // SAFETY: the parts of `e` are apart from one another, and nothing else looks at them.
            self.expr(unsafe { &mut *x }, first);
        }
        for b in bodies {
            // SAFETY: as above.
            self.stmts(unsafe { &mut *b });
        }
        let ExprKind::Cast(inner) = &mut e.kind else { return };
        let (Type::Class(from, _), Type::Class(to, _)) = (&inner.ty, &e.ty) else { return };
        let made: Vec<&String> = self.p.created.iter().filter(|c| self.p.extends(c, from)).collect();
        let sure = made.iter().all(|c| self.p.extends(c, to));
        let local = if let ExprKind::Local(n) = &inner.kind { Some(n.clone()) } else { None };
        let proved =
            local.as_ref().is_some_and(|n| self.known.iter().any(|(k, c)| k == n && self.p.extends(c, to)));
        if !sure && !proved {
            // What takes the value out of a member of a union fails there if it is another.
            if self.p.classes.get(to).is_some_and(|c| c.source.is_some()) && !caught(self.p, "Cast") {
                return;
            }
            let first = first || local.is_some() && local == self.there;
            let (Some(n), true, Some(class)) = (&local, first, self.p.failures.get("Cast")) else { return };
            self.checks.extend(self.check(n, &inner.ty, to, class, e.line));
            self.known.push((n.clone(), to_class(&e.ty)));
        }
        let ty = e.ty.clone();
        let mut inner =
            std::mem::replace(inner.as_mut(), Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null });
        inner.ty = ty;
        *e = inner;
    }

    /// The test that Java makes when the object in the local `n` is taken for a `to`.
    fn check(&self, n: &str, from: &Type, to: &str, class: &str, line: u32) -> Vec<Stmt> {
        let Type::Class(above, _) = from else { return Vec::new() };
        let make = |ty: Type, kind| Expr { id: 0, ty, line, kind };
        let it = || make(from.clone(), ExprKind::Local(n.to_string()));
        let is = |class: &str| {
            let class = Type::Class(class.to_string(), Vec::new());
            make(Type::Bool, ExprKind::Is { e: Box::new(it()), class })
        };
        let logic = |and, l, r| make(Type::Bool, ExprKind::Logic { and, l: Box::new(l), r: Box::new(r) });
        let source = |c: &str| self.p.classes[c].source.clone().unwrap_or_else(|| c.to_string());
        let library = |c: &str| source(c).starts_with("java.");
        let wrong: Vec<&String> =
            self.p.created.iter().filter(|c| self.p.extends(c, above) && !self.p.extends(c, to)).collect();
        let target = binary(&source(to));
        let text = |t: String| make(Type::Str, ExprKind::Str(t));
        let (own, others): (Vec<&String>, Vec<&String>) = wrong.into_iter().partition(|c| !library(c));
        let mixed = !own.is_empty() && !others.is_empty();
        let mut out = Vec::new();
        for (side, from_library) in [(own, false), (others, true)] {
            if side.is_empty() {
                continue;
            }
            let of = make(Type::Any, ExprKind::Op("class_of".into(), vec![it()]));
            let name = make(Type::Str, ExprKind::Op("class.full_name".into(), vec![of]));
            let module = |library| {
                if library {
                    "module java.base of loader 'bootstrap'"
                } else {
                    "unnamed module of loader 'app'"
                }
            };
            let where_ = if from_library == library(to) {
                format!(" and {target} are in {})", module(from_library))
            } else {
                format!(" is in {}; {target} is in {})", module(from_library), module(library(to)))
            };
            let message = ExprKind::Concat(vec![
                text("class ".into()),
                name.clone(),
                text(format!(" cannot be cast to class {target} (")),
                name,
                text(where_),
            ]);
            let error = make(
                Type::Class(class.to_string(), Vec::new()),
                ExprKind::New { ctor: "library".into(), args: vec![make(Type::Str, message)] },
            );
            let c = if mixed {
                let tests = side.iter().map(|c| is(c));
                tests.reduce(|l, r| logic(false, l, r)).expect("some class")
            } else {
                let null = make(Type::Null, ExprKind::Null);
                let kind = ExprKind::Binary { op: BinOp::Ne, l: Box::new(it()), r: Box::new(null) };
                let not = make(Type::Bool, ExprKind::Unary { op: UnOp::Not, e: Box::new(is(to)) });
                logic(true, make(Type::Bool, kind), not)
            };
            let throw = Stmt { line, kind: StmtKind::Throw(error) };
            out.push(Stmt { line, kind: StmtKind::If { c, t: vec![throw], e: Vec::new() } });
        }
        out
    }
}

/// Whether something in the program catches the failure that Core calls `name`.
pub fn caught(p: &Closed, name: &str) -> bool {
    let Some(class) = p.failures.get(name) else { return true };
    let mut found = false;
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches, last, .. } = &s.kind {
                found |= !last.is_empty()
                    || catches
                        .iter()
                        .flat_map(|c| &c.classes)
                        .any(|c| p.extends(class, c) || p.extends(c, class));
            }
        });
    }
    found
}

fn to_class(t: &Type) -> String {
    if let Type::Class(c, _) = t { c.clone() } else { String::new() }
}

/// The JVM's name of a class: `$` between a class and one inside of it.
pub fn binary(name: &str) -> String {
    let name = name.split('<').next().unwrap_or(name);
    let mut out = String::new();
    let mut inside = false;
    for part in name.split('.') {
        if !out.is_empty() {
            out.push(if inside { '$' } else { '.' });
        }
        inside |= part.starts_with(char::is_uppercase);
        out.push_str(part);
    }
    out
}

/// The classes of locals that `c` being `is` proves.
fn proves(c: &Expr, is: bool) -> Vec<(String, String)> {
    match &c.kind {
        ExprKind::Is { e, class: Type::Class(c, _) } if is => {
            let e = if let ExprKind::Assign { value, .. } = &e.kind { value } else { e };
            if let ExprKind::Local(n) = &e.kind { vec![(n.clone(), c.clone())] } else { Vec::new() }
        }
        ExprKind::Logic { and, l, r } if *and == is => [proves(l, is), proves(r, is)].concat(),
        ExprKind::Unary { op: UnOp::Not, e } => proves(e, !is),
        _ => Vec::new(),
    }
}

/// Whether every object of type `t` is a `class`: `None` where that depends on the object.
fn is(p: &Closed, t: &Type, class: &Type) -> Option<bool> {
    let known = |n: &str| p.classes.contains_key(n);
    match (t, class) {
        (Type::Class(a, _), Type::Class(b, _)) if known(a) && known(b) => {
            let some = p.created.iter().any(|c| p.extends(c, a) && p.extends(c, b));
            if some { None } else { Some(false) }
        }
        (Type::Class(a, _), _) if known(a) && (solid(class) || matches!(class, Type::Array(_))) => {
            Some(false)
        }
        (_, Type::Class(b, _)) if known(b) && (solid(t) || matches!(t, Type::Array(_))) => Some(false),
        (a, b) if solid(a) && solid(b) && bare(a) != bare(b) => Some(false),
        _ => None,
    }
}

fn bare(t: &Type) -> &Type {
    match t {
        Type::Boxed(t) => t,
        t => t,
    }
}

/// A type that has values of its own kind only.
fn solid(t: &Type) -> bool {
    matches!(t, Type::Str | Type::Boxed(_) | Type::Builder) || t.is_prim()
}

fn pure(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Null | ExprKind::Str(_) | ExprKind::Bool(_) => true,
        ExprKind::Unary { op: UnOp::Not, e } => pure(e),
        ExprKind::Field { obj, .. } => pure(obj),
        ExprKind::Assign { target, value } => matches!(target.kind, ExprKind::Local(_)) && pure(value),
        ExprKind::Cast(e) => pure(e),
        _ => false,
    }
}

/// The only class of objects that `t` can have.
fn only<'a>(p: &'a Closed, t: &Type) -> Option<&'a String> {
    let Type::Class(n, _) = t else { return None };
    let mut made = p.created.iter().filter(|c| p.extends(c, n));
    let one = made.next()?;
    made.next().is_none().then_some(one)
}

fn expr(p: &Closed, equals: bool, e: &mut Expr) {
    let kind = match &mut e.kind {
        ExprKind::Is { e: of, class } if pure(of) => is(p, &of.ty, class).map(ExprKind::Bool),
        // Values of different kinds are never equal.
        ExprKind::Op(name, args)
            if name == "equals"
                && matches!(&args[..], [a, b] if a.ty != Type::Null && pure(a) && pure(b) && is(p, &a.ty, &b.ty) == Some(false)) =>
        {
            Some(ExprKind::Bool(false))
        }
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
            // Nothing but null has the type of a class that no object is made of.
            let never = |x: &Expr| {
                matches!(&x.ty, Type::Class(c, _) if p.classes.get(c).is_some_and(|c| c.kind != ClassKind::Exception)
                    && !p.created.iter().any(|m| p.extends(m, c)))
                    && pure(x)
            };
            let same = match (&l.kind, &r.kind) {
                (ExprKind::Null, _) if never(r) => Some(true),
                (_, ExprKind::Null) if never(l) => Some(true),
                // `if (this == other) return true;`, before a comparison that finds the same.
                (ExprKind::This, ExprKind::Local(_)) | (ExprKind::Local(_), ExprKind::This) if equals => {
                    Some(false)
                }
                (ExprKind::Op(a, x), ExprKind::Op(b, y))
                    if a == "class_of" && b == "class_of" && pure(&x[0]) && pure(&y[0]) =>
                {
                    match (only(p, &x[0].ty), only(p, &y[0].ty)) {
                        (Some(a), Some(b)) => Some(a == b),
                        _ => None,
                    }
                }
                _ => None,
            };
            same.map(|s| ExprKind::Bool(s == (*op == BinOp::Eq)))
        }
        ExprKind::Unary { op: UnOp::Not, e } => match e.kind {
            ExprKind::Bool(b) => Some(ExprKind::Bool(!b)),
            _ => None,
        },
        ExprKind::Logic { and, l, r } => match (&l.kind, &r.kind) {
            (ExprKind::Bool(b), _) if b == and => Some(std::mem::replace(&mut r.kind, ExprKind::Null)),
            (ExprKind::Bool(b), _) => Some(ExprKind::Bool(*b)),
            (_, ExprKind::Bool(b)) if b != and && pure(l) => Some(ExprKind::Bool(*b)),
            (_, ExprKind::Bool(b)) if b == and => Some(std::mem::replace(&mut l.kind, ExprKind::Null)),
            _ => None,
        },
        ExprKind::Cond { c, t, e } => match c.kind {
            ExprKind::Bool(true) => Some(std::mem::replace(&mut t.kind, ExprKind::Null)),
            ExprKind::Bool(false) => Some(std::mem::replace(&mut e.kind, ExprKind::Null)),
            _ => None,
        },
        ExprKind::Lambda { body, .. } => {
            stmts(body);
            None
        }
        ExprKind::Match { subject, arms } => {
            let on = &subject.ty;
            arms.retain(|a| {
                let never = |x: &Pat| matches!(x, Pat::Type { class, .. } | Pat::Record { class, .. } if is(p, on, class) == Some(false));
                a.pats.is_empty() || !a.pats.iter().all(never)
            });
            arms.iter_mut().for_each(|a| stmts(&mut a.body));
            None
        }
        _ => None,
    };
    if let Some(kind) = kind {
        e.kind = kind;
    }
}

/// Takes the branches whose condition is known, and drops what follows an end.
fn stmts(body: &mut Vec<Stmt>) {
    let mut out: Vec<Stmt> = Vec::with_capacity(body.len());
    for mut s in std::mem::take(body) {
        match &mut s.kind {
            StmtKind::If { c, t, e } => {
                stmts(t);
                stmts(e);
                if let ExprKind::Bool(b) = c.kind {
                    out.append(if b { t } else { e });
                    if out.last().is_some_and(ends) {
                        break;
                    }
                    continue;
                }
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                if let (Some(Expr { kind: ExprKind::Bool(false), .. }), false) = (&cond, *after) {
                    continue;
                }
                stmts(update);
                stmts(body);
            }
            StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => {
                stmts(body)
            }
            StmtKind::Try { body, catches, last, .. } => {
                stmts(body);
                catches.iter_mut().for_each(|c| stmts(&mut c.body));
                stmts(last);
            }
            StmtKind::Expr(Expr { kind: ExprKind::Bool(_), .. }) => continue,
            _ => {}
        }
        let end = ends(&s);
        out.push(s);
        if end {
            break;
        }
    }
    // A local that nothing gives a value or reads: what used it is gone.
    let unused: Vec<String> = out
        .iter()
        .filter_map(|s| match &s.kind {
            StmtKind::Let { name, init: None, .. } => Some(name.clone()),
            _ => None,
        })
        .filter(|n| {
            let mut found = false;
            walk(&out, &mut |e| found |= matches!(&e.kind, ExprKind::Local(x) if x == n), &mut |_| {});
            !found
        })
        .collect();
    out.retain(|s| !matches!(&s.kind, StmtKind::Let { name, init: None, .. } if unused.contains(name)));
    *body = out;
}

fn ends(s: &Stmt) -> bool {
    matches!(
        s.kind,
        StmtKind::Return(_)
            | StmtKind::Throw(_)
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Yield(_)
    )
}

/// Keeps the methods that can still run.
fn prune(p: &mut Closed) {
    let mut kept: BTreeSet<MethodKey> = BTreeSet::new();
    let mut work: Vec<MethodKey> = vec![p.entry.clone()];
    fn calls(p: &Closed, e: &Expr, work: &mut Vec<MethodKey>) {
        match &e.kind {
            ExprKind::Call { class, method, direct: true, .. } => {
                let owner = p.implementation(class, method).unwrap_or_else(|| class.clone());
                work.push((owner, method.clone()));
            }
            ExprKind::Call { class, method, .. } => {
                work.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty {
                    work.push((c.clone(), ctor.clone()));
                }
            }
            _ => {}
        }
    }
    for s in &p.statics {
        if let Some(e) = &s.init {
            walk_expr(e, &mut |e| calls(p, e, &mut work), &mut |_| {});
        }
    }
    for (name, c) in &p.classes {
        for k in &c.constants {
            work.push((name.clone(), k.ctor.clone()));
            for e in &k.args {
                walk_expr(e, &mut |e| calls(p, e, &mut work), &mut |_| {});
            }
        }
    }
    // What texts, comparisons and collections ask of an object.
    for c in &p.created {
        for m in ["toString/0", "equals/1", "hashCode/0", "compareTo/1"] {
            work.extend(p.implementation(c, m).map(|o| (o, m.to_string())));
        }
    }
    while let Some(k) = work.pop() {
        if !kept.insert(k.clone()) {
            continue;
        }
        if let Some(body) = p.methods.get(&k).and_then(|m| m.body.as_ref()) {
            walk(body, &mut |e| calls(p, e, &mut work), &mut |_| {});
        }
    }
    p.methods.retain(|k, m| kept.contains(k) || m.body.is_none());
}
