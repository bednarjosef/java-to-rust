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
//! The methods of the class can fill it in as well, `settings.ship("DE", 5)`, if nothing calls them on
//! an object that others have.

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
    /// The classes whose objects something changes, or may change, once others can have them.
    changing: HashSet<String>,
}

impl Young {
    /// Whether everything that changes objects of the class does it before anyone else has them.
    pub fn whole(&self, p: &Closed, class: &str) -> bool {
        !self.changing.iter().any(|c| p.extends(class, c) || p.extends(c, class))
    }
}

/// Finds all such objects of the program.
pub fn find(p: &Closed) -> Young {
    let mut out = Young::default();
    let fills = Fills::find(p);
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let names = names_of(m);
        each_block(m, &mut |body| {
            for (i, s) in body.iter().enumerate() {
                let Some((name, init, _)) = made(s, &names, &fills) else { continue };
                let mut look = Look::new(name, &fills);
                look.block(&body[i + 1..], false);
                if look.stays && !look.writes.is_empty() {
                    out.made.insert(init.id);
                    out.writes.extend(look.writes);
                    out.given.extend(look.all);
                }
            }
        });
    }
    out.changing = changing(p, &fills, &out.writes);
    out
}

/// What the methods of the program do to the object that they run on.
struct Fills<'a> {
    p: &'a Closed,
    /// Those that give it away.
    tells: HashSet<&'a MethodKey>,
    /// Those that change it.
    fills: HashSet<MethodKey>,
}

impl<'a> Fills<'a> {
    fn find(p: &'a Closed) -> Fills<'a> {
        let mut out = Fills { p, tells: tells(p), fills: HashSet::new() };
        // Those that call another one on it, or on something in it.
        let mut calls: Vec<(&MethodKey, MethodKey)> = Vec::new();
        for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Instance) {
            let body = m.body.as_deref().unwrap_or_default();
            let names = lending(body);
            let mut look = |e: &Expr| {
                let Some(on) = changed(e) else { return };
                let mut this = false;
                path(on, &names, &mut |x| this |= matches!(x.kind, ExprKind::This));
                if !this {
                    return;
                }
                if matches!(e.kind, ExprKind::Call { .. }) {
                    calls.extend(crate::there::targets(p, e).into_iter().map(|to| (k, to)));
                } else {
                    out.fills.insert(k.clone());
                }
            };
            walk(body, &mut look, &mut |_| {});
        }
        loop {
            let more: Vec<MethodKey> = calls
                .iter()
                .filter(|(from, to)| out.fills.contains(to) && !out.fills.contains(*from))
                .map(|(from, _)| (*from).clone())
                .collect();
            if more.is_empty() {
                return out;
            }
            out.fills.extend(more);
        }
    }

    /// Whether the call can change the object that it is made on, and whether it can give it away.
    fn of(&self, call: &Expr) -> (bool, bool) {
        let to = crate::there::targets(self.p, call);
        (
            to.iter().any(|k| self.fills.contains(k)),
            to.is_empty() || to.iter().any(|k| self.tells.contains(k)),
        )
    }
}

/// What the expression changes something of, or can change if it is a call of a method.
fn changed(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
            ExprKind::Field { obj, .. } => Some(obj),
            ExprKind::Index { array, .. } => Some(array),
            _ => None,
        },
        ExprKind::Op(name, args) if crate::touches::changes(name) => args.first(),
        ExprKind::Call { recv: Some(recv), .. } => Some(recv),
        _ => None,
    }
}

/// The locals that stand for something in an object: `List<Row> rows = table.rows;`.
fn lending(body: &[Stmt]) -> HashMap<&str, &Expr> {
    let mut out = HashMap::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(init), .. } = &s.kind
            && !init.ty.is_prim()
            && !matches!(init.kind, ExprKind::New { .. })
        {
            out.insert(name.as_str(), init);
        }
    });
    out
}

/// Calls `f` on `e` and on all that it is a part of.
fn path<'a>(e: &'a Expr, names: &HashMap<&'a str, &'a Expr>, f: &mut dyn FnMut(&'a Expr)) {
    let mut at = Some(e);
    // A local that is made of itself leads nowhere.
    for _ in 0..32 {
        let Some(e) = at else { return };
        f(e);
        at = match &e.kind {
            ExprKind::Field { obj: e, .. } | ExprKind::Index { array: e, .. } | ExprKind::Cast(e) => Some(e),
            ExprKind::Op(_, args) => args.first(),
            ExprKind::Call { recv, .. } => recv.as_deref(),
            ExprKind::Local(n) => names.get(n.as_str()).copied(),
            _ => None,
        };
    }
}

