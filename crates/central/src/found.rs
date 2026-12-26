//! The object that a statement changes a part of, where the order can be told: `stack.pop().total +=
//! next();` finds the object first, and only once. Rust works out the right side first, and the code
//! for some operations names the place twice. So the object gets a name before the statement:
//! `let entry = stack.pop(); entry.total += next();`.
//!
//! The front ends say which objects these can be, with an operation around each of them, as only they
//! know what the program itself says first, and that `f().name += "x"` finds one object where the core
//! has it twice. Most of them are found the same at any time: there the operation only goes away.

use crate::generate::snake;
use crate::ir::*;
use crate::specialize::Closed;
use crate::touches::Touches;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

/// The operation around an object that is found before what its part gets.
pub const FIRST: &str = "found.first";

pub fn improve(p: &mut Closed) {
    let marked = |e: &Expr| of(e).is_some();
    let has = |body: &[Stmt]| {
        let mut has = false;
        walk(body, &mut |e| has |= marked(e), &mut |_| {});
        has
    };
    let methods: Vec<_> = p.methods.iter().filter(|(_, m)| m.body.as_deref().is_some_and(has)).collect();
    let methods: Vec<_> = methods.into_iter().map(|(k, _)| k.clone()).collect();
    if !methods.is_empty() {
        let touches = Touches::find(p);
        for k in methods {
            let mut m = p.methods[&k].clone();
            let body = m.body.as_mut().expect("it has marks");
            let mut names = crate::tidy::names(&m.params, body);
            Names { p, touches: &touches, names: &mut names, stay: HashSet::new() }.list(body);
            p.methods.insert(k, m);
        }
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|init| rewrite(init, &mut unmark));
}

/// The object that the operation is around.
fn of(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Op(op, args) if op == FIRST => args.first(),
        _ => None,
    }
}

fn unmark(e: &mut Expr) {
    if let ExprKind::Op(op, args) = &mut e.kind
        && op == FIRST
    {
        *e = args.remove(0);
    }
}

/// The object, with the mark, that the place is a part of.
fn mark(place: &Expr) -> Option<&Expr> {
    match &place.kind {
        ExprKind::Field { obj: e, .. } | ExprKind::Index { array: e, .. } => of(e).map(|_| &**e),
        _ => None,
    }
}

/// The marks in a new value that stand for the object whose part gets it: all but those of the objects
/// that it changes a part of itself.
fn again(value: &Expr, out: &mut Vec<ExprId>) {
    match &value.kind {
        ExprKind::Assign { value, .. } | ExprKind::Update { value, .. } => again(value, out),
        ExprKind::Lambda { .. } => {}
        _ => {
            out.extend(of(value).map(|_| value.id));
            children(value, &mut |e| again(e, out), &mut |_| {});
        }
    }
}

struct Names<'a> {
    p: &'a Closed,
    touches: &'a Touches,
    names: &'a mut BTreeSet<String>,
    /// The marks of the objects that would need a name and cannot have it: something comes before them.
    stay: HashSet<ExprId>,
}

/// What one statement does with the objects that have marks.
#[derive(Default)]
struct Found<'a> {
    /// Those that get a name before the statement, in this order.
    named: Vec<&'a Expr>,
    /// The marks that stand for them, by which one it is.
    marks: HashMap<ExprId, usize>,
    /// What is worked out before.
    before: Vec<&'a Expr>,
}

