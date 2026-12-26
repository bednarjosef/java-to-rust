//! Objects that the method which makes them fills in before anyone else gets them:
//!
//! ```text
//! Row row = new Row();            let mut row = Row::default();
//! row.count = 3;                  row.count = 3;
//! rows.add(row);                  rows.push(Rc::new(row));
//! ```
//!
//! Nobody sees them change, so their class is as good as one that never does, and what several places
//! hold of it can be behind an `Rc`. Until it is given away such an object is a plain one of its own.

use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Young {
    /// The `new` that makes each of them.
    pub made: HashSet<ExprId>,
    /// The assignments that fill them in.
    pub writes: HashSet<ExprId>,
    /// Where they are given away, by the name that they have in the method.
    pub given: HashSet<ExprId>,
}

/// Finds all such objects of the program.
pub fn find(p: &Closed) -> Young {
    let mut out = Young::default();
    let tells = tells(p);
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let names = names_of(m);
        each_block(m, &mut |body| {
            for (i, s) in body.iter().enumerate() {
                let Some((name, init, _)) = made(s, &names, &tells) else { continue };
                let mut look = Look::new(name);
                look.block(&body[i + 1..], false);
                if look.stays && !look.writes.is_empty() {
                    out.made.insert(init.id);
                    out.writes.extend(look.writes);
                    out.given.extend(look.all);
                }
            }
        });
    }
    out
}

/// Gives such an object another name from where it is given away on, if more is done with it after
/// that: it is one that everybody has then.
///
/// ```text
/// Row row = new Row();            let mut row = Row::default();
/// row.name = name;                row.name = name;
///                                 let row = Rc::new(row);
/// rows.add(row);                  rows.push(row.clone());
/// byName.put(name, row);          by_name.insert(name, row);
/// ```
pub fn share(p: &mut Closed) {
    let mut found: Vec<Grown> = Vec::new();
    let mut known = find(p).writes;
    let tells = self::tells(p);
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let names = names_of(m);
        each_block(m, &mut |body| grown(body, &names, &tells, &mut found));
    }
    found.iter().for_each(|g| known.extend(&g.writes));
    // It is of no use where the objects of the class change later.
    let mut changing: HashSet<String> = HashSet::new();
    for ((class, _), m) in &p.methods {
        let ctor = m.kind == MethodKind::Ctor;
        let mut look = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Field { obj, class: of, .. } = &target.kind
                && !known.contains(&e.id)
                && !(ctor && matches!(obj.kind, ExprKind::This) && p.extends(class, of))
            {
                changing.insert(of.clone());
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    let related = |c: &str| changing.iter().any(|w| p.extends(c, w) || p.extends(w, c));
    found.retain(|g| !related(&g.class));
    let mut found: Vec<(ExprId, usize)> = found.into_iter().map(|g| (g.made, g.after)).collect();
    if found.is_empty() {
        return;
    }
    found.sort_unstable();
    drop(tells);
    let mut numbers = Numbers::take(p);
    for m in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        let taken: BTreeSet<String> = names_of(m).into_iter().map(str::to_string).collect();
        named_again(m, &found, &taken, &mut numbers);
    }
    numbers.give_back(p);
}

/// An object that is filled in first and then goes to several places.
struct Grown {
    made: ExprId,
    class: String,
    /// How many statements after the one that makes it only fill it in.
    after: usize,
    writes: Vec<ExprId>,
}

fn grown(body: &[Stmt], names: &[&str], tells: &HashSet<&MethodKey>, found: &mut Vec<Grown>) {
    for (i, s) in body.iter().enumerate() {
        let Some((name, init, class)) = made(s, names, tells) else { continue };
        let mut look = Look::new(name);
        look.block(&body[i + 1..], false);
        if look.stays {
            continue;
        }
        let mut look = Look::new(name);
        let first = body[i + 1..].iter().position(|s| {
            look.statement(s, false);
            look.given || !look.stays
        });
        let Some(after) = first else { continue };
        let mut before = Look::new(name);
        before.block(&body[i + 1..i + 1 + after], false);
        let mut writes = false;
        walk(&body[i + 1 + after..], &mut |e| writes |= is_written(e, name), &mut |_| {});
        if !writes && !before.writes.is_empty() {
            found.push(Grown { made: init.id, class: class.to_string(), after, writes: before.writes });
        }
    }
}

