//! A number that has turned out to be a position is made one there, once, and not at each use:
//!
//! ```text
//! if (nr < 0 || nc < 0 || nr >= rows || seen[nr][nc]) continue;
//! seen[nr][nc] = true;
//! ```
//!
//! is
//!
//! ```text
//! if nr < 0 || nc < 0 { continue; }
//! let (nr, nc) = (nr as usize, nc as usize);
//! if nr >= rows || seen[nr][nc] { continue; }
//! seen[nr][nc] = true;
//! ```

use crate::dissolve::Numbers;
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::positions::{Place, Reads, reads, weighed};
use crate::specialize::{Closed, MethodKey, rename};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

/// Where some locals are positions from one point to the end of a list of statements.
#[derive(Clone, Debug)]
struct Point {
    method: MethodKey,
    /// The list of statements, by its number, and the statement.
    list: usize,
    at: usize,
    within: Option<Within>,
    names: BTreeSet<String>,
}

/// The point is in the test of an `if`: the parts of it that come first, and whether the others are
/// asked only where those hold.
#[derive(Clone, Debug)]
struct Within {
    first: Vec<usize>,
    and: bool,
}

pub fn improve(p: &Closed, facts: &Facts) -> Option<Closed> {
    let known = reads(p, facts);
    if known.finds.is_empty() {
        return None;
    }
    let mut points = Vec::new();
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let mut finds: HashMap<&str, u32> = HashMap::new();
        walk(
            body,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind
                    && known.finds.contains(&e.id)
                {
                    *finds.entry(n.as_str()).or_default() += 1;
                }
            },
            &mut |_| {},
        );
        let mut names: Vec<&str> = finds.into_iter().filter(|(_, n)| *n > 1).map(|p| p.0).collect();
        if names.is_empty() {
            continue;
        }
        names.sort_unstable();
        let mut look = Look { known: &known, method: k, names, done: HashSet::new(), points: &mut points };
        // The lists have the same numbers when the program is changed.
        let mut body = body.clone();
        lists(&mut body, &mut 0, &mut |_, _| {}, &mut |n, list| look.list(n, list));
    }
    let mut before = None;
    while !points.is_empty() {
        let (with, names) = named(p, &points);
        let old: HashSet<Place> = places(&points).collect();
        let was = before.get_or_insert_with(|| weighed(p, facts, &old));
        let all: HashSet<Place> =
            old.iter().cloned().chain(names.iter().flatten().map(|n| n.1.clone())).collect();
        let now = weighed(&with, facts, &all);
        if std::env::var_os("CENTRAL_ONCE").is_some() {
            for (point, new) in points.iter().zip(&names) {
                eprintln!("{} {} {:?} {:?}", point.method.0, point.at, point.within, point.names);
                for (name, place) in new {
                    let old = &was[&Place::Local(point.method.clone(), name.clone())];
                    let new = &now[&Place::Local(point.method.clone(), name.clone())];
                    let it = &now[place];
                    eprintln!(
                        "  {name} size {} conversions {} to {} and {}",
                        it.is_size, old.conversions, new.conversions, it.conversions
                    );
                }
            }
        }
        let mut fine = true;
        for (point, new) in points.iter_mut().zip(&names) {
            // What is a number still is worth no name.
            let many = point.names.len();
            for (name, place) in new {
                if !now[place].is_size {
                    point.names.remove(name);
                }
            }
            fine &= point.names.len() == many;
        }
        if fine {
            // The conversions that all points of a local save, and those that are left.
            let mut less: HashMap<Place, i64> = HashMap::new();
            for (point, new) in points.iter().zip(&names) {
                for (name, place) in new {
                    let old = Place::Local(point.method.clone(), name.clone());
                    *less.entry(old.clone()).or_insert_with(|| {
                        i64::from(was[&old].conversions) - i64::from(now[&old].conversions)
                    }) -= i64::from(now[place].conversions);
                }
            }
            for point in &mut points {
                let saved = |n: &String| less[&Place::Local(point.method.clone(), n.clone())];
                let all: i64 = point.names.iter().map(saved).sum();
                let worse: Vec<String> =
                    point.names.iter().filter(|n| saved(n) < 1 || all < 2).cloned().collect();
                fine &= worse.is_empty();
                worse.iter().for_each(|n| _ = point.names.remove(n));
            }
        }
        if fine {
            return Some(with);
        }
        points.retain(|p| !p.names.is_empty());
    }
    None
}

