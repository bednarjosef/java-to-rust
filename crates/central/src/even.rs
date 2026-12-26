//! Arrays that get the same value everywhere: `for (int i = 0; i < a.length; i++) { a[i] = 7; }` is
//! `a.fill(7)`, and right after `int[] a = new int[n];` it is what the array is made of,
//! `vec![7; n]`.

use crate::dissolve::made_empty;
use crate::fill::{same, same_size};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::assigns;
use std::collections::BTreeSet;

/// The place that the statement gives a value, and the value.
pub fn set(s: &Stmt) -> Option<(Expr, &Expr)> {
    match &s.kind {
        StmtKind::Let { name, init: Some(e), .. } => {
            let local = Expr { id: 0, ty: e.ty.clone(), line: e.line, kind: ExprKind::Local(name.clone()) };
            Some((local, e))
        }
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if pure(target) && !matches!(target.kind, ExprKind::Index { .. }) =>
        {
            Some(((**target).clone(), &**value))
        }
        _ => None,
    }
}

/// A loop that counts up from nothing in steps of one: the name, the bound and what it does.
fn counts(s: &Stmt) -> Option<(&str, &Expr, &[Stmt])> {
    let StmtKind::Block(block) = &s.kind else { return None };
    let [
        Stmt { kind: StmtKind::Let { name: i, init: Some(Expr { kind: ExprKind::Int(0), .. }), .. }, .. },
        Stmt { kind: StmtKind::Loop { label: None, cond: Some(cond), update, body, after: false }, .. },
    ] = &block[..]
    else {
        return None;
    };
    let is_i = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == i);
    let ExprKind::Binary { op: BinOp::Lt, l, r } = &cond.kind else { return None };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op: BinOp::Add, value: by, .. } = &step.kind else { return None };
    let steps = is_i(l) && is_i(target) && matches!(by.kind, ExprKind::Int(1)) && !assigns(body, i);
    steps.then_some((i, r, &body[..]))
}

/// How often the loop puts the same new thing into a list, if that is all that it does.
pub fn times(s: &Stmt) -> Option<&Expr> {
    let (_, n, body) = counts(s)?;
    let [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }), .. }] = body else {
        return None;
    };
    let new = |e: &Expr| matches!(&e.kind, ExprKind::Op(op, args) if args.is_empty() && made_empty(op));
    (op == "list.push" && args.last().is_some_and(new)).then_some(n)
}

/// A value that is there without anything that could fail.
fn plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Char(_) => true,
        ExprKind::Local(_) | ExprKind::Static { .. } | ExprKind::This => true,
        ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::This),
        ExprKind::Unary { e, .. } | ExprKind::Cast(e) => e.ty.is_prim() && plain(e),
        ExprKind::Binary { op, l, r } => {
            !matches!(op, BinOp::Div | BinOp::Rem) && e.ty.is_prim() && plain(l) && plain(r)
        }
        _ => false,
    }
}

fn named(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// Whether the elements are numbers, or those of its rows if there are any.
fn numbers(array: &Expr, rows: bool) -> bool {
    match &array.ty {
        Type::Array(row) if rows => matches!(&**row, Type::Array(x) if x.is_prim()),
        Type::Array(x) => x.is_prim(),
        _ => false,
    }
}

fn names(e: &Expr, place: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= same(e, place), &mut |_| {});
    found
}

fn is_length_of(e: &Expr, place: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(op, args) if op == "array.len" && same(&args[0], place))
}

/// The array that the loop gives the same value everywhere, whether it does so in rows, and the
/// value. `made`: what is known to be the array's size, in each direction.
fn even(s: &Stmt, made: Option<(&Expr, &[Expr])>) -> Option<(Expr, bool, Expr)> {
    let (i, n, body) = counts(s)?;
    let at = |e: &Expr, i: &str| match &e.kind {
        ExprKind::Index { array, index } if matches!(&index.kind, ExprKind::Local(n) if n == i) => {
            Some((**array).clone())
        }
        _ => None,
    };
    let known = |place: &Expr, n: &Expr, level: usize| {
        made.is_some_and(|(p, dims)| same(p, place) && dims.get(level).is_some_and(|d| same_size(d, n)))
    };
    let whole = |place: &Expr, n: &Expr| {
        pure(place) && !named(place, i) && (is_length_of(n, place) || known(place, n, 0))
    };
    let fits = |place: &Expr, x: &Expr, counters: &[&str]| {
        numbers(place, counters.len() == 2)
            && plain(x)
            && !names(x, place)
            && !counters.iter().any(|i| named(x, i))
    };
    let [only] = body else { return None };
    match &only.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            let place = at(target, i)?;
            (whole(&place, n) && fits(&place, value, &[i])).then(|| (place, false, (**value).clone()))
        }
        // A row that is filled already.
        StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }) if op == "array.fill" => {
            let place = at(&args[0], i)?;
            (whole(&place, n) && fits(&place, &args[1], &[i, i])).then(|| (place, true, args[1].clone()))
        }
        _ => {
            let (j, m, body) = counts(only)?;
            let [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }), .. }] =
                body
            else {
                return None;
            };
            let row = at(target, j)?;
            let place = at(&row, i)?;
            // `a[0].length` is every row's where all of them were made at once.
            let first = matches!(&m.kind, ExprKind::Op(op, args) if op == "array.len"
                && matches!(&args[0].kind, ExprKind::Index { array, index }
                    if same(array, &place) && matches!(index.kind, ExprKind::Int(0))));
            let every = is_length_of(m, &row)
                || known(&place, m, 1)
                || first && made.is_some_and(|(p, dims)| same(p, &place) && dims.len() == 2);
            (whole(&place, n) && every && fits(&place, value, &[i, j]))
                .then(|| (place, true, (**value).clone()))
        }
    }
}