/// Whether the expression gives the local, or a field of it, another value.
fn is_written(e: &Expr, name: &str) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let (ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }) = &e.kind else { return false };
    is_it(target) || matches!(&target.kind, ExprKind::Field { obj, .. } if is_it(obj))
}

/// Puts the other names in.
fn named_again(
    body: &mut Vec<Stmt>,
    found: &[(ExprId, usize)],
    taken: &BTreeSet<String>,
    numbers: &mut Numbers,
) {
    for s in body.iter_mut() {
        for body in bodies_mut(s) {
            named_again(body, found, taken, numbers);
        }
    }
    let mut places: Vec<(usize, String, Type)> = Vec::new();
    for (i, s) in body.iter().enumerate() {
        if let StmtKind::Let { name, ty, init: Some(init) } = &s.kind
            && let Ok(at) = found.binary_search_by_key(&init.id, |f| f.0)
        {
            places.push((i + 1 + found[at].1, name.clone(), ty.clone()));
        }
    }
    places.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
    for (at, name, ty) in places {
        let new = crate::again::free_after(&name, taken);
        let mut rest = body.split_off(at);
        rewrite_stmts(&mut rest, &mut |e| {
            if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                e.kind = ExprKind::Local(new.clone());
            }
        });
        let line = rest[0].line;
        let init = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(name) };
        body.push(Stmt { line, kind: StmtKind::Let { name: new, ty, init: Some(init) } });
        body.append(&mut rest);
    }
}

/// The names that a method gives something, as often as it does.
fn names_of(body: &[Stmt]) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, .. } = &s.kind {
            names.push(name);
        }
    });
    names
}

/// The methods that give away the object they run on, or that call one on it that does. A constructor
/// that puts its object into a list is one: someone has it before `new` is done.
fn tells(p: &Closed) -> HashSet<&MethodKey> {
    let mut out: HashSet<&MethodKey> = HashSet::new();
    let mut callers: HashMap<MethodKey, Vec<&MethodKey>> = HashMap::new();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        // How often the object is named, and how often only for a field of it or to call a method.
        let (mut all, mut fine) = (0, 0);
        let is_this = |e: &Expr| usize::from(matches!(e.kind, ExprKind::This));
        let mut look = |e: &Expr| {
            all += is_this(e);
            match &e.kind {
                ExprKind::Field { obj, .. } => fine += is_this(obj),
                ExprKind::Call { recv: Some(recv), .. } if is_this(recv) == 1 => {
                    fine += 1;
                    crate::there::targets(p, e)
                        .into_iter()
                        .for_each(|to| callers.entry(to).or_default().push(k));
                }
                _ => {}
            }
        };
        walk(body, &mut look, &mut |_| {});
        if all > fine {
            out.insert(k);
        }
    }
    let mut open: Vec<&MethodKey> = out.iter().copied().collect();
    while let Some(k) = open.pop() {
        for caller in callers.get(k).into_iter().flatten() {
            if out.insert(caller) {
                open.push(caller);
            }
        }
    }
    out
}

/// The object that the statement makes, by its name, and its class. Nobody else has it so far.
fn made<'s>(
    s: &'s Stmt,
    names: &[&str],
    tells: &HashSet<&MethodKey>,
) -> Option<(&'s str, &'s Expr, &'s str)> {
    let StmtKind::Let { name, ty: ty @ Type::Class(class, _), init: Some(init) } = &s.kind else {
        return None;
    };
    let ExprKind::New { ctor, .. } = &init.kind else { return None };
    let made = init.ty == *ty && !tells.contains(&(class.clone(), ctor.clone()));
    (made && names.iter().filter(|n| *n == name).count() == 1).then_some((name, init, class))
}

