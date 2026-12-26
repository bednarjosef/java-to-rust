//! What a program looks at right away. `while (j >= 0) { if (a[j] <= x) break; .. }` goes on while
//! `j >= 0 && a[j] > x`, and `int c = a.compareTo(b); if (c < 0) ..` is `if a < b`.

use crate::ir::*;
use crate::tidy::not;

pub fn early(body: &mut Vec<Stmt>) {
    looks(body);
    compared(body);
    together(body);
    given_back(body);
    for s in body {
        own_bodies(s, &mut early);
        inner_bodies(s, &mut early);
        ends(s);
    }
}

/// `if (n < 2) return false; for (x : all) if (f(x)) return true; return false;` for a test with the
/// loop in it: where all else gives `false`, what is left is one question.
fn looks(body: &mut Vec<Stmt>) {
    let [.., Stmt { kind: StmtKind::If { t, e, .. }, .. }, last] = &body[..] else { return };
    let StmtKind::Return(Some(Expr { kind: ExprKind::Bool(_), .. })) = &last.kind else { return };
    let Some(StmtKind::Each { body: turn, .. }) = t.last().map(|s| &s.kind) else { return };
    let finds = |s: &Stmt| match &s.kind {
        StmtKind::If { t, e, .. } => {
            e.is_empty() && matches!(t[..], [Stmt { kind: StmtKind::Return(Some(_)), .. }])
        }
        _ => false,
    };
    if !e.is_empty() || !turn.last().is_some_and(finds) {
        return;
    }
    let (Some(last), Some(test)) = (body.pop(), body.pop()) else { return };
    let StmtKind::If { c, t, .. } = test.kind else { return };
    let kind = StmtKind::If { c: not(&c), t: vec![last.clone()], e: Vec::new() };
    body.push(Stmt { line: test.line, kind });
    body.extend(t);
    body.push(last);
}

/// How much several tests have in them at most that are written as one.
const SMALL: usize = 24;

/// `if (over) return 0; if (n < 1) return 0;` asks one question: `if (over || n < 1) return 0;`. What is
/// not there gets a test of its own, as what comes after it has the value.
fn together(body: &mut Vec<Stmt>) {
    let size = |c: &Expr| {
        let (mut size, mut plain) = (0, true);
        let mut see = |e: &Expr| {
            size += 1;
            plain &= !matches!(
                e.kind,
                ExprKind::Null
                    | ExprKind::Is { .. }
                    | ExprKind::Assign { .. }
                    | ExprKind::Update { .. }
                    | ExprKind::Lambda { .. }
            );
        };
        walk_expr(c, &mut see, &mut |_| {});
        if plain { size } else { SMALL }
    };
    let mut at = 0;
    while at + 1 < body.len() {
        let (before, after) = body.split_at_mut(at + 1);
        if let (StmtKind::If { c, t, e }, StmtKind::If { c: next, t: same, e: other }) =
            (&mut before[at].kind, &mut after[0].kind)
            && e.is_empty()
            && other.is_empty()
            && leaves_alike(t, same)
            && size(c) + size(next) < SMALL
        {
            let line = c.line;
            let side = |e: &mut Expr| {
                let none = Expr { id: 0, line, ty: Type::Bool, kind: ExprKind::Bool(false) };
                Box::new(std::mem::replace(e, none))
            };
            let (l, r) = (side(c), side(next));
            *c = Expr { id: 0, line, ty: Type::Bool, kind: ExprKind::Logic { and: false, l, r } };
            body.remove(at + 1);
        } else {
            at += 1;
        }
    }
}

/// Whether both do nothing but leave, in the same way.
fn leaves_alike(a: &[Stmt], b: &[Stmt]) -> bool {
    let ([a], [b]) = (a, b) else { return false };
    match (&a.kind, &b.kind) {
        (StmtKind::Return(Some(a)), StmtKind::Return(Some(b))) => {
            crate::dissolve::same_const(a, b) || crate::fill::same(a, b)
        }
        (StmtKind::Return(None), StmtKind::Return(None)) => true,
        (StmtKind::Break(a), StmtKind::Break(b)) | (StmtKind::Continue(a), StmtKind::Continue(b)) => a == b,
        _ => false,
    }
}

/// `if (a == null || a.length < 2) return a;` as two tests: only one of them gives something back.
fn given_back(body: &mut Vec<Stmt>) {
    let mut at = 0;
    while at < body.len() {
        if let StmtKind::If { c, t, .. } = &mut body[at].kind
            && let [Stmt { kind: StmtKind::Return(Some(Expr { kind: ExprKind::Local(name), .. })), .. }] =
                &t[..]
            && let Some(missing) = without_first(c, name)
        {
            let kind = StmtKind::If { c: missing, t: t.clone(), e: Vec::new() };
            let first = Stmt { kind, line: body[at].line };
            body.insert(at, first);
            at += 1;
        }
        at += 1;
    }
}

/// Takes `name == null` out of an `||` that begins with it.
fn without_first(c: &mut Expr, name: &str) -> Option<Expr> {
    let ExprKind::Logic { and: false, l, r } = &mut c.kind else { return None };
    let tests = matches!(&l.kind, ExprKind::Binary { op: BinOp::Eq, l, r }
        if matches!(&l.kind, ExprKind::Local(n) if n == name) && matches!(r.kind, ExprKind::Null));
    if !tests {
        return without_first(l, name);
    }
    let nothing = || Expr { id: 0, ty: Type::Bool, line: 0, kind: ExprKind::Bool(false) };
    let (first, rest) = (std::mem::replace(&mut **l, nothing()), std::mem::replace(&mut **r, nothing()));
    *c = rest;
    Some(first)
}