fn places(points: &[Point]) -> impl Iterator<Item = Place> + '_ {
    points.iter().flat_map(|p| p.names.iter().map(|n| Place::Local(p.method.clone(), n.clone())))
}

type OnList<'a> = &'a mut dyn FnMut(usize, &mut Vec<Stmt>);

/// Calls `after` and `before` on each list of statements, those within it in between, with its number.
pub fn lists(body: &mut Vec<Stmt>, next: &mut usize, after: OnList, before: OnList) {
    let n = *next;
    *next += 1;
    before(n, body);
    for s in body.iter_mut() {
        own_bodies(s, &mut |b| lists(b, next, &mut *after, &mut *before));
        inner_bodies(s, &mut |b| lists(b, next, &mut *after, &mut *before));
    }
    after(n, body);
}

struct Look<'a> {
    known: &'a Reads,
    method: &'a MethodKey,
    /// The locals that something is found by more than once.
    names: Vec<&'a str>,
    /// The reads that are taken care of.
    done: HashSet<ExprId>,
    points: &'a mut Vec<Point>,
}

/// What some code does with a local.
#[derive(Default)]
struct Use {
    /// It can be negative somewhere, or gets another value.
    open: bool,
    finds: u32,
    ids: Vec<ExprId>,
}

impl Use {
    fn and(mut self, other: Use) -> Use {
        self.open |= other.open;
        self.finds += other.finds;
        self.ids.extend(other.ids);
        self
    }
}

