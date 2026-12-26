//! An order as one expression: `a.x.cmp(&b.x).then_with(|| a.y.cmp(&b.y))` for a function that
//! compares one thing, looks whether that decided, and compares the next.

use super::ops::same_value;
use crate::ir::*;

/// The name of the operation that compares by its first operand, and by the second where that finds
/// no difference.
pub const THEN: &str = "order.then";

/// What the statements come to, if all that they do is to compare: the expression, with [`THEN`]
/// for each further step.
pub fn compared(body: &[Stmt]) -> Option<Expr> {
    if let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = body {
        return Some(steps(e));
    }
    chain(body, &mut Vec::new())
}

/// The locals that hold what a comparison gave so far.
type Known = Vec<(String, Expr)>;

fn chain(body: &[Stmt], known: &mut Known) -> Option<Expr> {
    let (first, rest) = body.split_first()?;
    match &first.kind {
        StmtKind::Return(Some(e)) => value(e, known),
        StmtKind::Let { name, init: Some(e), .. } => {
            let e = value(e, known)?;
            compares(&e).then_some(())?;
            known.push((name.clone(), e));
            chain(rest, known)
        }
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value: e }, .. }) => {
            let ExprKind::Local(name) = &target.kind else { return None };
            let e = value(e, known)?;
            known.iter_mut().find(|k| k.0 == *name)?.1 = e;
            chain(rest, known)
        }
        StmtKind::If { c, t, e } => {
            let (same, name) = undecided(c, known)?;
            // Where the comparison found a difference, and where it did not.
            let (differ, equal) = if same { (e, t) } else { (t, e) };
            let answer = |body: &[Stmt], known: &Known| match body {
                [Stmt { kind: StmtKind::Return(Some(e)), .. }] => value(e, known),
                _ => None,
            };
            let first = match &name {
                Test::Local(at) => known[*at].1.clone(),
                Test::Values(both) => {
                    let (l, r) = &**both;
                    let first = answer(if differ.is_empty() { rest } else { differ }, known)?;
                    let parts = match &first.kind {
                        ExprKind::Op(op, args) if op == "compare" => (&args[0], &args[1]),
                        ExprKind::Binary { op: BinOp::Sub, l, r } => (&**l, &**r),
                        _ => return None,
                    };
                    let is = |a: &Expr, b: &Expr| same_value(parts.0, a) && same_value(parts.1, b);
                    (is(l, r) || is(r, l)).then_some(())?;
                    first
                }
            };
            // `if (order == 0) order = ..;`, and what follows.
            if let (
                [],
                [
                    Stmt {
                        kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value: e }, .. }),
                        ..
                    },
                ],
                Test::Local(at),
            ) = (&differ[..], &equal[..], &name)
                && matches!(&target.kind, ExprKind::Local(n) if *n == known[*at].0)
            {
                known[*at].1 = then(first, value(e, known)?);
                return chain(rest, known);
            }
            let goes_on =
                |body: &[Stmt], known: &mut Known| chain(if body.is_empty() { rest } else { body }, known);
            // Where a difference was found, it is the answer.
            if let Test::Local(at) = &name {
                let found = answer(if differ.is_empty() { rest } else { differ }, known)?;
                same_order(&found, &known[*at].1).then_some(())?;
            }
            let more = goes_on(equal, known)?;
            Some(then(first, more))
        }
        _ => None,
    }
}

enum Test {
    /// One of the known locals is, or is not, zero.
    Local(usize),
    /// Two values are, or are not, the same.
    Values(Box<(Expr, Expr)>),
}