/// A loop that begins with tests of whether it goes on. One that counts can be a range, and has them
/// where it is written.
fn ends(s: &mut Stmt) {
    let StmtKind::Loop { cond, update, body, after: false, .. } = &mut s.kind else { return };
    while update.is_empty()
        && let Some(more) = sooner(cond.as_ref(), body)
    {
        *cond = Some(more);
    }
}

/// The condition of a loop with the test that its body begins with, which that then does without.
pub fn sooner(cond: Option<&Expr>, body: &mut Vec<Stmt>) -> Option<Expr> {
    let StmtKind::If { c, t, e } = &mut body.first_mut()?.kind else { return None };
    if !matches!(t[..], [Stmt { kind: StmtKind::Break(None), .. }]) || changes(c) {
        return None;
    }
    let (goes_on, rest) = (Expr { id: c.id, ..not(c) }, std::mem::take(e));
    body.splice(..1, rest);
    Some(match cond {
        None | Some(Expr { kind: ExprKind::Bool(true), .. }) => goes_on,
        Some(l) => {
            let kind = ExprKind::Logic { and: true, l: Box::new(l.clone()), r: Box::new(goes_on) };
            Expr { kind, ..l.clone() }
        }
    })
}

/// Whether the expression gives a variable another value: one can be that of a pattern.
fn changes(e: &Expr) -> bool {
    let mut found = false;
    walk_expr(
        e,
        &mut |e| found |= matches!(e.kind, ExprKind::Assign { .. } | ExprKind::Update { .. }),
        &mut |_| {},
    );
    found
}

/// `int c = compare(a, b);` where the next statement begins with the one test of `c`.
fn compared(body: &mut Vec<Stmt>) {
    let mut at = 0;
    while at + 1 < body.len() {
        let (before, after) = body.split_at_mut(at + 1);
        if let StmtKind::Let { name, init: Some(init), .. } = &before[at].kind
            && compares(init)
            && uses(after, name) == 1
            && let Some(place) = begins(&mut after[0]).and_then(|e| test(e, name))
        {
            *place = init.clone();
            body.remove(at);
        }
        at += 1;
    }
}

/// Whether the value is what a comparison found.
pub fn compares(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(op, _) => op == "compare",
        ExprKind::Call { method, .. } => method == "compareTo/1",
        _ => false,
    }
}

pub fn uses(body: &[Stmt], name: &str) -> usize {
    let mut found = 0;
    walk(
        body,
        &mut |e| found += usize::from(matches!(&e.kind, ExprKind::Local(n) if n == name)),
        &mut |_| {},
    );
    found
}

/// The expression that a statement works out first.
fn begins(s: &mut Stmt) -> Option<&mut Expr> {
    match &mut s.kind {
        StmtKind::If { c: e, .. }
        | StmtKind::Return(Some(e))
        | StmtKind::Let { init: Some(e), .. }
        | StmtKind::Yield(e) => Some(e),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if matches!(target.kind, ExprKind::Local(_)) =>
        {
            Some(value)
        }
        _ => None,
    }
}

/// The local in the test of it against 0 that `e` begins with.
fn test<'a>(e: &'a mut Expr, name: &str) -> Option<&'a mut Expr> {
    let here = matches!(&e.kind, ExprKind::Binary { op, l, r }
        if matches!(&l.kind, ExprKind::Local(n) if n == name)
            && matches!(r.kind, ExprKind::Int(0))
            && matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne));
    match &mut e.kind {
        ExprKind::Binary { l, .. } => {
            if here {
                Some(l)
            } else {
                test(l, name)
            }
        }
        ExprKind::Logic { l: e, .. } | ExprKind::Unary { e, .. } | ExprKind::Cond { c: e, .. } => {
            test(e, name)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(kind: ExprKind) -> Expr {
        Expr { id: 0, ty: Type::I32, line: 0, kind }
    }

    fn s(kind: StmtKind) -> Stmt {
        Stmt { line: 0, kind }
    }

    #[test]
    fn a_loop_that_begins_with_its_end() {
        let end = s(StmtKind::If {
            c: e(ExprKind::Local("done".into())),
            t: vec![s(StmtKind::Break(None))],
            e: vec![s(StmtKind::Continue(None))],
        });
        let mut body = vec![s(StmtKind::Loop {
            label: None,
            cond: Some(e(ExprKind::Local("more".into()))),
            update: Vec::new(),
            body: vec![end],
            after: false,
        })];
        early(&mut body);
        let StmtKind::Loop { cond: Some(cond), body, .. } = &body[0].kind else { panic!("a loop") };
        assert!(matches!(&cond.kind, ExprKind::Logic { and: true, r, .. }
            if matches!(r.kind, ExprKind::Unary { op: UnOp::Not, .. })));
        assert!(matches!(body[..], [Stmt { kind: StmtKind::Continue(None), .. }]));
    }

    #[test]
    fn a_comparison_that_one_test_looks_at() {
        let init = e(ExprKind::Op("compare".into(), Vec::new()));
        let test = ExprKind::Binary {
            op: BinOp::Lt,
            l: Box::new(e(ExprKind::Local("c".into()))),
            r: Box::new(e(ExprKind::Int(0))),
        };
        let mut body = vec![
            s(StmtKind::Let { name: "c".into(), ty: Type::I32, init: Some(init) }),
            s(StmtKind::Return(Some(e(test)))),
        ];
        early(&mut body);
        let [Stmt { kind: StmtKind::Return(Some(back)), .. }] = &body[..] else { panic!("one statement") };
        assert!(matches!(&back.kind, ExprKind::Binary { l, .. } if compares(l)));
    }
}