impl Look<'_> {
    fn note(&self, e: &Expr, name: &str, out: &mut Use) {
        match &e.kind {
            ExprKind::Local(n) if n == name => {
                out.open |= !self.known.natural.contains(&e.id) || self.done.contains(&e.id);
                out.finds += u32::from(self.known.finds.contains(&e.id));
                out.ids.push(e.id);
            }
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                out.open |= matches!(&target.kind, ExprKind::Local(n) if n == name);
            }
            _ => {}
        }
    }

    fn of_stmts(&self, body: &[Stmt], name: &str) -> Use {
        let (mut out, mut made) = (Use::default(), false);
        walk(body, &mut |e| self.note(e, name, &mut out), &mut |s| {
            made |= matches!(&s.kind, StmtKind::Let { name: n, .. } | StmtKind::Each { name: n, .. } if n == name);
        });
        out.open |= made;
        out
    }

    fn of_expr(&self, e: &Expr, name: &str) -> Use {
        let mut out = Use::default();
        walk_expr(e, &mut |e| self.note(e, name, &mut out), &mut |_| {});
        out
    }

    fn list(&mut self, list: usize, body: &[Stmt]) {
        for name in self.names.clone() {
            // From where on nothing negative is in it.
            let from = body.iter().rposition(|s| self.of_stmts(std::slice::from_ref(s), name).open);
            let (at, mut rest) = match from {
                Some(i) => (i + 1, self.of_stmts(&body[i + 1..], name)),
                None => (0, self.of_stmts(body, name)),
            };
            let mut found = None;
            if let Some(i) = from
                && let Some((within, used)) = self.leaving(&body[i], name)
            {
                rest = rest.and(used);
                found = Some((i, Some(within)));
            } else if rest.finds > 0 {
                let first = body[at..]
                    .iter()
                    .position(|s| !self.of_stmts(std::slice::from_ref(s), name).ids.is_empty());
                found = first.map(|i| (at + i, None));
            }
            if let Some((at, within)) = found
                && rest.finds > 1
            {
                self.done.extend(rest.ids);
                self.add(list, at, within, name);
            }
            for i in 0..from.map_or(0, |i| i + 1) {
                if let Some((within, used)) = self.asking(&body[i], name)
                    && used.finds > 1
                {
                    self.done.extend(used.ids);
                    self.add(list, i, Some(within), name);
                }
            }
        }
    }

    fn add(&mut self, list: usize, at: usize, within: Option<Within>, name: &str) {
        let same = self.points.iter_mut().find(|p| {
            p.method == *self.method
                && p.list == list
                && p.at == at
                && p.within.as_ref().map(|w| w.and) == within.as_ref().map(|w| w.and)
        });
        let Some(point) = same else {
            let names = BTreeSet::from([name.to_string()]);
            return self.points.push(Point { method: self.method.clone(), list, at, within, names });
        };
        point.names.insert(name.to_string());
        if let (Some(a), Some(b)) = (&mut point.within, within) {
            let more: Vec<usize> = b.first.into_iter().filter(|i| !a.first.contains(i)).collect();
            a.first.extend(more);
        }
    }

    /// `if (n < 0 || seen[n]) continue;`: what comes after the first test, and after the statement.
    fn leaving(&self, s: &Stmt, name: &str) -> Option<(Within, Use)> {
        let StmtKind::If { c, t, e } = &s.kind else { return None };
        let leaves = matches!(&t[..], [Stmt { kind, .. }] if match kind {
            StmtKind::Continue(_) | StmtKind::Break(_) | StmtKind::Return(None) => true,
            StmtKind::Return(Some(e)) => {
                matches!(e.kind, ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Null)
            }
            _ => false,
        });
        if !leaves || !e.is_empty() {
            return None;
        }
        self.after(c, false, name)
    }

    /// `if (n >= 0 && n < all.length) sum += all[n];`
    fn asking(&self, s: &Stmt, name: &str) -> Option<(Within, Use)> {
        let StmtKind::If { c, t, e } = &s.kind else { return None };
        if !e.is_empty() {
            return None;
        }
        let inside = self.of_stmts(t, name);
        let (within, used) = self.after(c, true, name)?;
        (!inside.open).then(|| (within, used.and(inside)))
    }

    /// The parts of the test up to the one that says that nothing negative is in it.
    fn after(&self, c: &Expr, and: bool, name: &str) -> Option<(Within, Use)> {
        let parts = parts_of(c, and);
        let last = parts.iter().rposition(|c| self.of_expr(c, name).open)?;
        if parts.len() < 2 || last + 1 == parts.len() && !and {
            return None;
        }
        let ids = parts[last + 1..].iter().fold(Use::default(), |all, c| all.and(self.of_expr(c, name)));
        // What is only asked, whether something is less than something else, can be asked later.
        let first = match parts[..last].iter().all(|c| pure(c)) && pure(parts[last]) {
            true if parts[..last].iter().all(|c| self.of_expr(c, name).ids.is_empty()) => vec![last],
            _ => (0..=last).collect(),
        };
        Some((Within { first, and }, ids))
    }
}

/// The parts of `a && b && c`, or of `a || b || c`.
fn parts_of(c: &Expr, all: bool) -> Vec<&Expr> {
    match &c.kind {
        ExprKind::Logic { and, l, r } if *and == all => {
            let mut out = parts_of(l, all);
            out.extend(parts_of(r, all));
            out
        }
        _ => vec![c],
    }
}

