//! Where a position can be the one before the first, the number of those up to it takes its place:
//!
//! ```text
//! int j = i - 1;                       let mut j = i;
//! while (j >= 0 && a[j] > x) {         while j > 0 && a[j - 1] > x {
//!     a[j + 1] = a[j];                     a[j] = a[j - 1];
//!     j--;                                 j -= 1;
//! }                                    }
//! a[j + 1] = x;                        a[j] = x;
//! ```
//!
//! A `usize` cannot hold the -1, but the number of positions up to there is one, so that nothing has to be
//! converted. The same goes for the `high` of a search, which is one past the last then, and for the `top`
//! of a stack, which is how much is on it. That is done where it takes more conversions away
//! than it adds `+ 1` and `- 1`.

use crate::dissolve::Numbers;
use crate::infer::Facts;
use crate::ir::*;
use crate::positions::{Before, Place, Weight, before_first, weighed};
use crate::specialize::{Closed, MethodKey, rename};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

pub fn improve(p: &Closed, facts: &Facts) -> Option<Closed> {
    let Before { mut groups, short } = before_first(p, facts);
    let all = |groups: &[BTreeSet<Place>]| -> HashSet<Place> { groups.iter().flatten().cloned().collect() };
    let mut before = None;
    while !groups.is_empty() {
        let places = all(&groups);
        let mut with = moved(p, &places, &short);
        let was = &*before.get_or_insert_with(|| weighed(p, facts, &places));
        let now = weighed(&with, facts, &places);
        let many = groups.len();
        let conversions = |of: &HashMap<Place, Weight>, group: &BTreeSet<Place>| {
            group.iter().map(|p| of[p].conversions).max().unwrap_or(0)
        };
        let constants = |of: &HashMap<Place, Weight>, group: &BTreeSet<Place>| {
            group.iter().map(|p| of[p].constants).sum::<u32>()
        };
        let cost = |of: &HashMap<Place, Weight>, group: &BTreeSet<Place>| {
            conversions(of, group) + constants(of, group)
        };
        groups.retain(|g| {
            g.iter().all(|p| now[p].is_size)
                && conversions(&now, g) < conversions(was, g)
                && cost(&now, g) < cost(was, g)
        });
        if groups.len() == many {
            called(&mut with, &places);
            return Some(with);
        }
    }
    None
}

/// The program with one more in each of the places.
fn moved(p: &Closed, places: &HashSet<Place>, short: &HashSet<ExprId>) -> Closed {
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    let nowhere = MethodKey::default();
    for (k, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        let mut move_ = Move { p, places, short, method: k, numbers: &mut numbers };
        move_.stmts(body);
    }
    let mut move_ = Move { p, places, short, method: &nowhere, numbers: &mut numbers };
    for s in &mut out.statics {
        let Some(e) = &mut s.init else { continue };
        move_.expr(e);
        if places.contains(&Place::Static(s.class.clone(), s.name.clone())) {
            move_.add(e, 1);
        }
    }
    for (name, c) in &mut out.classes {
        for k in &mut c.constants {
            move_.arguments(&[(name.clone(), k.ctor.clone())], &mut k.args);
        }
    }
    numbers.give_back(&mut out);
    out
}

struct Move<'a> {
    p: &'a Closed,
    places: &'a HashSet<Place>,
    /// What is small enough that one more is no other number.
    short: &'a HashSet<ExprId>,
    method: &'a MethodKey,
    numbers: &'a mut Numbers,
}

