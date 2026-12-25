//! Declares each local where it first gets a value. Java's older style, and that of many languages,
//! declares what a function uses at its top, or gives a local a value that nothing reads because it
//! gets another one first; `let` stands where the value is known, and in the block that needs it.

use crate::infer::pure;
use crate::ir::*;
use std::collections::BTreeSet;

pub fn sink(body: &mut Vec<Stmt>, names: &mut BTreeSet<String>) {
    // From the last one on, so that two that one statement needs do not go past each other for ever.
    for at in (0..body.len()).rev() {
        if let StmtKind::Let { name, init, .. } = &body[at].kind
            && idle(init.as_ref(), name, &body[at + 1..])
            && let Some(first) = body[at + 1..].iter().position(|s| mentions(std::slice::from_ref(s), name))
        {
            let name = name.clone();
            let mut kept = body.remove(at);
            if let StmtKind::Let { init, .. } = &mut kept.kind {
                *init = None;
            }
            let first = at + first;
            tried(&mut body[first], &mut kept, &name, names);
            if matches!(kept.kind, StmtKind::Let { init: Some(_), .. }) {
                body.insert(at, kept);
                continue;
            }
            let only = !mentions(&body[first + 1..], &name);
            if only && enter(&mut body[first], &kept, &name, names) {
                continue;
            }
            if let StmtKind::Let { init, .. } = &mut kept.kind
                && let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) =
                    &mut body[first].kind
                && matches!(&target.kind, ExprKind::Local(n) if *n == name)
                && !names_it(value, &name)
            {
                let nothing = Expr { id: 0, ty: Type::Void, line: value.line, kind: ExprKind::Null };
                *init = Some(std::mem::replace(value, nothing));
                kept.line = body[first].line;
                body[first] = kept;
            } else {
                body.insert(first, kept);
            }
        }
    }
    for s in body {
        for inner in lists(s) {
            sink(inner, names);
        }
        inner_bodies(s, &mut |b| sink(b, names));
    }
}

/// Whether the value that the local begins with, if there is one, is read by nothing.
fn idle(init: Option<&Expr>, name: &str, rest: &[Stmt]) -> bool {
    // What fails can leave a `try` before the local has its value: Rust wants to see one.
    let tried = |s: &Stmt| matches!(&s.kind, StmtKind::Try { body, .. } if assigned(body, name));
    init.is_none_or(|e| {
        constant(e)
            && Look(name).block(rest, false).is_some()
            && assigned(rest, name)
            && !holds(rest, &mut |s| tried(s))
    })
}

fn declares(body: &[Stmt], name: &str) -> bool {
    holds(body, &mut |s| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name))
}

fn holds(body: &[Stmt], what: &mut dyn FnMut(&Stmt) -> bool) -> bool {
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| found |= what(s));
    found
}

fn constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Cast(e) | ExprKind::Unary { e, .. } => pure(e) && constant(e),
        _ => false,
    }
}

/// Makes the assignment to the local the last thing that a `try` does, so that the local can be what
/// the `try` gives; where that cannot be, the local is empty until then.
fn tried(s: &mut Stmt, declared: &mut Stmt, name: &str, names: &mut BTreeSet<String>) {
    let StmtKind::Try { body, .. } = &mut s.kind else { return };
    if !assigned(body, name) {
        return;
    }
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let gives = |s: &Stmt| {
        matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if is_it(target) && !names_it(value, name))
    };
    let StmtKind::Let { ty, init, .. } = &mut declared.kind else { return };
    // A `try` gives one local alone.
    let other = body.last().is_some_and(|s| {
        !gives(s)
            && matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. })
                if matches!(&target.kind, ExprKind::Local(n) if !declares(body, n)))
    });
    let Some(at) = body.iter().position(gives).filter(|_| !other) else {
        if matches!(ty, Type::Class(..)) {
            *init = Some(Expr { id: 0, ty: Type::Null, line: s.line, kind: ExprKind::Null });
        }
        return;
    };
    if at + 1 == body.len() || mentions(&body[..at], name) || assigned(&body[at + 1..], name) {
        return;
    }
    let mut n = 2;
    while !names.insert(format!("{name}#{n}")) {
        n += 1;
    }
    let new = format!("{name}#{n}");
    let mut last = body[at].clone();
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &mut last.kind else {
        return;
    };
    let held = Expr { id: 0, kind: ExprKind::Local(new.clone()), ..(**target).clone() };
    let value = std::mem::replace(&mut **value, held);
    body[at].kind = StmtKind::Let { name: new.clone(), ty: ty.clone(), init: Some(value) };
    let mut after = body.split_off(at + 1);
    rewrite_stmts(&mut after, &mut |e| {
        if matches!(&e.kind, ExprKind::Local(x) if x == name) {
            e.kind = ExprKind::Local(new.clone());
        }
    });
    body.append(&mut after);
    body.push(last);
}

