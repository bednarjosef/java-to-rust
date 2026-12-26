//! The first and the last character of a text. Java says `text.charAt(text.length() - 1)`, or gives
//! the length a name before that; `text.ends_with('/')` and `text.chars().next_back()` are what is meant.

use crate::fill::same;
use crate::ir::*;
use std::collections::BTreeMap;

/// Says so in the statements of a method, where nothing asks what happens to a text without any.
pub fn lasts(params: &[Param], body: &mut Vec<Stmt>) {
    let measured = measured(params, body);
    rewrite_stmts(body, &mut |e| last(e, &measured));
    rewrite_stmts(body, &mut either_end);
    if !measured.is_empty() {
        lengths(body, &measured);
    }
}

/// The text whose length the expression is.
fn length_of(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "str.len" => args.first(),
        _ => None,
    }
}

/// The locals that are the length of a text in a local, where both stay what they are.
fn measured(params: &[Param], body: &[Stmt]) -> BTreeMap<String, Expr> {
    let mut lets: BTreeMap<String, (usize, Option<Expr>)> = BTreeMap::new();
    params.iter().for_each(|p| lets.entry(p.name.clone()).or_default().0 += 1);
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init, .. } = &s.kind {
            let one = lets.entry(name.clone()).or_default();
            one.0 += 1;
            one.1 = init.as_ref().and_then(length_of).cloned();
        }
    });
    let stays =
        |n: &str| lets.get(n).is_none_or(|(times, _)| *times == 1) && !crate::specialize::assigns(body, n);
    let of = |(name, (_, text)): (&String, &(usize, Option<Expr>))| {
        let text = text.as_ref()?;
        let ExprKind::Local(of) = &text.kind else { return None };
        (stays(name) && stays(of)).then(|| (name.clone(), text.clone()))
    };
    lets.iter().filter_map(of).collect()
}

/// `text.charAt(text.length() - 1)`
fn last(e: &mut Expr, measured: &BTreeMap<String, Expr>) {
    let ExprKind::Op(name, args) = &mut e.kind else { return };
    if name != "str.char_at" {
        return;
    }
    let ExprKind::Binary { op: BinOp::Sub, l, r } = &args[1].kind else { return };
    let of = match &l.kind {
        ExprKind::Local(n) => measured.get(n),
        _ => length_of(l),
    };
    if matches!(r.kind, ExprKind::Int(1)) && of.is_some_and(|of| same(of, &args[0])) {
        *name = "str.last".into();
        args.truncate(1);
    }
}

/// The text that has no characters if the test holds, or has some.
fn emptiness(e: &Expr, holds: bool) -> Option<(&Expr, bool)> {
    let none = |e: &Expr| matches!(e.kind, ExprKind::Int(0));
    match &e.kind {
        ExprKind::Unary { op: UnOp::Not, e } => emptiness(e, !holds),
        ExprKind::Op(name, args) if name == "str.is_empty" => Some((&args[0], holds)),
        ExprKind::Binary { op: BinOp::Gt | BinOp::Ne, l, r } if none(r) => Some((length_of(l)?, !holds)),
        ExprKind::Binary { op: BinOp::Eq, l, r } if none(r) => Some((length_of(l)?, holds)),
        _ => None,
    }
}

/// `text.starts_with('-')` for `text.charAt(0) == '-'`, also after the question whether it has any
/// characters at all.
fn either_end(e: &mut Expr) {
    let line = e.line;
    match &mut e.kind {
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
            let (ExprKind::Op(name, args), ExprKind::Char(c)) = (&mut l.kind, &r.kind) else { return };
            let Some(c) = char::from_u32(*c) else { return };
            let test = match name.as_str() {
                "str.char_at" if matches!(args[1].kind, ExprKind::Int(0)) => "str.starts_with",
                "str.last" => "str.ends_with",
                _ => return,
            };
            let word = Expr { id: 0, ty: Type::Str, line, kind: ExprKind::Str(c.to_string()) };
            let test = ExprKind::Op(test.into(), vec![args.swap_remove(0), word]);
            let not = *op == BinOp::Ne;
            e.kind = test;
            if not {
                *e = crate::tidy::not(e);
            }
        }
        // It has some if it starts with one.
        ExprKind::Logic { and, l, r } => {
            let (first, before) = match &l.kind {
                ExprKind::Logic { and: other, l: before, r } if other == and => (r, Some(before)),
                _ => (&*l, None),
            };
            let test = match &r.kind {
                ExprKind::Unary { op: UnOp::Not, e } if !*and => e,
                _ if *and => &*r,
                _ => return,
            };
            let ExprKind::Op(name, args) = &test.kind else { return };
            let ends = matches!(name.as_str(), "str.starts_with" | "str.ends_with")
                && matches!(&args[1].kind, ExprKind::Str(s) if !s.is_empty());
            let asked = emptiness(first, true).is_some_and(|(of, none)| none != *and && same(of, &args[0]));
            if ends && asked {
                match before.cloned() {
                    Some(before) => *l = before,
                    None => *e = (**r).clone(),
                }
            }
        }
        _ => {}
    }
}

/// Where a length only has a name to tell whether there are any characters, the text is asked.
fn lengths(body: &mut Vec<Stmt>, measured: &BTreeMap<String, Expr>) {
    let (mut uses, mut tests) = (BTreeMap::new(), BTreeMap::new());
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => *uses.entry(n.clone()).or_insert(0) += 1,
            _ => {
                if let Some((n, _)) = asks_length(e) {
                    *tests.entry(n.to_string()).or_insert(0) += 1;
                }
            }
        },
        &mut |_| {},
    );
    let gone: BTreeMap<&String, &Expr> =
        measured.iter().filter(|(n, _)| uses.get(*n) == tests.get(*n)).collect();
    rewrite_stmts(body, &mut |e| {
        let Some((name, none)) = asks_length(e) else { return };
        let Some((_, text)) = gone.iter().find(|(n, _)| n.as_str() == name) else { return };
        let kind = ExprKind::Op("str.is_empty".into(), vec![(*text).clone()]);
        e.kind = kind;
        if !none {
            *e = crate::tidy::not(e);
        }
    });
    crate::dissolve::each_stmt(body, &mut |s| {
        if matches!(&s.kind, StmtKind::Let { name, .. } if gone.contains_key(name)) {
            s.kind = StmtKind::Block(Vec::new());
        }
    });
}

/// The local that a test compares with zero, and whether the test holds for zero.
fn asks_length(e: &Expr) -> Option<(&str, bool)> {
    let ExprKind::Binary { op, l, r } = &e.kind else { return None };
    let (ExprKind::Local(n), ExprKind::Int(0)) = (&l.kind, &r.kind) else { return None };
    match op {
        BinOp::Eq => Some((n, true)),
        BinOp::Ne | BinOp::Gt => Some((n, false)),
        _ => None,
    }
}
