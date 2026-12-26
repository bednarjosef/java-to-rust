//! Fields that an object has no value for only until the first method that runs on it gives them one:
//!
//! ```text
//! Reader(String text) {                fn new(text: String) -> Reader {
//!     this.text = text;                    let mut reader = Reader { text, at: 0, kind: Kind::End };
//!     next();                              reader.next();
//! }                                        reader
//! ```
//!
//! `next` gives `kind` a value whichever way it goes, and nothing looks at the field before. What it
//! has until then nobody sees, so it can as well be a value like any other, and the field needs no
//! `Option`. An enum has the first constant that it is given at first, a text is empty.

use crate::dissolve::takes_fields;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::{self, targets};
use hashbrown::{HashMap, HashSet};

type Field = (String, String);

/// What code does with a field of an object.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    /// It gives it a value, however it goes on.
    Gives,
    /// It may not give it one, but does not look at it either.
    Nothing,
    /// It may look at the field before that, or show the object to somebody else.
    Looks,
    /// It does not go on.
    Ends,
}

use Does::*;

/// Such fields, with what they can have at first.
pub fn at_once(p: &Closed) -> HashMap<Field, ExprKind> {
    let mut out = HashMap::new();
    for (class, name, ty) in left_out(p) {
        let field = (class, name);
        let Some(first) = first_value(p, &field, &ty) else { continue };
        if never_seen(p, &field) {
            out.insert(field, first);
        }
    }
    out
}

/// Whether nobody sees any object without a value for the field.
pub fn never_seen(p: &Closed, field: &Field) -> bool {
    Code { p, field, known: HashMap::new(), out: false, yields: Vec::new() }.never_seen()
}