impl Names<'_> {
    fn list(&mut self, body: &mut Vec<Stmt>) {
        let mut out = Vec::with_capacity(body.len());
        for mut s in std::mem::take(body) {
            own_bodies(&mut s, &mut |b| self.list(b));
            inner_bodies(&mut s, &mut |b| self.list(b));
            self.name(&mut s, &mut out);
            out.push(s);
        }
        *body = out;
    }

    /// Puts the names that the statement needs before it.
    fn name(&mut self, s: &mut Stmt, out: &mut Vec<Stmt>) {
        let mut found = Found::default();
        match &s.kind {
            StmtKind::Expr(e) => self.look(e, true, true, &mut found),
            StmtKind::Let { init: Some(e), .. }
            | StmtKind::Return(Some(e))
            | StmtKind::Throw(e)
            | StmtKind::Yield(e)
            | StmtKind::If { c: e, .. }
            | StmtKind::Each { over: e, .. } => self.look(e, false, true, &mut found),
            StmtKind::Loop { cond: Some(e), .. } => self.look(e, false, false, &mut found),
            StmtKind::Construct { args, .. } => {
                args.iter().for_each(|e| self.look(e, false, false, &mut found));
            }
            StmtKind::Try { resources, .. } => {
                resources.iter().for_each(|r| self.look(&r.init, false, false, &mut found));
            }
            _ => {}
        }
        let Found { named, marks, .. } = found;
        let named: Vec<Expr> = named.into_iter().cloned().collect();
        let mut locals: Vec<Expr> = Vec::new();
        for mut init in named {
            rewrite(&mut init, &mut |e| self.replace(e, &marks, &locals));
            let (name, ty, line) = (self.new_name(&init.ty), init.ty.clone(), init.line);
            locals.push(Expr { id: 0, ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) });
            out.push(Stmt { line: s.line, kind: StmtKind::Let { name, ty, init: Some(init) } });
        }
        rewrite_stmt(s, &mut |e| self.replace(e, &marks, &locals));
    }

    /// Writes the name of the object where its mark is, or the object itself where it needs none.
    fn replace(&self, e: &mut Expr, marks: &HashMap<ExprId, usize>, locals: &[Expr]) {
        if of(e).is_none() || self.stay.contains(&e.id) {
            return;
        }
        match marks.get(&e.id) {
            Some(i) => *e = locals[*i].clone(),
            None => unmark(e),
        }
    }

    /// Looks through what the expression does, in this order. `whole`: it is all of its statement.
    /// `sure`: it runs whenever the statement does.
    fn look<'e>(&mut self, e: &'e Expr, whole: bool, sure: bool, found: &mut Found<'e>) {
        let known = found.before.len();
        match &e.kind {
            ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
                if let Some(mark) = mark(target) {
                    let object = of(mark).expect("it has a mark");
                    self.look(object, false, sure, found);
                    found.before.truncate(known);
                    // `f().name += "x"` has the object in the new value, too.
                    let mut ids = Vec::new();
                    again(value, &mut ids);
                    let steps = !ids.is_empty() || !whole || matches!(e.kind, ExprKind::Update { .. });
                    ids.push(mark.id);
                    let twice = steps && self.acts(object, object) || !whole && self.acts(object, e);
                    if twice || self.touches.ordered(self.p, object, value) {
                        let first = |b: &&Expr| !self.touches.ordered(self.p, b, object);
                        if sure && found.before.iter().all(first) {
                            found.marks.extend(ids.into_iter().map(|id| (id, found.named.len())));
                            found.named.push(object);
                        } else {
                            self.stay.extend(ids);
                        }
                    }
                    if !found.marks.contains_key(&mark.id) {
                        found.before.push(object);
                    }
                    if let ExprKind::Index { index, .. } = &target.kind {
                        self.part(index, sure, found);
                    }
                } else {
                    children(target, &mut |e| self.part(e, sure, found), &mut |_| {});
                }
                self.part(value, sure, found);
            }
            ExprKind::Logic { l: first, r, .. } => {
                self.part(first, sure, found);
                self.part(r, false, found);
            }
            ExprKind::Cond { c, t, e } => {
                self.part(c, sure, found);
                self.part(t, false, found);
                self.part(e, false, found);
            }
            ExprKind::Match { subject, .. } => self.part(subject, sure, found),
            ExprKind::Lambda { .. } => {}
            _ => children(e, &mut |e| self.part(e, sure, found), &mut |_| {}),
        }
        found.before.truncate(known);
    }

    fn part<'e>(&mut self, e: &'e Expr, sure: bool, found: &mut Found<'e>) {
        self.look(e, false, sure, found);
        found.before.push(e);
    }

    /// Whether finding the object again after `done` does something else than finding it once.
    fn acts(&self, object: &Expr, done: &Expr) -> bool {
        // What it makes for a key is there the second time.
        let again = |e: &Expr| matches!(&e.kind, ExprKind::Op(op, _) if op == "map.compute_if_absent");
        !again(object) && self.touches.ordered(self.p, object, done)
    }

    fn new_name(&mut self, ty: &Type) -> String {
        let base = match ty {
            Type::Class(c, _) => {
                let short = self.p.classes.get(c).map_or("object".to_string(), |c| snake(&c.short));
                short.rsplit('_').next().unwrap_or_default().to_string()
            }
            Type::Array(_) => "row".to_string(),
            _ => "object".to_string(),
        };
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}#{n}")))
            .find(|n| !self.names.contains(n))
            .expect("there is one");
        self.names.insert(name.clone());
        name
    }
}