/// `s` as what fills the array, if it is a loop that gives all of it the same value. `made`: the
/// statements right before, which only make something or fill it.
pub fn evenly(names: &mut BTreeSet<String>, made: &[Stmt], s: &Stmt) -> Option<StmtKind> {
    let sets: Vec<(Expr, &Expr)> = made.iter().rev().filter_map(set).collect();
    let sizes = sets.iter().enumerate().find_map(|(k, (place, new))| {
        let ExprKind::NewArray(dims) = &new.kind else { return None };
        let calm = dims.iter().all(|d| pure(d) && sets[..k].iter().all(|(later, _)| !self::names(d, later)));
        let ours = even(s, Some((place, dims))).is_some();
        (calm && ours).then_some((place, &dims[..]))
    });
    let (place, rows, value) = even(s, sizes)?;
    Some(filled(names, place, rows, value))
}

/// Makes the array that `s` fills with a text, a number that could be missing or an array without
/// elements, out of copies of that where `made` has just made it: none of its elements is ever missing then.
pub fn copies(made: &mut Stmt, s: &Stmt) -> bool {
    let StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }) = &s.kind else { return false };
    let [array, x] = &args[..] else { return false };
    let Type::Array(elem) = &array.ty else { return false };
    let there = match &x.kind {
        ExprKind::Str(_) => true,
        _ if crate::sentinels::stands_alone(x) => true,
        ExprKind::Cast(x) => plain(x),
        _ => x.ty.is_prim() && plain(x),
    };
    if op != "array.fill"
        || !there
        || !(matches!(**elem, Type::Str | Type::Boxed(_)) || x.ty == **elem && !elem.is_prim())
    {
        return false;
    }
    let n = match set(made) {
        Some((place, Expr { kind: ExprKind::NewArray(dims), .. }))
            if same(&place, array) && !names(x, array) =>
        {
            let [n] = &dims[..] else { return false };
            n.clone()
        }
        _ => return false,
    };
    let new = match &mut made.kind {
        StmtKind::Let { init: Some(e), .. } => e,
        StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => &mut **value,
        _ => return false,
    };
    new.kind = ExprKind::Op("list.copies".into(), vec![n, x.clone()]);
    true
}

/// `a.fill(x)`, for the array or each of its rows.
fn filled(names: &mut BTreeSet<String>, place: Expr, rows: bool, value: Expr) -> StmtKind {
    let line = place.line;
    let fill = |array: Expr| {
        let kind = ExprKind::Op("array.fill".into(), vec![array, value.clone()]);
        StmtKind::Expr(Expr { id: 0, ty: Type::Void, line, kind })
    };
    let Type::Array(row) = place.ty.clone() else { unreachable!("it has elements") };
    if !rows {
        return fill(place);
    }
    let name = std::iter::once("row".to_string())
        .chain((2..).map(|n| format!("row#{n}")))
        .find(|n| !names.contains(n))
        .expect("there is one");
    names.insert(name.clone());
    let local = Expr { id: 0, ty: (*row).clone(), line, kind: ExprKind::Local(name.clone()) };
    let body = vec![Stmt { line, kind: fill(local) }];
    StmtKind::Each { label: None, name, ty: *row, over: place, body }
}

/// The array that the statement gives the same value everywhere, whether it does so in rows, and
/// the value.
pub fn fills(s: &Stmt) -> Option<(&Expr, bool, &Expr)> {
    let fill = |s: &'_ Stmt| match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Op(op, _), .. }) => op == "array.fill",
        _ => false,
    };
    let (array, rows, x) = match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Op(_, args), .. }) if fill(s) => (&args[0], false, &args[1]),
        StmtKind::Each { name, over, body, .. } => match &body[..] {
            [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(_, args), .. }), .. }]
                if fill(&body[0]) && matches!(&args[0].kind, ExprKind::Local(n) if n == name) =>
            {
                (over, true, &args[1])
            }
            _ => return None,
        },
        _ => return None,
    };
    (numbers(array, rows) && plain(x) && !names(x, array)).then_some((array, rows, x))
}

/// The value that the statement gives every number in the place, which has just been made with
/// `depth` sizes.
pub fn value<'a>(s: &'a Stmt, place: &dyn Fn(&Expr) -> bool, depth: usize) -> Option<&'a Expr> {
    let (array, rows, x) = fills(s)?;
    (place(array) && depth == 1 + usize::from(rows)).then_some(x)
}