/// What a test looks at, and whether it holds where that is the same.
fn undecided(c: &Expr, known: &Known) -> Option<(bool, Test)> {
    match &c.kind {
        ExprKind::Unary { op: UnOp::Not, e } => undecided(e, known).map(|(same, t)| (!same, t)),
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
            let same = *op == BinOp::Eq;
            if let (ExprKind::Local(n), ExprKind::Int(0)) = (&l.kind, &r.kind)
                && let Some(at) = known.iter().position(|k| k.0 == *n)
            {
                return Some((same, Test::Local(at)));
            }
            // A number that is not one, and the two zeros, are what `==` has its own idea of.
            let plain = !l.ty.is_float() && !mentions(c, known);
            plain.then(|| (same, Test::Values(Box::new(((**l).clone(), (**r).clone())))))
        }
        _ => None,
    }
}

fn mentions(e: &Expr, known: &Known) -> bool {
    let mut found = false;
    let here =
        &mut |e: &Expr| found |= matches!(&e.kind, ExprKind::Local(n) if known.iter().any(|k| k.0 == *n));
    walk_expr(e, here, &mut |_| {});
    found
}

/// The expression with what the locals in it stand for.
fn value(e: &Expr, known: &Known) -> Option<Expr> {
    if let ExprKind::Local(n) = &e.kind
        && let Some((_, e)) = known.iter().find(|k| k.0 == *n)
    {
        return Some(e.clone());
    }
    if let ExprKind::Cond { c, t, e: other } = &e.kind
        && let Some((same, Test::Local(at))) = undecided(c, known)
    {
        let (differ, equal) = if same { (other, t) } else { (t, other) };
        let first = value(differ, known)?;
        return same_order(&first, &known[at].1)
            .then(|| value(equal, known).map(|more| then(first, more)))?;
    }
    (!mentions(e, known)).then(|| steps(e))
}

fn same_order(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Op(x, a), ExprKind::Op(y, b)) if x == THEN && y == THEN => {
            a.iter().zip(b).all(|(a, b)| same_order(a, b))
        }
        _ => a.id != 0 && a.id == b.id || same_value(a, b),
    }
}

/// `c != 0 ? c : more`, and `a != b ? compare(a, b) : more`.
fn steps(e: &Expr) -> Expr {
    let ExprKind::Cond { c, t, e: other } = &e.kind else { return e.clone() };
    let Some((same, Test::Values(both))) = undecided(c, &Vec::new()) else { return e.clone() };
    let (l, r) = *both;
    let (differ, equal) = if same { (other, t) } else { (t, other) };
    let of = match &differ.kind {
        _ if matches!(r.kind, ExprKind::Int(0)) && same_value(&l, differ) => true,
        ExprKind::Op(op, args) if op == "compare" => {
            let is = |a: &Expr, b: &Expr| same_value(&args[0], a) && same_value(&args[1], b);
            is(&l, &r) || is(&r, &l)
        }
        ExprKind::Binary { op: BinOp::Sub, l: x, r: y } => {
            let is = |a: &Expr, b: &Expr| same_value(x, a) && same_value(y, b);
            is(&l, &r) || is(&r, &l)
        }
        _ => false,
    };
    if of { then((**differ).clone(), steps(equal)) } else { e.clone() }
}

/// Whether the expression compares, and does nothing else.
fn compares(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, args) if name == THEN => args.iter().all(compares),
        ExprKind::Op(name, _) => name == "compare",
        ExprKind::Call { method, .. } => method == "compareTo/1",
        ExprKind::Binary { op: BinOp::Sub, .. } => e.ty.is_int(),
        ExprKind::Unary { op: UnOp::Neg, e } => compares(e),
        _ => false,
    }
}

fn then(first: Expr, more: Expr) -> Expr {
    // What follows the last step is the next one.
    let (first, more) = match first.kind {
        ExprKind::Op(name, mut args) if name == THEN => {
            let last = args.pop().expect("there are two");
            (args.pop().expect("there are two"), then(last, more))
        }
        kind => (Expr { kind, ..first }, more),
    };
    // Nothing more to compare by.
    if matches!(more.kind, ExprKind::Int(0)) {
        return first;
    }
    Expr { id: 0, ty: Type::I32, line: first.line, kind: ExprKind::Op(THEN.into(), vec![first, more]) }
}