/// Calls `f` on every list of statements.
fn each_block<'a>(body: &'a [Stmt], f: &mut dyn FnMut(&'a [Stmt])) {
    let within = |s: &'a Stmt, f: &mut dyn FnMut(&'a [Stmt])| match &s.kind {
        StmtKind::If { t, e, .. } => [t, e].into_iter().for_each(|b| f(b)),
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => f(body),
        StmtKind::Try { body, catches, last, .. } => {
            f(body);
            catches.iter().for_each(|c| f(&c.body));
            f(last);
        }
        _ => {}
    };
    f(body);
    let blocks = std::cell::RefCell::new(Vec::new());
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Lambda { body, .. } => blocks.borrow_mut().push(&body[..]),
            ExprKind::Match { arms, .. } => blocks.borrow_mut().extend(arms.iter().map(|a| &a.body[..])),
            _ => {}
        },
        &mut |s| within(s, &mut |b| blocks.borrow_mut().push(b)),
    );
    blocks.into_inner().into_iter().for_each(f);
}

/// What becomes of one object, in the order in which it does.
struct Look<'a> {
    name: &'a str,
    /// Someone else has it by now.
    given: bool,
    /// Nothing touches it after that.
    stays: bool,
    /// What is thrown can be caught where the object still is.
    caught: bool,
    writes: Vec<ExprId>,
    /// Where it is given away.
    all: Vec<ExprId>,
}

impl<'a> Look<'a> {
    fn new(name: &'a str) -> Look<'a> {
        Look { name, given: false, stays: true, caught: false, writes: Vec::new(), all: Vec::new() }
    }

    /// `again`: it runs more than once for one object. Says whether the block always leaves.
    fn block(&mut self, body: &[Stmt], again: bool) -> bool {
        let mut leaves = false;
        for s in body {
            leaves |= self.statement(s, again);
        }
        leaves
    }

    fn statement(&mut self, s: &Stmt, again: bool) -> bool {
        let before = self.given;
        match &s.kind {
            StmtKind::Return(_) | StmtKind::Throw(_) => {
                stmt_parts(s, &mut |p| self.part(p, again));
                // Nothing comes after it, but what catches it.
                self.given = before || self.given && self.caught;
                true
            }
            StmtKind::If { c, t, e } => {
                self.expr(c, again);
                let before = self.given;
                let gone = self.block(t, again);
                let given = std::mem::replace(&mut self.given, before) && !gone;
                let gone_too = self.block(e, again);
                self.given = given || self.given && !gone_too;
                gone && gone_too
            }
            StmtKind::Block(body) => self.block(body, again),
            StmtKind::Break(None) | StmtKind::Continue(None) => true,
            StmtKind::Try { .. } => {
                let caught = std::mem::replace(&mut self.caught, true);
                stmt_parts(s, &mut |p| self.part(p, again));
                self.caught = caught;
                false
            }
            StmtKind::Loop { .. } | StmtKind::Each { .. } => {
                stmt_parts(s, &mut |p| self.part(p, true));
                false
            }
            _ => {
                stmt_parts(s, &mut |p| self.part(p, again));
                false
            }
        }
    }

    fn part(&mut self, p: Part, again: bool) {
        match p {
            Part::Expr(e) => self.expr(e, again),
            Part::Stmt(s) => _ = self.statement(s, again),
        }
    }

    fn is_it(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Local(n) if n == self.name)
    }

    fn touched(&mut self) {
        self.stays &= !self.given;
    }

    fn expr(&mut self, e: &Expr, again: bool) {
        match &e.kind {
            ExprKind::Assign { target, value } if self.is_field(target) => {
                self.expr(value, again);
                self.touched();
                self.writes.push(e.id);
            }
            ExprKind::Update { target, value, .. } if self.is_field(target) => {
                self.touched();
                self.expr(value, again);
                self.touched();
                self.writes.push(e.id);
            }
            _ if self.is_field(e) => self.touched(),
            _ if self.is_it(e) => {
                self.touched();
                self.stays &= !again;
                self.given = true;
                self.all.push(e.id);
            }
            // What runs later, or works on the object itself.
            ExprKind::Lambda { body, .. } => {
                walk(body, &mut |e| self.stays &= !self.is_it(e), &mut |_| {});
            }
            ExprKind::Call { recv: Some(recv), .. } if self.is_it(recv) => self.stays = false,
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } if self.is_it(target) => {
                self.stays = false;
            }
            _ => parts(e, &mut |p| self.part(p, again)),
        }
    }

    fn is_field(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Field { obj, .. } if self.is_it(obj))
    }
}
