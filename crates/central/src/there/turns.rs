//! Locals that get one value after the other, each of which the program reads through before
//! anything else happens: `while (!cur.leaf) cur = cur.children[0];`. A value that was missing would
//! end the program there, so each of them is there as soon as the local has it.

use super::*;
use std::collections::BTreeSet;

/// The values that locals get in a method and that are read through at once, and the parameters of
/// which that holds for what the method is called with.
pub fn read_at_once<'a>(demand: &Demand<'a>, m: &'a Method) -> (Vec<&'a Expr>, Vec<usize>) {
    let (mut given, mut params) = (Vec::new(), Vec::new());
    let body = m.body.as_deref().unwrap_or_default();
    let mut assigned: BTreeSet<&str> = BTreeSet::new();
    let mut kept: BTreeSet<&str> = BTreeSet::new();
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Assign { target, .. } if !target.ty.is_prim() => {
                if let ExprKind::Local(n) = &target.kind {
                    assigned.insert(n);
                }
            }
            ExprKind::Lambda { body, .. } => {
                let mut read = |e: &'a Expr| {
                    if let ExprKind::Local(n) = &e.kind {
                        kept.insert(n);
                    }
                };
                walk(body, &mut read, &mut |_| {});
            }
            _ => {}
        },
        &mut |_| {},
    );
    for name in assigned.difference(&kept) {
        let mut turns = Turns {
            demand: demand.of(name),
            around: Vec::new(),
            given: (!tests(body, name)).then_some(&mut given),
            read: false,
            yields: Vec::new(),
        };
        if turns.list(body, false) {
            params.extend(m.params.iter().position(|p| p.name == **name));
        }
    }
    (given, params)
}

fn is_name(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// Where `break` and `continue` lead, and whether the local is read through first from there.
struct Around<'a> {
    label: Option<&'a str>,
    ends: bool,
    /// Of a loop.
    goes_on: Option<bool>,
}

/// Goes through the statements from the last to the first: after each, whether the local is read
/// through before anything else that shows.
struct Turns<'a, 'g> {
    demand: Demand<'a>,
    around: Vec<Around<'a>>,
    /// The values that are read through; a loop is gone through more than once, and only the last
    /// time counts.
    given: Option<&'g mut Vec<&'a Expr>>,
    /// Whether anything reads through it at all, or asks whether it is there.
    read: bool,
    /// What is so after the values of the `switch`es around that are being gone through.
    yields: Vec<bool>,
}

impl Demand<'_> {
    /// Whether the statements are certain to fail if there is no value under the name, which none of
    /// them assigns.
    pub fn fails_without(&self, body: &[Stmt]) -> bool {
        let mut turns =
            Turns { demand: *self, around: Vec::new(), given: None, read: false, yields: Vec::new() };
        turns.list(body, false) && turns.read
    }
}