/// The classes of objects that something changes, or may change, when others can have them. `known`: the
/// changes that are before that.
fn changing(p: &Closed, fills: &Fills, known: &HashSet<ExprId>) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    let mut look = |method: Option<(&MethodKey, &Method)>, body: &[Stmt]| {
        // What a method does to its own object is looked at where it is called, but for what a function
        // does that it makes.
        let own = |class: &str| {
            method.is_some_and(|(k, m)| {
                (m.kind == MethodKind::Ctor || fills.fills.contains(k)) && p.extends(&k.0, class)
            })
        };
        let names = lending(body);
        let mut later: HashSet<*const Expr> = HashSet::new();
        let mut see = |e: &Expr| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(body, &mut |e| _ = later.insert(std::ptr::from_ref(e)), &mut |_| {});
            }
            let Some(on) = changed(e).filter(|_| !known.contains(&e.id)) else { return };
            if matches!(e.kind, ExprKind::Call { .. }) && !fills.of(e).0 {
                return;
            }
            let later = later.contains(&std::ptr::from_ref(e));
            path(on, &names, &mut |x| {
                if let Type::Class(c, _) = &x.ty
                    && (later || !matches!(x.kind, ExprKind::This) || !own(c))
                {
                    out.insert(c.clone());
                }
            });
        };
        walk(body, &mut see, &mut |_| {});
    };
    for (k, m) in &p.methods {
        look(Some((k, m)), m.body.as_deref().unwrap_or_default());
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        look(None, &[Stmt { line: init.line, kind: StmtKind::Expr(init.clone()) }]);
    }
    // What the library calls, it calls on whatever has the method.
    out.extend(p.unsaid().filter(|k| fills.fills.contains(*k)).map(|k| k.0.clone()));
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
    let fills = Fills::find(p);
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let names = names_of(m);
        each_block(m, &mut |body| grown(body, &names, &fills, &mut found));
    }
    found.iter().for_each(|g| known.extend(&g.writes));
    // It is of no use where the objects of the class change later.
    let changing = changing(p, &fills, &known);
    let related = |c: &str| changing.iter().any(|w| p.extends(c, w) || p.extends(w, c));
    found.retain(|g| !related(&g.class));
    let mut found: Vec<(ExprId, usize)> = found.into_iter().map(|g| (g.made, g.after)).collect();
    if found.is_empty() {
        return;
    }
    found.sort_unstable();
    drop(fills);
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

fn grown(body: &[Stmt], names: &[&str], fills: &Fills, found: &mut Vec<Grown>) {
    for (i, s) in body.iter().enumerate() {
        let Some((name, init, class)) = made(s, names, fills) else { continue };
        let mut look = Look::new(name, fills);
        look.block(&body[i + 1..], false);
        if look.stays {
            continue;
        }
        let mut look = Look::new(name, fills);
        let first = body[i + 1..].iter().position(|s| {
            look.statement(s, false);
            look.given || !look.stays
        });
        let Some(after) = first else { continue };
        let mut before = Look::new(name, fills);
        before.block(&body[i + 1..i + 1 + after], false);
        let mut writes = false;
        walk(&body[i + 1 + after..], &mut |e| writes |= is_written(e, name, fills), &mut |_| {});
        if !writes && !before.writes.is_empty() {
            found.push(Grown { made: init.id, class: class.to_string(), after, writes: before.writes });
        }
    }
}

/// Whether the expression gives the local, or a field of it, another value, or has a method do that.
fn is_written(e: &Expr, name: &str, fills: &Fills) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    if let ExprKind::Call { recv: Some(recv), .. } = &e.kind {
        return is_it(recv) && fills.of(e).0;
    }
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
fn made<'s>(s: &'s Stmt, names: &[&str], fills: &Fills) -> Option<(&'s str, &'s Expr, &'s str)> {
    let StmtKind::Let { name, ty: ty @ Type::Class(class, _), init: Some(init) } = &s.kind else {
        return None;
    };
    let ExprKind::New { ctor, .. } = &init.kind else { return None };
    let made = init.ty == *ty && !fills.tells.contains(&(class.clone(), ctor.clone()));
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
    fills: &'a Fills<'a>,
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
    fn new(name: &'a str, fills: &'a Fills<'a>) -> Look<'a> {
        let (writes, all) = (Vec::new(), Vec::new());
        Look { name, fills, given: false, stays: true, caught: false, writes, all }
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
        if !matches!(e.kind, ExprKind::Call { .. }) && changed(e).is_some_and(|on| self.is_within(on)) {
            self.writes.push(e.id);
        }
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
            ExprKind::Call { recv: Some(recv), args, .. } if self.is_it(recv) => {
                self.touched();
                args.iter().for_each(|a| self.expr(a, again));
                self.touched();
                match self.fills.of(e) {
                    (_, true) => self.stays = false,
                    (true, false) => self.writes.push(e.id),
                    _ => {}
                }
            }
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } if self.is_it(target) => {
                self.stays = false;
            }
            _ => parts(e, &mut |p| self.part(p, again)),
        }
    }

    /// Whether it is a container that the object holds, or one within that.
    fn is_within(&self, e: &Expr) -> bool {
        match &e.kind {
            _ if matches!(e.ty, Type::Class(..)) => false,
            ExprKind::Field { obj, .. } if self.is_it(obj) => true,
            ExprKind::Index { array: e, .. } | ExprKind::Cast(e) => self.is_within(e),
            ExprKind::Op(_, args) => args.first().is_some_and(|e| self.is_within(e)),
            _ => false,
        }
    }

    fn is_field(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Field { obj, .. } if self.is_it(obj))
    }
}