impl Move<'_> {
    fn is(&self, e: &Expr) -> bool {
        self.places.contains(&match &e.kind {
            ExprKind::Local(n) => Place::Local(self.method.clone(), n.clone()),
            ExprKind::Field { class, name, .. } => Place::Field(class.clone(), name.clone()),
            ExprKind::Static { class, name } => Place::Static(class.clone(), name.clone()),
            _ => return false,
        })
    }

    fn int(&mut self, n: i64, like: &Expr) -> Expr {
        Expr { id: self.numbers.id(), ty: like.ty.clone(), line: like.line, kind: ExprKind::Int(n) }
    }

    /// `e + by`, without two constants in it.
    fn add(&mut self, e: &mut Expr, by: i64) {
        match &mut e.kind {
            ExprKind::Int(n) => *n += by,
            ExprKind::Cond { t, e, .. } => {
                self.add(t, by);
                self.add(e, by);
            }
            // `--top` is what `top--` is one more than, and `++top` what `top++` is one less than.
            ExprKind::Update { op: BinOp::Add, value, post, .. }
                if by == -1 && !*post && matches!(value.kind, ExprKind::Int(1)) =>
            {
                *post = true;
            }
            ExprKind::Update { op: BinOp::Sub, value, post, .. }
                if by == -1 && *post && matches!(value.kind, ExprKind::Int(1)) =>
            {
                *post = false;
            }
            _ => {
                let (rest, own) = parted(e);
                *e = self.sum(rest, own + by);
            }
        }
    }

    fn sum(&mut self, mut e: Expr, by: i64) -> Expr {
        if let ExprKind::Int(n) = &mut e.kind {
            *n += by;
            return e;
        }
        if by == 0 {
            return e;
        }
        let r = Box::new(self.int(by.abs(), &e));
        let op = if by > 0 { BinOp::Add } else { BinOp::Sub };
        let (ty, line) = (e.ty.clone(), e.line);
        Expr { id: self.numbers.id(), ty, line, kind: ExprKind::Binary { op, l: Box::new(e), r } }
    }

    fn stmts(&mut self, body: &mut [Stmt]) {
        body.iter_mut().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { name, init: Some(e), .. } => {
                self.expr(e);
                if self.places.contains(&Place::Local(self.method.clone(), name.clone())) {
                    self.add(e, 1);
                }
                return;
            }
            StmtKind::Expr(e) => return self.act(e),
            StmtKind::Construct { on, ctor, args } => {
                if let Type::Class(c, _) = on {
                    let to = [(c.clone(), ctor.clone())];
                    return self.arguments(&to, args);
                }
            }
            StmtKind::Loop { update, .. } => self.stmts(update),
            StmtKind::Try { resources, .. } => resources.iter_mut().for_each(|r| self.expr(&mut r.close)),
            _ => {}
        }
        own_exprs(s, &mut |e| self.expr(e));
        for body in bodies_mut(s) {
            self.stmts(body);
        }
    }

    /// `e` where nobody asks for its value.
    fn act(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Assign { target, value } => {
                self.expr(value);
                if self.is(target) {
                    self.add(value, 1);
                    return self.parts(target);
                }
                self.expr(target);
            }
            ExprKind::Update { target, value, .. } => {
                self.expr(value);
                if self.is(target) { self.parts(target) } else { self.expr(target) }
            }
            _ => self.expr(e),
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        if self.is(e) {
            self.parts(e);
            return self.add(e, -1);
        }
        match &mut e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                let one = self.is(target);
                self.act(e);
                if one {
                    self.add(e, -1);
                }
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                recv.iter_mut().for_each(|r| self.expr(r));
                let to: Vec<MethodKey> = match *direct {
                    true => vec![(class.clone(), method.clone())],
                    false => self
                        .p
                        .targets(class, method)
                        .into_iter()
                        .map(|(_, of)| (of, method.clone()))
                        .collect(),
                };
                self.arguments(&to, args);
            }
            ExprKind::New { ctor, args } => {
                let to: Vec<MethodKey> = match &e.ty {
                    Type::Class(c, _) => vec![(c.clone(), ctor.clone())],
                    _ => Vec::new(),
                };
                self.arguments(&to, args);
            }
            _ => {
                self.parts(e);
                self.simpler(e);
            }
        }
    }

    fn parts(&mut self, e: &mut Expr) {
        let me = std::cell::RefCell::new(self);
        children_mut(e, &mut |e| me.borrow_mut().expr(e), &mut |b| me.borrow_mut().stmts(b));
    }

    fn arguments(&mut self, to: &[MethodKey], args: &mut [Expr]) {
        for (i, a) in args.iter_mut().enumerate() {
            self.expr(a);
            let given = to.iter().any(|k| {
                let name = self.p.methods.get(k).and_then(|m| m.params.get(i)).map(|p| p.name.clone());
                name.is_some_and(|n| self.places.contains(&Place::Local(k.clone(), n)))
            });
            if given {
                self.add(a, 1);
            }
        }
    }

    fn has(&self, e: &Expr) -> bool {
        let mut found = false;
        walk_expr(e, &mut |e| found |= self.is(e), &mut |_| {});
        found
    }

    fn is_short(&self, e: &Expr) -> bool {
        self.short.contains(&e.id) || self.is(e) || matches!(e.kind, ExprKind::Int(_))
    }

    /// The constants of both sides together: `j - 1 >= 0` is `j > 0`, and `(j - 1) + 1` is `j`.
    fn simpler(&mut self, e: &mut Expr) {
        let ExprKind::Binary { op, l, r } = &mut e.kind else { return };
        if !matches!(l.ty, Type::I32 | Type::I64) || l.ty != r.ty {
            return;
        }
        let moves = matches!(op, BinOp::Add | BinOp::Sub) || op.turned().is_some();
        if !moves || !self.has(l) && !self.has(r) {
            return;
        }
        let ((mut a, x), (mut b, y)) = (parted(l), parted(r));
        match op {
            // The sum without its constant could be too large.
            BinOp::Add | BinOp::Sub if !self.is_short(&a) || !self.is_short(&b) => {}
            BinOp::Add | BinOp::Sub => {
                let by = if *op == BinOp::Add { x + y } else { x - y };
                match (&a.kind, &b.kind) {
                    // Nothing is left of one side.
                    (_, ExprKind::Int(0)) => *e = self.sum(a, by),
                    (ExprKind::Int(0), _) if *op == BinOp::Add => *e = self.sum(b, by),
                    (ExprKind::Int(0), _) => {
                        a.kind = ExprKind::Int(by);
                        (**l, **r) = (a, b);
                    }
                    _ => {
                        (**l, **r) = (a, b);
                        let whole = e.clone();
                        *e = self.sum(whole, by);
                    }
                }
            }
            _ => {
                // `a op b + by`
                let mut by = y - x;
                (*op, by) = match (*op, by) {
                    (BinOp::Lt, 1..) => (BinOp::Le, by - 1),
                    (BinOp::Ge, 1..) => (BinOp::Gt, by - 1),
                    (BinOp::Le, ..=-1) => (BinOp::Lt, by + 1),
                    (BinOp::Gt, ..=-1) => (BinOp::Ge, by + 1),
                    other => other,
                };
                if matches!(b.kind, ExprKind::Int(_)) || by > 0 && self.is_short(&b) {
                    b = self.sum(b, by);
                } else if by <= 0 && self.is_short(&a) || matches!(a.kind, ExprKind::Int(_)) {
                    a = self.sum(a, -by);
                } else {
                    return;
                }
                // Nothing is less than 0 any more.
                if *op == BinOp::Le && self.is(&a) && matches!(b.kind, ExprKind::Int(0)) {
                    *op = BinOp::Eq;
                }
                (**l, **r) = (a, b);
            }
        }
    }
}