/// Moves the declaration into the blocks of the statement that name the local, if nothing else in it
/// does, and no block hands a value on to when it runs again.
fn enter(s: &mut Stmt, declared: &Stmt, name: &str, names: &mut BTreeSet<String>) -> bool {
    let mut outside = false;
    own_exprs(s, &mut |e| outside |= names_it(e, name));
    let again = match &s.kind {
        StmtKind::Loop { update, .. } if mentions(update, name) => return false,
        StmtKind::Loop { .. } | StmtKind::Each { .. } => true,
        _ => false,
    };
    if outside {
        return false;
    }
    let mut lists = lists(s);
    lists.retain(|b| mentions(b, name));
    if lists.is_empty() || again && Look(name).block(lists[0], false).is_none() {
        return false;
    }
    for (i, list) in lists.into_iter().enumerate() {
        let mut declared = declared.clone();
        if i > 0 {
            let mut n = 2;
            while !names.insert(format!("{name}#{n}")) {
                n += 1;
            }
            let new = format!("{name}#{n}");
            rewrite_stmts(list, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(x) if x == name) {
                    e.kind = ExprKind::Local(new.clone());
                }
            });
            if let StmtKind::Let { name, .. } = &mut declared.kind {
                *name = new;
            }
        }
        list.insert(0, declared);
    }
    true
}

/// The lists of statements directly in the statement.
fn lists(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match &mut s.kind {
        StmtKind::If { t, e, .. } => vec![t, e],
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => vec![body],
        StmtKind::Try { body, catches, last, .. } => {
            let mut out = vec![body];
            out.extend(catches.iter_mut().map(|c| &mut c.body));
            out.push(last);
            out
        }
        _ => Vec::new(),
    }
}

fn mentions(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

fn names_it(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

fn assigned(body: &[Stmt], name: &str) -> bool {
    crate::specialize::assigns(body, name)
}

/// Follows a local that has no value yet: the answers say whether it has one afterwards, and are
/// `None` where something can read it before.
struct Look<'a>(&'a str);

impl Look<'_> {
    fn block(&self, body: &[Stmt], mut set: bool) -> Option<bool> {
        for s in body {
            if set {
                break;
            }
            set = self.stmt(s)?;
        }
        Some(set)
    }

    fn stmt(&self, s: &Stmt) -> Option<bool> {
        Some(match &s.kind {
            StmtKind::Let { init, .. } => self.maybe(init.as_ref())?,
            StmtKind::Expr(e) => self.expr(e)?,
            StmtKind::Return(e) => {
                self.maybe(e.as_ref())?;
                true
            }
            StmtKind::Throw(e) | StmtKind::Yield(e) => {
                self.expr(e)?;
                true
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => true,
            StmtKind::If { c, t, e } => {
                let set = self.expr(c)?;
                let (t, e) = (self.block(t, set)?, self.block(e, set)?);
                t && e
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                let set = if *after { false } else { self.maybe(cond.as_ref())? };
                let inside = self.block(body, set)?;
                // A `continue` comes here without what the rest of the body does.
                let jumps = !inside || goes_on(body);
                let inside = if jumps { set } else { inside };
                if *after {
                    self.after(cond.as_ref(), inside)?;
                }
                self.block(update, inside)?;
                set
            }
            StmtKind::Each { over, body, .. } => {
                let set = self.expr(over)?;
                self.block(body, set)?;
                set
            }
            StmtKind::Block(body) => self.block(body, false)?,
            StmtKind::Labeled { body, .. } => {
                self.block(body, false)?;
                false
            }
            StmtKind::Try { resources, body, catches, last } => {
                let mut set = false;
                for r in resources {
                    set = self.after(Some(&r.init), set)?;
                }
                let mut all = self.block(body, set)?;
                for c in catches {
                    all &= self.block(&c.body, false)?;
                }
                let last = self.block(last, false)?;
                all || last
            }
            StmtKind::Construct { args, .. } => {
                let mut set = false;
                for a in args {
                    set = self.after(Some(a), set)?;
                }
                set
            }
            StmtKind::Fields => false,
        })
    }

    fn maybe(&self, e: Option<&Expr>) -> Option<bool> {
        e.map_or(Some(false), |e| self.expr(e))
    }

    fn after(&self, e: Option<&Expr>, set: bool) -> Option<bool> {
        if set { Some(true) } else { self.maybe(e) }
    }

    fn expr(&self, e: &Expr) -> Option<bool> {
        if !names_it(e, self.0) {
            return Some(false);
        }
        match &e.kind {
            ExprKind::Assign { target, value } if matches!(&target.kind, ExprKind::Local(n) if n == self.0) =>
            {
                self.expr(value)?;
                Some(true)
            }
            ExprKind::Logic { l, r, .. } => {
                let set = self.expr(l)?;
                self.after(Some(r), set)?;
                Some(set)
            }
            ExprKind::Cond { c, t, e } => {
                let set = self.expr(c)?;
                let (t, e) = (self.after(Some(t), set)?, self.after(Some(e), set)?);
                Some(t && e)
            }
            ExprKind::Match { subject, arms } => {
                let set = self.expr(subject)?;
                let mut all = arms.iter().any(|a| a.pats.iter().any(|p| matches!(p, Pat::Default)));
                for a in arms {
                    let guard = self.after(a.guard.as_ref(), set)?;
                    all &= self.block(&a.body, guard)?;
                }
                Some(set || all)
            }
            ExprKind::Local(_) | ExprKind::Lambda { .. } => None,
            _ => {
                let mut parts = Vec::new();
                children(e, &mut |e| parts.push(e), &mut |_| {});
                let mut set = false;
                for part in parts {
                    set = self.after(Some(part), set)?;
                }
                Some(set)
            }
        }
    }
}

/// Whether a `continue` is somewhere in the body.
fn goes_on(body: &[Stmt]) -> bool {
    holds(body, &mut |s| matches!(s.kind, StmtKind::Continue(_)))
}