impl<'a> Turns<'a, '_> {
    fn list(&mut self, body: &'a [Stmt], after: bool) -> bool {
        let mut after = after;
        for (i, s) in body.iter().enumerate().rev() {
            // `Row row = rows.get(name); .. row.cost`: without a name, there is no row either.
            let found = match &s.kind {
                StmtKind::Let { name, init: Some(e), .. } if name != self.demand.name => {
                    let more = Lacking { name, next: self.demand.more };
                    self.demand.lacks(e)
                        && !crate::specialize::assigns(&body[i + 1..], name)
                        && (Demand { more: Some(&more), ..self.demand }).fails_without(&body[i + 1..])
                }
                _ => false,
            };
            self.read |= found;
            after = found || self.stmt(s, after);
        }
        after
    }

    /// Whether the local is read through in `e`, or after it.
    fn value(&mut self, e: &'a Expr, after: bool) -> bool {
        // `switch` runs one of its cases.
        if let ExprKind::Match { subject, arms } = &e.kind
            && !arms.iter().any(|a| a.guard.is_some() || a.pats.iter().any(|q| matches!(q, Pat::Null)))
        {
            self.yields.push(after);
            let last = !arms.iter().any(|a| a.pats.iter().any(|q| matches!(q, Pat::Default)));
            let all = arms.iter().fold(after || !last, |all, a| self.list(&a.body, after) && all);
            self.yields.pop();
            self.read |= self.demand.lacks(subject);
            return self.demand.lacks(subject) || self.value(subject, all);
        }
        if let ExprKind::Cond { c, t, e } = &e.kind {
            let (then, other) = (self.value(t, after), self.value(e, after));
            return self.test(c, then, other);
        }
        let mut other = false;
        let mut look = |e: &Expr| {
            other |= matches!(&e.kind, ExprKind::Assign { target, .. } if is_name(target, self.demand.name));
        };
        walk_expr(e, &mut look, &mut |_| {});
        !other
            && match self.demand.expr(e) {
                First::Reads => {
                    self.read = true;
                    true
                }
                First::Other => false,
                First::Nothing => after,
            }
    }

    fn gets(&mut self, value: &'a Expr, after: bool) -> bool {
        if after
            && !matches!(value.kind, ExprKind::Null)
            && let Some(given) = &mut self.given
        {
            given.push(value);
        }
        self.value(value, false)
    }

    /// The same for a test, given what is so where it holds and where it does not.
    fn test(&mut self, c: &'a Expr, then: bool, other: bool) -> bool {
        match &c.kind {
            ExprKind::Logic { and, l, r } => {
                let more = self.test(r, then, other);
                if *and { self.test(l, more, other) } else { self.test(l, then, more) }
            }
            // `if (key == null) throw ..`: what happens without a value is what counts.
            ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r }
                if self.demand.is(l) && matches!(r.kind, ExprKind::Null)
                    || self.demand.is(r) && matches!(l.kind, ExprKind::Null) =>
            {
                self.read = true;
                if *op == BinOp::Eq { then } else { other }
            }
            ExprKind::Is { e, .. } if self.demand.lacks(e) => other,
            ExprKind::Unary { op: UnOp::Not, e } => self.test(e, other, then),
            _ if let Some(holds) = self.demand.truth(c) => {
                self.read = true;
                self.value(c, if holds { then } else { other })
            }
            _ => self.value(c, then && other),
        }
    }

    /// The same again until nothing changes, and then for good.
    fn round(&mut self, once: &mut dyn FnMut(&mut Self, bool) -> bool) -> bool {
        let given = self.given.take();
        let mut start = true;
        while start && !once(self, start) {
            start = false;
        }
        self.given = given;
        once(self, start)
    }

    fn stmt(&mut self, s: &'a Stmt, after: bool) -> bool {
        match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } if name == self.demand.name => self.gets(e, after),
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if is_name(target, self.demand.name) =>
            {
                self.gets(value, after)
            }
            StmtKind::Let { init, .. } => init.as_ref().map_or(after, |e| self.value(e, after)),
            StmtKind::Expr(e) => self.value(e, after),
            StmtKind::If { c, t, e } => {
                let (t, e) = (self.list(t, after), self.list(e, after));
                self.test(c, t, e)
            }
            StmtKind::Loop { label, cond, update, body, after: tested_after } => {
                let label = label.as_deref();
                let tested =
                    |g: &mut Self, more: bool| cond.as_ref().map_or(more, |c| g.test(c, more, after));
                self.round(&mut |g, start| {
                    let next = if *tested_after { tested(g, start) } else { start };
                    let next = g.list(update, next);
                    g.around.push(Around { label, ends: after, goes_on: Some(next) });
                    let round = g.list(body, next);
                    g.around.pop();
                    if *tested_after { round } else { tested(g, round) }
                })
            }
            StmtKind::Each { label, over, body, .. } => {
                let more = self.round(&mut |g, start| {
                    let next = start && after;
                    g.around.push(Around { label: label.as_deref(), ends: after, goes_on: Some(next) });
                    let round = g.list(body, next);
                    g.around.pop();
                    round
                });
                self.read |= self.demand.is(over);
                self.demand.is(over) || self.value(over, more && after)
            }
            StmtKind::Return(e) => e.as_ref().is_some_and(|e| self.value(e, false)),
            StmtKind::Throw(e) => {
                let fails = self.demand.late && !throws(self.demand.p, s, &self.demand.sees.classes);
                // What it says then goes where all failures go.
                fails || self.value(e, false)
            }
            StmtKind::Yield(e) => {
                let after = self.yields.last().copied().unwrap_or(false);
                self.value(e, after)
            }
            StmtKind::Break(label) => {
                let to = |a: &&Around| match label {
                    None => a.goes_on.is_some(),
                    label => a.label == label.as_deref(),
                };
                self.around.iter().rev().find(to).is_some_and(|a| a.ends)
            }
            StmtKind::Continue(label) => {
                let to = |a: &&Around| label.is_none() || a.label == label.as_deref();
                self.around.iter().rev().filter(to).find_map(|a| a.goes_on).unwrap_or(false)
            }
            StmtKind::Block(body) => self.list(body, after),
            // What can leave it for one of the `catch`es says so itself.
            StmtKind::Try { resources, body, last, .. } if resources.is_empty() => {
                let after = self.list(last, after);
                self.list(body, after)
            }
            StmtKind::Labeled { label, body } => {
                self.around.push(Around { label: Some(label), ends: after, goes_on: None });
                let first = self.list(body, after);
                self.around.pop();
                first
            }
            StmtKind::Construct { args, .. } => {
                args.iter().rev().fold(false, |after, e| self.value(e, after))
            }
            _ => false,
        }
    }
}