/// The program with the names, and which each point has got for its locals.
fn named(p: &Closed, points: &[Point]) -> (Closed, Vec<Vec<(String, Place)>>) {
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    let mut names = vec![Vec::new(); points.len()];
    for (k, m) in &mut out.methods {
        let here: Vec<(usize, &Point)> = points.iter().enumerate().filter(|(_, p)| p.method == *k).collect();
        let Some(body) = m.body.as_mut().filter(|_| !here.is_empty()) else { continue };
        let mut types: HashMap<String, (usize, Type)> = HashMap::new();
        let mut see = |e: &Expr| {
            if let ExprKind::Local(n) = &e.kind {
                let many = types.len();
                types.entry(n.clone()).or_insert_with(|| (many, e.ty.clone()));
            }
        };
        walk(body, &mut see, &mut |_| {});
        let mut change = |n: usize, body: &mut Vec<Stmt>| {
            // From the last one on, so that the others are where they were.
            let mut points: Vec<&(usize, &Point)> = here.iter().filter(|(_, p)| p.list == n).collect();
            points.sort_by_key(|(_, p)| std::cmp::Reverse((p.at, p.within.is_some())));
            for (i, point) in points {
                names[*i] = point.name(body, &types, &mut numbers);
            }
        };
        lists(body, &mut 0, &mut change, &mut |_, _| {});
    }
    numbers.give_back(&mut out);
    (out, names)
}

impl Point {
    /// Gives the locals names of their own from here on.
    fn name(
        &self,
        body: &mut Vec<Stmt>,
        types: &HashMap<String, (usize, Type)>,
        numbers: &mut Numbers,
    ) -> Vec<(String, Place)> {
        let line = body[self.at].line;
        let mut new: Vec<(String, String)> =
            self.names.iter().map(|n| (n.clone(), numbers.name(n))).collect();
        new.sort_by_key(|(n, _)| types[n].0);
        let to: HashMap<String, ExprKind> =
            new.iter().map(|(n, to)| (n.clone(), ExprKind::Local(to.clone()))).collect();
        let lets: Vec<Stmt> = new
            .iter()
            .map(|(n, to)| {
                let ty = types[n].1.clone();
                let init = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(n.clone()) };
                Stmt { line, kind: StmtKind::Let { name: to.clone(), ty, init: Some(init) } }
            })
            .collect();
        match &self.within {
            None => {
                let mut rest = body.split_off(self.at);
                rename(&mut rest, &to);
                body.extend(lets);
                body.extend(rest);
            }
            Some(within) => {
                let mut rest = if within.and { Vec::new() } else { body.split_off(self.at + 1) };
                let Some(Stmt { kind: StmtKind::If { c, t, .. }, .. }) = body.get_mut(self.at) else {
                    unreachable!("a test")
                };
                let mut parts: Vec<Option<Expr>> =
                    parts_of(c, within.and).into_iter().cloned().map(Some).collect();
                let mut join = |parts: Vec<Expr>| {
                    parts.into_iter().reduce(|l, r| Expr {
                        id: numbers.id(),
                        ty: Type::Bool,
                        line,
                        kind: ExprKind::Logic { and: within.and, l: Box::new(l), r: Box::new(r) },
                    })
                };
                let mut order = within.first.clone();
                order.sort_unstable();
                let first = join(order.iter().filter_map(|i| parts[*i].take()).collect());
                let others = join(parts.into_iter().flatten().collect());
                *c = first.expect("there is a first test");
                let mut then = t.clone();
                if !within.and {
                    then.iter_mut().for_each(|s| {
                        rewrite_stmt(s, &mut |e| {
                            let id = numbers.id();
                            numbers.copy(e.id, id);
                            e.id = id;
                        });
                    });
                }
                if let Some(c) = others {
                    then = vec![Stmt { line, kind: StmtKind::If { c, t: then, e: Vec::new() } }];
                }
                if within.and {
                    rename(&mut then, &to);
                    *t = lets.into_iter().chain(then).collect();
                } else {
                    then.append(&mut rest);
                    rename(&mut then, &to);
                    body.extend(lets);
                    body.extend(then);
                }
            }
        }
        let place = |to: String| Place::Local(self.method.clone(), to);
        new.into_iter().map(|(n, to)| (n, place(to))).collect()
    }
}
