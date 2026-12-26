//! What is left of a list once a loop has gone through a part of it: `while (i < a.length) out[k++] = a[i++];`
//! after a merge. It is a loop that counts, too, `for i in i..a.len()`, if nothing asks for `i` afterwards.
//!
//! And whether a position is certainly in the list or right behind it, so that `a[i..]` is there.

use crate::ir::*;
use crate::specialize::{Closed, assigns};
use hashbrown::HashSet;

/// Makes such loops ones that count.
pub fn improve(p: &mut Closed) {
    let mut next = p.exprs;
    let mut grows = false;
    crate::dissolve::each_expr(p, &mut |e| {
        grows |= matches!(&e.kind, ExprKind::Op(op, _) if op == "array.push");
    });
    for m in p.methods.values_mut() {
        let given: HashSet<String> = m.params.iter().map(|q| q.name.clone()).collect();
        if let Some(body) = &mut m.body {
            within(body, given, grows, &mut next);
        }
    }
    p.exprs = next;
}

/// `own`: the variables that are there for these statements only. `grows`: whether there are arrays that
/// have become lists.
fn within(body: &mut [Stmt], mut own: HashSet<String>, grows: bool, next: &mut ExprId) {
    for at in 0..body.len() {
        let counted = counts(&body[at], &body[at + 1..], grows);
        if let Some((name, line)) = counted.filter(|(name, _)| own.contains(name)) {
            let mut id = || {
                *next += 1;
                *next
            };
            let new = format!("{name}'{}", id());
            let StmtKind::Loop { cond: Some(cond), update, body: round, .. } = &mut body[at].kind else {
                unreachable!("it is a loop that counts")
            };
            let ExprKind::Binary { l, .. } = &cond.kind else { unreachable!("it has a bound") };
            let ty = l.ty.clone();
            let local =
                |id, name: &str| Expr { id, ty: ty.clone(), line, kind: ExprKind::Local(name.to_string()) };
            step_out(round, &name);
            let mut renamed = |e: &mut Expr| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                    e.kind = ExprKind::Local(new.clone());
                }
            };
            rewrite(cond, &mut renamed);
            rewrite_stmts(round, &mut renamed);
            let step = ExprKind::Update {
                target: Box::new(local(id(), &new)),
                op: BinOp::Add,
                value: Box::new(Expr { id: id(), ty: ty.clone(), line, kind: ExprKind::Int(1) }),
                at: ty.clone(),
                post: false,
            };
            update.push(Stmt {
                line,
                kind: StmtKind::Expr(Expr { id: id(), ty: ty.clone(), line, kind: step }),
            });
            let start = StmtKind::Let { name: new, ty: ty.clone(), init: Some(local(id(), &name)) };
            let round = std::mem::replace(&mut body[at].kind, StmtKind::Block(Vec::new()));
            body[at].kind =
                StmtKind::Block(vec![Stmt { line, kind: start }, Stmt { line: body[at].line, kind: round }]);
        }
        match &mut body[at].kind {
            StmtKind::Let { name, .. } => _ = own.insert(name.clone()),
            _ => {
                own_bodies(&mut body[at], &mut |b| within(b, HashSet::new(), grows, next));
                inner_bodies(&mut body[at], &mut |b| within(b, HashSet::new(), grows, next));
            }
        }
    }
}

/// The variable that the loop counts up by one, at the end of each round, if nothing asks for it later;
/// and its line.
fn counts(s: &Stmt, later: &[Stmt], grows: bool) -> Option<(String, u32)> {
    let StmtKind::Loop { label, cond: Some(cond), update, body, after: false } = &s.kind else { return None };
    let ExprKind::Binary { op: BinOp::Lt | BinOp::Le, l, r } = &cond.kind else { return None };
    let ExprKind::Local(name) = &l.kind else { return None };
    let fine = update.is_empty()
        && l.ty == Type::I32
        && !later.iter().any(|s| mentions(s, name))
        && stays(r, body, grows)
        && goes_on(body, label.as_deref())
        && stepping(body, name).is_some();
    fine.then(|| (name.clone(), s.line))
}

