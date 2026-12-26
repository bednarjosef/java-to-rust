//! Conditions that only constants decide: with `HIDDEN_MS = 0`, nothing is hidden, and what stands
//! behind `HIDDEN_MS > 0` never runs. The same goes for `if DEBUG`.

use crate::ir::*;
use hashbrown::HashMap;

type Values = HashMap<(String, String), i64>;

pub fn improve(p: &mut Program) {
    let known = values(p);
    let rewritten = |body: &mut Vec<Stmt>| {
        rewrite_stmts(body, &mut |e| expr(e, &known));
        list(body, &known);
    };
    p.classes.iter_mut().flat_map(|c| &mut c.methods).filter_map(|m| m.body.as_mut()).for_each(rewritten);
}

/// The statics that are a number or a truth value, written out, and never change.
fn values(p: &Program) -> Values {
    let fixed = |f: &&Field| f.is_static && f.is_final && (f.ty.is_int() || f.ty == Type::Bool);
    let mut known = Values::new();
    // One can be named after another that comes later.
    loop {
        let before = known.len();
        for c in &p.classes {
            for f in c.fields.iter().filter(fixed) {
                if let Some(value) = f.init.as_ref().and_then(|e| number(e, &known)) {
                    known.insert((c.name.clone(), f.name.clone()), value);
                }
            }
        }
        if known.len() == before {
            return known;
        }
    }
}

/// A number, or a truth value as 0 or 1, that is written out or a constant.
fn number(e: &Expr, known: &Values) -> Option<i64> {
    match &e.kind {
        ExprKind::Int(n) => Some(*n),
        ExprKind::Bool(b) => Some(i64::from(*b)),
        ExprKind::Static { class, name } => known.get(&(class.clone(), name.clone())).copied(),
        ExprKind::Unary { op: UnOp::Neg, e } => number(e, known)?.checked_neg(),
        _ => None,
    }
}

/// What the condition always comes to.
fn truth(e: &Expr, known: &Values) -> Option<bool> {
    match &e.kind {
        ExprKind::Binary { op, l, r } if l.ty.is_int() && r.ty.is_int() => {
            op.of(number(l, known)?, number(r, known)?)
        }
        ExprKind::Unary { op: UnOp::Not, e } => Some(!truth(e, known)?),
        ExprKind::Logic { and, l, r } => match (truth(l, known), truth(r, known)) {
            (Some(l), Some(r)) => Some(if *and { l && r } else { l || r }),
            // Nobody asks for the other one.
            (Some(l), None) if l != *and => Some(l),
            _ => None,
        },
        _ if e.ty == Type::Bool => Some(number(e, known)? != 0),
        _ => None,
    }
}

fn settle(c: &mut Expr, known: &Values) {
    if let Some(truth) = truth(c, known) {
        c.kind = ExprKind::Bool(truth);
    }
}

fn expr(e: &mut Expr, known: &Values) {
    match &mut e.kind {
        ExprKind::Cond { c, .. } => settle(c, known),
        ExprKind::Logic { l, r, .. } => {
            settle(l, known);
            settle(r, known);
        }
        ExprKind::Lambda { body, .. } => list(body, known),
        ExprKind::Cast(inner) => {
            if let Some(rest) = kept_anyway(&e.ty, inner, known) {
                **inner = rest;
            }
        }
        ExprKind::Match { arms, .. } => {
            for arm in arms {
                arm.guard.iter_mut().for_each(|c| settle(c, known));
                list(&mut arm.body, known);
            }
        }
        _ => {}
    }
}

/// `x >> 8` for `x >> 8 & 0xff`, where the cast around it keeps no more bits than that.
fn kept_anyway(to: &Type, e: &Expr, known: &Values) -> Option<Expr> {
    let bits = match to {
        Type::I8 | Type::U8 => 0xff,
        Type::I16 => 0xffff,
        Type::I32 if e.ty == Type::I64 => 0xffff_ffff,
        _ => return None,
    };
    let ExprKind::Binary { op: BinOp::And, l, r } = &e.kind else { return None };
    let keeps = |mask: &Expr| {
        let mask = if let ExprKind::Cast(mask) = &mask.kind { mask } else { mask };
        mask.ty.is_int() && number(mask, known).is_some_and(|n| n & bits == bits)
    };
    let rest = if keeps(r) {
        l
    } else if keeps(l) {
        r
    } else {
        return None;
    };
    matches!(rest.ty, Type::I32 | Type::I64).then(|| (**rest).clone())
}

fn list(body: &mut [Stmt], known: &Values) {
    for s in body {
        match &mut s.kind {
            StmtKind::If { c, t, e } => {
                settle(c, known);
                // What never runs needs nothing of the program.
                match c.kind {
                    ExprKind::Bool(true) => e.clear(),
                    ExprKind::Bool(false) => t.clear(),
                    _ => {}
                }
            }
            StmtKind::Loop { cond: Some(c), .. } => settle(c, known),
            _ => {}
        }
        own_bodies(s, &mut |b| list(b, known));
    }
}
