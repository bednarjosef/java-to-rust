//! The latest value of a variable that has none at first:
//!
//! ```text
//! last = read(line, last);        let row = read(line, last);
//! rows.put(last.name, last);      rows.insert(row.name.clone(), row.clone());
//!                                 last = Some(row);
//! ```
//!
//! What a round of a loop makes is there for the rest of the round, and only the next round finds it in
//! the variable. It has a name of its own until then.

use crate::dissolve::Numbers;
use crate::infer::{Facts, breaks};
use crate::ir::*;
use crate::specialize::{Closed, assigns};
use hashbrown::HashSet;

/// Where a variable gets such a value, by the assignment, and how many statements after it read it.
struct Latest {
    assignment: ExprId,
    reads: usize,
    /// Nothing comes after those.
    leaves: bool,
}

pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut found: Vec<Latest> = Vec::new();
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let mut tries = false;
        walk(m, &mut |_| {}, &mut |s| tries |= matches!(s.kind, StmtKind::Try { .. }));
        // What fails in between leaves the variable as it was.
        if !tries {
            in_block(m, f, &mut found);
            walk(m, &mut |_| {}, &mut |s| blocks(s, &mut |b| in_block(b, f, &mut found)));
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_unstable_by_key(|l| l.assignment);
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    for m in out.methods.values_mut() {
        let mut taken: HashSet<String> = m.params.iter().map(|q| q.name.clone()).collect();
        let Some(body) = &mut m.body else { continue };
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
                taken.insert(name.clone());
            }
        });
        named(body, &found, &mut taken, &mut numbers);
    }
    numbers.give_back(&mut out);
    Some(out)
}

fn blocks<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a [Stmt])) {
    match &s.kind {
        StmtKind::If { t, e, .. } => [t, e].into_iter().for_each(|b| f(b)),
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => f(body),
        _ => {}
    }
}

/// `last = value;`, and the name of the variable.
fn assignment(s: &Stmt) -> Option<(&Expr, &str, &Expr)> {
    let StmtKind::Expr(e) = &s.kind else { return None };
    let ExprKind::Assign { target, value } = &e.kind else { return None };
    let ExprKind::Local(name) = &target.kind else { return None };
    Some((e, name, value))
}

fn in_block(body: &[Stmt], f: &Facts, found: &mut Vec<Latest>) {
    for (i, s) in body.iter().enumerate() {
        let Some((e, name, value)) = assignment(s) else { continue };
        let ExprKind::Assign { target, .. } = &e.kind else { continue };
        let missing = |t: &Expr| f.exprs[t.id as usize].is_some_and(|t| f.null(t));
        if value.ty.is_prim() || !missing(target) || missing(value) {
            continue;
        }
        let rest = &body[i + 1..];
        let rest = &rest[..rest.iter().position(|s| touches(s, name)).unwrap_or(rest.len())];
        let Some(last) = rest.iter().rposition(|s| reads(std::slice::from_ref(s), name, f).0 > 0) else {
            continue;
        };
        let (_, there) = reads(&rest[..=last], name, f);
        // Leaving the round in between leaves the variable with what it has.
        if there && !breaks(&rest[..=last]) && !goes_on(&rest[..=last]) {
            let leaves = matches!(rest[last].kind, StmtKind::Return(_) | StmtKind::Throw(_));
            found.push(Latest { assignment: e.id, reads: last + 1, leaves });
        }
    }
}

/// Whether the statement gives the variable something else, or a function that runs later has it.
fn touches(s: &Stmt, name: &str) -> bool {
    let mut found = assigns(std::slice::from_ref(s), name);
    walk_stmt(
        s,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(body, &mut |e| found |= is_it(e, name), &mut |_| {});
            }
        },
        &mut |_| {},
    );
    found
}

fn is_it(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// How often the variable is read, and whether it is known to have something each time.
fn reads(body: &[Stmt], name: &str, f: &Facts) -> (usize, bool) {
    let (mut count, mut there) = (0, true);
    walk(
        body,
        &mut |e| {
            if is_it(e, name) {
                count += 1;
                there &= f.narrowed.contains(&e.id);
            }
        },
        &mut |_| {},
    );
    (count, there)
}

fn goes_on(body: &[Stmt]) -> bool {
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| found |= matches!(s.kind, StmtKind::Continue(_)));
    found
}

fn named(body: &mut Vec<Stmt>, found: &[Latest], taken: &mut HashSet<String>, numbers: &mut Numbers) {
    let mut i = 0;
    while i < body.len() {
        for body in bodies_mut(&mut body[i]) {
            named(body, found, taken, numbers);
        }
        i += 1;
        let line = body[i - 1].line;
        let StmtKind::Expr(e) = &mut body[i - 1].kind else { continue };
        let Ok(at) = found.binary_search_by_key(&e.id, |l| l.assignment) else { continue };
        let ExprKind::Assign { target, value } = &mut e.kind else { continue };
        let ExprKind::Local(name) = &target.kind else { continue };
        let (name, ty) = (name.clone(), value.ty.clone());
        let new = name_for(&ty, &name, taken, numbers);
        let mut rest = body.split_off(i + found[at].reads);
        let mut reads = body.split_off(i);
        rewrite_stmts(&mut reads, &mut |e| {
            if is_it(e, &name) {
                e.kind = ExprKind::Local(new.clone());
            }
        });
        let Some(Stmt {
            kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }), ..
        }) = body.pop()
        else {
            unreachable!("it was just looked at");
        };
        let kind = StmtKind::Let { name: new.clone(), ty: ty.clone(), init: Some(*value) };
        body.push(Stmt { line, kind });
        body.append(&mut reads);
        if !found[at].leaves {
            let value = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Local(new) };
            let kind = ExprKind::Assign { target, value: Box::new(value) };
            let e = Expr { id: numbers.id(), ty, line, kind };
            body.push(Stmt { line, kind: StmtKind::Expr(e) });
        }
        body.append(&mut rest);
    }
}

/// `row` for what is one, or `new_last` where something has that name.
fn name_for(ty: &Type, name: &str, taken: &mut HashSet<String>, numbers: &mut Numbers) -> String {
    let is_free = |n: &String| !taken.iter().any(|t| t.split('#').next() == Some(n));
    let kind = match ty {
        Type::Class(c, _) => {
            let short = c.rsplit(['.', '$']).next().unwrap_or(c);
            let mut letters = short.chars();
            letters.next().map(|first| first.to_lowercase().chain(letters).collect::<String>())
        }
        _ => None,
    };
    let plain = |n: &String| n.chars().all(char::is_alphanumeric);
    let bare = name.split('#').next().unwrap_or(name);
    let new = kind.filter(|n| plain(n) && is_free(n)).unwrap_or_else(|| {
        let mut letters = bare.chars();
        let first = letters.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        format!("new{first}{}", letters.as_str())
    });
    let new = if is_free(&new) { new } else { numbers.name(&new) };
    taken.insert(new.clone());
    new
}