fn mentions(s: &Stmt, name: &str) -> bool {
    let mut found = false;
    walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// Whether the bound of a loop is the same after each round.
fn stays(bound: &Expr, body: &[Stmt], grows: bool) -> bool {
    match &bound.kind {
        ExprKind::Int(_) => true,
        ExprKind::Local(n) => bound.ty.is_prim() && !assigns(body, n),
        ExprKind::Op(op, args) => match &args[..] {
            [Expr { kind: ExprKind::Local(n), ty, .. }] => {
                !assigns(body, n)
                    && match op.as_str() {
                        // The characters of a builder change.
                        "str.len" => *ty == Type::Str,
                        "array.len" => !grows || read(body, n),
                        "len" => read(body, n),
                        _ => false,
                    }
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether the statements only ask for the elements of the list and how many there are, or put others
/// into their places.
fn read(body: &[Stmt], list: &str) -> bool {
    let (mut all, mut reads) = (0, 0);
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == list);
    walk(
        body,
        &mut |e| {
            all += usize::from(is(e));
            if let ExprKind::Op(op, args) = &e.kind
                && matches!(op.as_str(), "list.get" | "list.set" | "len" | "is_empty" | "array.len")
            {
                reads += usize::from(is(&args[0]));
            }
            if let ExprKind::Index { array, .. } = &e.kind {
                reads += usize::from(is(array));
            }
        },
        &mut |_| {},
    );
    all == reads
}

/// Whether each round comes to the end of the body, but for what leaves the loop.
fn goes_on(body: &[Stmt], label: Option<&str>) -> bool {
    body.iter().all(|s| match &s.kind {
        StmtKind::Continue(to) => to.is_some() && to.as_deref() != label,
        StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => {
            let mut found = false;
            walk(body, &mut |_| {}, &mut |s| {
                found |= matches!(&s.kind, StmtKind::Continue(Some(to)) if Some(to.as_str()) == label);
            });
            !found
        }
        StmtKind::If { t, e, .. } => goes_on(t, label) && goes_on(e, label),
        StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => goes_on(b, label),
        StmtKind::Try { body, catches, last, .. } => {
            goes_on(body, label) && catches.iter().all(|c| goes_on(&c.body, label)) && goes_on(last, label)
        }
        _ => true,
    })
}

/// `i++`
fn is_step(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Update { target, op: BinOp::Add, value, .. }
        if matches!(&target.kind, ExprKind::Local(n) if n == name) && matches!(value.kind, ExprKind::Int(1)))
}

/// Where the only change of the variable is, a step: `i++;`, or `out[k++] = a[i++];`, with nothing after
/// it that asks for the variable.
fn stepping(body: &[Stmt], name: &str) -> Option<usize> {
    let at = body.iter().rposition(|s| mentions(s, name))?;
    let StmtKind::Expr(last) = &body[at].kind else { return None };
    (!assigns(&body[..at], name) && steps(last, name) && (body.len() > 1 || !is_step(last, name)))
        .then_some(at)
}

fn steps(last: &Expr, name: &str) -> bool {
    if is_step(last, name) {
        return true;
    }
    let (mut all, mut post, mut maybe) = (0, 0, 0);
    let named = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    walk_expr(
        last,
        &mut |e| {
            all += usize::from(named(e));
            post += usize::from(is_step(e, name) && matches!(e.kind, ExprKind::Update { post: true, .. }));
            // What only happens sometimes, or later.
            let some: Vec<&Expr> = match &e.kind {
                ExprKind::Cond { t, e, .. } => vec![t, e],
                ExprKind::Logic { r, .. } => vec![r],
                ExprKind::Lambda { .. } | ExprKind::Match { .. } => vec![e],
                _ => Vec::new(),
            };
            some.iter().for_each(|e| walk_expr(e, &mut |e| maybe += usize::from(named(e)), &mut |_| {}));
        },
        &mut |_| {},
    );
    all == 1 && post == 1 && maybe == 0
}

/// Takes that step away.
fn step_out(body: &mut Vec<Stmt>, name: &str) {
    let at = stepping(body, name).expect("it has a step");
    if matches!(&body[at].kind, StmtKind::Expr(e) if is_step(e, name)) {
        body.remove(at);
        return;
    }
    rewrite_stmt(&mut body[at], &mut |e| {
        if is_step(e, name)
            && let ExprKind::Update { target, .. } = &e.kind
        {
            *e = (**target).clone();
        }
    });
}

/// Whether the variable is never more than the length of the list or the array: it begins at 0, and goes
/// up by one only in loops that go on while it is less.
pub fn never_beyond(m: &Method, name: &str, list: &Expr) -> bool {
    let (ExprKind::Local(of), Some(body)) = (&list.kind, &m.body) else { return false };
    // It is one list all the time that the variable is there.
    let makes = |s: &Stmt, n: &str| matches!(&s.kind, StmtKind::Let { name, .. } if name == n);
    let mut one = m.params.iter().any(|q| q.name == *of) || body.iter().any(|s| makes(s, of));
    if !one {
        crate::nexts::lists(body, &mut |list| {
            one |= list.iter().any(|s| makes(s, of)) && list.iter().any(|s| makes(s, name));
        });
    }
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let (mut others, mut made, mut elsewhere) = (false, 0, false);
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                others |= is(target) && !is_step(e, name);
            }
            _ => {}
        },
        &mut |s| {
            if let StmtKind::Let { name: n, init, .. } = &s.kind
                && n == name
            {
                made += 1;
                elsewhere |= !matches!(init, Some(Expr { kind: ExprKind::Int(0), .. }));
            }
        },
    );
    let lists = !matches!(list.ty, Type::Array(_));
    one && !others
        && !elsewhere
        && made == 1
        && !assigns(body, of)
        && if lists { read(body, of) } else { !resized(body, of) }
        && most(body, name, of).is_some_and(|m| m.0 == 0)
}