/// The fields for texts and constants that a constructor leaves without a value, and that only get
/// values that are there.
fn left_out(p: &Closed) -> Vec<(String, String, Type)> {
    let mut nulls: HashSet<Field> = HashSet::new();
    let mut given: HashSet<Field> = HashSet::new();
    for m in p.methods.values() {
        let mut look = |e: &Expr| {
            if let ExprKind::Assign { target, value } = &e.kind
                && let ExprKind::Field { class, name, .. } = &target.kind
            {
                let to = if matches!(value.kind, ExprKind::Null) { &mut nulls } else { &mut given };
                to.insert((class.clone(), name.clone()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    let mut out = Vec::new();
    for (class, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class) {
        let ctors = p.methods.iter().filter(|(k, m)| k.0 == *class && m.kind == MethodKind::Ctor);
        let fields: Vec<Vec<String>> = ctors
            .filter(|(k, _)| !takes_fields(&k.1))
            .map(|(_, m)| crate::construct::plan(m.body.as_deref().unwrap_or_default()).fields)
            .collect();
        for f in c.fields.iter().filter(|f| !f.is_static) {
            let key = (class.clone(), f.name.clone());
            let holds = match &f.ty {
                Type::Str => true,
                Type::Class(c, _) => p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Enum),
                _ => false,
            };
            let always = !fields.is_empty() && fields.iter().all(|all| all.contains(&f.name));
            if holds && !always && given.contains(&key) && !nulls.contains(&key) {
                out.push((key.0, key.1, f.ty.clone()));
            }
        }
    }
    out
}

/// No text, or the first constant that some method gives the field.
fn first_value(p: &Closed, field: &Field, ty: &Type) -> Option<ExprKind> {
    if *ty == Type::Str {
        return Some(ExprKind::Str(String::new()));
    }
    let mut first = None;
    for m in p.methods.values() {
        let mut look = |e: &Expr| {
            if let ExprKind::Assign { target, value } = &e.kind
                && matches!(&target.kind, ExprKind::Field { class, name, .. }
                    if *class == field.0 && *name == field.1)
                && matches!(value.kind, ExprKind::Enum { .. })
            {
                first.get_or_insert_with(|| value.kind.clone());
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    first
}

/// The object whose field it is about, by its name in the code; `None` is the one that a method runs on.
type On<'a> = Option<&'a str>;

struct Code<'a> {
    p: &'a Closed,
    field: &'a Field,
    /// What the methods do that run on the object.
    known: HashMap<MethodKey, Does>,
    /// Whether the code can leave the method before it gives the field a value.
    out: bool,
    /// The same for each `switch` around.
    yields: Vec<bool>,
}

impl<'a> Code<'a> {
    /// Whether nobody sees any object without a value for the field.
    fn never_seen(&mut self) -> bool {
        let p = self.p;
        let mut left: HashSet<*const Expr> = HashSet::new();
        for m in p.methods.values() {
            let mut look = |e: &Expr| _ = self.lacks(e).then(|| left.insert(e));
            walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
        }
        let elsewhere = p.statics.iter().filter_map(|s| s.init.as_ref());
        let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
        for e in elsewhere.chain(constants) {
            walk_expr(e, &mut |e| _ = self.lacks(e).then(|| left.insert(e)), &mut |_| {});
        }
        for m in p.methods.values() {
            if left.is_empty() {
                break;
            }
            each_list(m.body.as_deref().unwrap_or_default(), &mut |list| {
                for (i, s) in list.iter().enumerate() {
                    if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
                        && left.contains(&std::ptr::from_ref(e))
                        && !self.shown(e)
                        && self.list(&list[i + 1..], Some(name)) != Looks
                    {
                        left.remove(&std::ptr::from_ref(e));
                    }
                }
            });
        }
        left.is_empty()
    }

    /// Whether it makes an object that has no value for the field yet.
    fn lacks(&mut self, e: &Expr) -> bool {
        let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty) else { return false };
        if !self.p.extends(c, &self.field.0) {
            return false;
        }
        let k = (c.clone(), ctor.clone());
        let Some(m) = self.p.methods.get(&k) else { return true };
        if takes_fields(ctor) {
            let at = m.params.iter().position(|q| q.name == self.field.1);
            return at.and_then(|i| args.get(i)).is_none_or(|a| matches!(a.kind, ExprKind::Null));
        }
        !matches!(self.method(&k), Gives | Ends)
    }

    /// Whether the constructor looks at the field, or shows the object.
    fn shown(&mut self, e: &Expr) -> bool {
        let (ExprKind::New { ctor, .. }, Type::Class(c, _)) = (&e.kind, &e.ty) else { return true };
        !takes_fields(ctor) && self.method(&(c.clone(), ctor.clone())) == Looks
    }

    /// What the method does with the field of the object that it runs on.
    fn method(&mut self, k: &MethodKey) -> Does {
        if let Some(does) = self.known.get(k) {
            return *does;
        }
        // One that calls itself can do anything.
        self.known.insert(k.clone(), Looks);
        let Some(body) = self.p.methods.get(k).and_then(|m| m.body.as_deref()) else { return Looks };
        let around = std::mem::take(&mut self.out);
        let does = match self.list(body, None) {
            Gives | Ends if self.out => Nothing,
            does => does,
        };
        self.out = around;
        self.known.insert(k.clone(), does);
        does
    }

    fn list(&mut self, body: &[Stmt], on: On) -> Does {
        body.iter().map(|s| self.stmt(s, on)).find(|does| *does != Nothing).unwrap_or(Nothing)
    }

    /// One after the other.
    fn all<'e>(&mut self, parts: impl IntoIterator<Item = &'e Expr>, on: On) -> Does {
        parts.into_iter().map(|e| self.expr(e, on)).find(|does| *does != Nothing).unwrap_or(Nothing)
    }

    fn stmt(&mut self, s: &Stmt, on: On) -> Does {
        match &s.kind {
            StmtKind::Let { init, .. } => self.all(init, on),
            StmtKind::Expr(e) => self.expr(e, on),
            StmtKind::If { c, t, e } => {
                self.expr(c, on).then(|| either(self.list(t, on), || self.list(e, on)))
            }
            StmtKind::Loop { cond, update, body, .. } => {
                let does = [self.all(cond, on), self.list(body, on), self.list(update, on)];
                does.into_iter().fold(Nothing, |all, does| if all == Looks { all } else { does.perhaps() })
            }
            StmtKind::Each { over, body, .. } => self.expr(over, on).then(|| self.list(body, on).perhaps()),
            StmtKind::Return(e) => self.all(e, on).then(|| {
                self.out = true;
                Ends
            }),
            StmtKind::Yield(e) => self.expr(e, on).then(|| {
                self.yields.last_mut().into_iter().for_each(|early| *early = true);
                Ends
            }),
            StmtKind::Throw(e) => self.expr(e, on).then(|| Ends),
            StmtKind::Break(_) | StmtKind::Continue(_) => Ends,
            StmtKind::Block(body) => self.list(body, on),
            // `break` can lead behind it.
            StmtKind::Labeled { body, .. } => self.list(body, on).perhaps(),
            StmtKind::Try { resources, body, catches, last } => {
                let mut does = self.all(resources.iter().map(|r| &r.init), on).then(|| self.list(body, on));
                for c in catches {
                    does = either(does, || self.list(&c.body, on));
                }
                let closes = self.all(resources.iter().map(|r| &r.close), on);
                match (does, closes.then(|| self.list(last, on))) {
                    (Looks, _) | (_, Looks) => Looks,
                    (Nothing, last) => last,
                    (does, _) => does,
                }
            }
            StmtKind::Construct { on: of, ctor, args } => self.all(args, on).then(|| match of {
                Type::Class(c, _) => self.method(&(c.clone(), ctor.clone())),
                _ => Looks,
            }),
            StmtKind::Fields => Nothing,
        }
    }

    fn expr(&mut self, e: &Expr, on: On) -> Does {
        match &e.kind {
            // Somebody else has it then.
            _ if is_on(e, on) => Looks,
            ExprKind::Field { obj, class, name } if is_on(obj, on) => {
                if (class, name) == (&self.field.0, &self.field.1) { Looks } else { Nothing }
            }
            ExprKind::Assign { target, value } => {
                let own = matches!(&target.kind, ExprKind::Field { obj, class, name }
                    if is_on(obj, on) && (class, name) == (&self.field.0, &self.field.1));
                if own { self.expr(value, on).then(|| Gives) } else { self.all([&**target, &**value], on) }
            }
            ExprKind::Call { recv: Some(of), args, .. } if is_on(of, on) => self.all(args, on).then(|| {
                let to = targets(self.p, e);
                let mut all = to.iter().map(|k| self.method(k));
                let Some(first) = all.next() else { return Looks };
                all.fold(first, |all, does| either(all, || does))
            }),
            ExprKind::Logic { l, r, .. } => self.expr(l, on).then(|| self.expr(r, on).perhaps()),
            ExprKind::Cond { c, t, e } => {
                self.expr(c, on).then(|| either(self.expr(t, on), || self.expr(e, on)))
            }
            ExprKind::Lambda { body, .. } => {
                let mut has = false;
                walk(body, &mut |e| has |= is_on(e, on), &mut |_| {});
                if has { Looks } else { Nothing }
            }
            ExprKind::Match { subject, arms } => self.expr(subject, on).then(|| {
                let mut all: Option<Does> = None;
                for a in arms {
                    self.yields.push(false);
                    let does = self.all(&a.guard, on).then(|| self.list(&a.body, on));
                    let early = self.yields.pop().expect("it was put there");
                    let does = if early && does != Looks { Nothing } else { does };
                    all = Some(all.map_or(does, |all| either(all, || does)));
                }
                let whole = arms.iter().any(|a| a.pats.iter().any(|q| matches!(q, Pat::Default)));
                all.map_or(Nothing, |all| if whole { all } else { all.perhaps() })
            }),
            _ => {
                let mut parts = Vec::new();
                children(e, &mut |x| parts.push(x), &mut |_| {});
                self.all(parts, on)
            }
        }
    }
}

impl Does {
    /// What comes after it, if the code gets there without a value.
    fn then(self, next: impl FnOnce() -> Does) -> Does {
        if self == Nothing { next() } else { self }
    }

    /// The same if it may not run, or not to its end.
    fn perhaps(self) -> Does {
        if self == Looks { Looks } else { Nothing }
    }
}

/// What code does that goes one way or the other.
fn either(one: Does, other: impl FnOnce() -> Does) -> Does {
    match (one, other()) {
        (Looks, _) | (_, Looks) => Looks,
        (Nothing, _) | (_, Nothing) => Nothing,
        (Ends, Ends) => Ends,
        _ => Gives,
    }
}

fn is_on(e: &Expr, on: On) -> bool {
    match &e.kind {
        ExprKind::This => on.is_none(),
        ExprKind::Local(n) => on == Some(n.as_str()),
        ExprKind::Cast(inner) => is_on(inner, on),
        ExprKind::Op(op, args) if op == "needed" => is_on(&args[0], on),
        _ => false,
    }
}

/// Every list of statements in the code.
fn each_list(body: &[Stmt], f: &mut dyn FnMut(&[Stmt])) {
    fn in_expr(e: &Expr, f: &mut dyn FnMut(&[Stmt])) {
        there::bodies(e, &mut |b| each_list(b, f));
        children(e, &mut |x| in_expr(x, f), &mut |_| {});
    }
    f(body);
    for s in body {
        there::lists(s, &mut |b| each_list(b, f));
        stmt_children(s, &mut |e| in_expr(e, f), &mut |_| {});
    }
}
