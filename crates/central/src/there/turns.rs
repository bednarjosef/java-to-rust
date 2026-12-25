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
        let mut turns =
            Turns { demand: Demand { name, ..*demand }, around: Vec::new(), given: Some(&mut given) };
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
}

impl<'a> Turns<'a, '_> {
    fn list(&mut self, body: &'a [Stmt], after: bool) -> bool {
        body.iter().rev().fold(after, |after, s| self.stmt(s, after))
    }

    /// Whether the local is read through in `e`, or after it.
    fn value(&self, e: &Expr, after: bool) -> bool {
        let mut other = false;
        let mut look = |e: &Expr| {
            other |= matches!(&e.kind, ExprKind::Assign { target, .. } if is_name(target, self.demand.name));
        };
        walk_expr(e, &mut look, &mut |_| {});
        !other
            && match self.demand.expr(e) {
                First::Reads => true,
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

    fn test(&self, c: &Expr, then: bool, other: bool) -> bool {
        match &c.kind {
            ExprKind::Logic { and: true, l, r } => self.test(l, self.test(r, then, other), other),
            ExprKind::Logic { and: false, l, r } => self.test(l, then, self.test(r, then, other)),
            ExprKind::Unary { op: UnOp::Not, e } => self.test(e, other, then),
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
                let tested = |g: &Self, more: bool| cond.as_ref().map_or(more, |c| g.test(c, more, after));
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
                if self.demand.is(over) { true } else { self.value(over, more && after) }
            }
            StmtKind::Return(e) => e.as_ref().is_some_and(|e| self.value(e, false)),
            StmtKind::Throw(e) => self.value(e, false),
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