/// Whether the statements make the array longer or shorter, which is a list then.
fn resized(body: &[Stmt], array: &str) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            found |= matches!(&e.kind, ExprKind::Op(op, args) if crate::plan::resizes(op)
                && matches!(&args[0].kind, ExprKind::Local(n) if n == array));
        },
        &mut |_| {},
    );
    found
}

/// How many steps are made without a test before, at the most, and whether there are loops that make
/// some and test each; or `None` where a step can go too far.
fn most(body: &[Stmt], name: &str, of: &str) -> Option<(usize, bool)> {
    let steps = |e: &Expr| {
        let mut n = 0;
        walk_expr(e, &mut |e| n += usize::from(is_step(e, name)), &mut |_| {});
        n
    };
    let (mut sum, mut loops) = (0, false);
    for s in body {
        let one = match &s.kind {
            StmtKind::If { c, t, e } => {
                let (t, e) = (most(t, name, of)?, most(e, name, of)?);
                (steps(c) + t.0.max(e.0), t.1 || e.1)
            }
            StmtKind::Loop { cond, update, body, .. } => {
                let (one, more) = (most(body, name, of)?, most(update, name, of)?);
                let tested = cond.as_ref().is_some_and(|c| tests(c, name, of));
                match (cond.as_ref().map_or(0, steps), one.0 + more.0, one.1 || more.1) {
                    (0, 0, inside) => (0, inside),
                    // It is at the end at the most afterwards, but no more than that.
                    (0, 1, false) if tested => (0, true),
                    _ => return None,
                }
            }
            StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => most(b, name, of)?,
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) | StmtKind::Let { init: Some(e), .. } => {
                (steps(e), false)
            }
            _ => {
                let mut n = 0;
                walk_stmt(s, &mut |e| n += usize::from(is_step(e, name)), &mut |_| {});
                if n > 0 {
                    return None;
                }
                (0, false)
            }
        };
        (sum, loops) = (sum + one.0, loops || one.1);
    }
    Some((sum, loops))
}

/// Whether the condition holds only as long as the variable is less than the length of the list.
fn tests(c: &Expr, name: &str, of: &str) -> bool {
    match &c.kind {
        ExprKind::Logic { and: true, l, r } => tests(l, name, of) || tests(r, name, of),
        ExprKind::Binary { op: BinOp::Lt, l, r } => {
            matches!(&l.kind, ExprKind::Local(n) if n == name)
                && matches!(&r.kind, ExprKind::Op(op, args) if matches!(op.as_str(), "len" | "array.len")
                    && matches!(&args[0].kind, ExprKind::Local(n) if n == of))
        }
        _ => false,
    }
}