/// What is left of the sum without its constant, and that; 0 where there is nothing else.
fn parted(e: &Expr) -> (Expr, i64) {
    match &e.kind {
        ExprKind::Int(n) => (Expr { kind: ExprKind::Int(0), ..e.clone() }, *n),
        ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub), l, r } => {
            let ExprKind::Int(n) = r.kind else { return (e.clone(), 0) };
            let (rest, by) = parted(l);
            (rest, if *op == BinOp::Add { by + n } else { by - n })
        }
        _ => (e.clone(), 0),
    }
}

/// What was called the last is where the others end now.
fn called(p: &mut Closed, places: &HashSet<Place>) {
    for (k, m) in &mut p.methods {
        let Some(body) = &mut m.body else { continue };
        let mut taken = crate::tidy::names(&m.params, body);
        let mut new: HashMap<String, ExprKind> = HashMap::new();
        let of =
            |p: &Place| if let Place::Local(of, name) = p { (of == k).then(|| name.clone()) } else { None };
        let names: BTreeSet<String> = places.iter().filter_map(of).collect();
        for name in names {
            if let Some(to) = end_of(&name).filter(|to| taken.insert(to.clone())) {
                new.insert(name, ExprKind::Local(to));
            }
        }
        if new.is_empty() {
            continue;
        }
        rename(body, &new);
        for q in &mut m.params {
            if let Some(ExprKind::Local(to)) = new.get(&q.name) {
                q.name.clone_from(to);
            }
        }
    }
}

/// `end` for `last`, `rowEnd` for `rowLast`.
fn end_of(name: &str) -> Option<String> {
    let base = name.split('#').next()?;
    if base == "last"
        || base.starts_with("last") && base[4..].starts_with(|c: char| c.is_uppercase() || c == '_')
    {
        return Some(format!("end{}", &base[4..]));
    }
    if let Some(of) = base.strip_suffix("Last") {
        return Some(format!("{of}End"));
    }
    base.strip_suffix("_last").map(|of| format!("{of}_end"))
}

#[cfg(test)]
mod tests {
    use super::end_of;

    #[test]
    fn names_of_ends() {
        assert_eq!(end_of("last").as_deref(), Some("end"));
        assert_eq!(end_of("lastRow#2").as_deref(), Some("endRow"));
        assert_eq!(end_of("rowLast").as_deref(), Some("rowEnd"));
        assert_eq!(end_of("lasting"), None);
        assert_eq!(end_of("high"), None);
    }
}
