//! A field that shows a text the object builds up, `content = buffer`, or a finished one instead of
//! it, `content = line.trim()`: it has a text only in the second case, and whoever finds none reads
//! what is built up, `content.as_deref().unwrap_or(&buffer)`.

use crate::dissolve::{Numbers, each_expr};
use crate::ir::*;
use crate::specialize::Closed;
use std::collections::BTreeMap;

/// A field, by its class and name.
type Place = (String, String);

/// Finds the fields that are given texts and builders, and leaves them the texts.
pub fn views(p: &mut Closed) {
    let mut found: BTreeMap<Place, Option<String>> = BTreeMap::new();
    each_expr(p, &mut |e| {
        if let ExprKind::Assign { target, value } = &e.kind
            && let Some((place, on)) = field(target)
            && target.ty == Type::Str
            && value.ty == Type::Builder
        {
            let of = field(value).filter(|(b, by)| b.0 == place.0 && same(on, by)).map(|(b, _)| b.1);
            found
                .entry(place)
                .and_modify(|b| *b = b.clone().filter(|b| of.as_ref() == Some(b)))
                .or_insert(of);
        }
    });
    let found: BTreeMap<Place, String> =
        found.into_iter().filter_map(|(place, b)| Some((place, b?))).collect();
    let found: BTreeMap<Place, String> =
        found.into_iter().filter(|(place, builder)| holds(p, place, builder)).collect();
    if found.is_empty() {
        return;
    }
    let mut numbers = Numbers::take(p);
    let mut change = |e: &mut Expr| shown(e, &found, &mut numbers);
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut change);
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut change));
    numbers.give_back(p);
}

fn field(e: &Expr) -> Option<(Place, &Expr)> {
    match &e.kind {
        ExprKind::Field { obj, class, name } => Some(((class.clone(), name.clone()), obj)),
        ExprKind::Cast(inner) => field(inner),
        _ => None,
    }
}

/// Whether both are the same object: a variable, or a field of one.
fn same(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
        (ExprKind::Field { obj: a, name: n, .. }, ExprKind::Field { obj: b, name: m, .. }) => {
            n == m && same(a, b)
        }
        _ => false,
    }
}

/// Whether the field always has the builder or a text that is there, and whoever reads it is done with
/// what it reads before anything can change.
fn holds(p: &Closed, place: &Place, builder: &str) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Field { class, name, .. } if (class, name) == (&place.0, &place.1));
    let own = |e: &Expr| matches!(&e.kind, ExprKind::Field { class, name, .. } if *class == place.0 && name == builder);
    let (mut all, mut read) = (0, 0);
    let (mut given, mut good) = (0, true);
    each_expr(p, &mut |e| {
        all += usize::from(is(e));
        match &e.kind {
            ExprKind::Assign { target, value } if is(target) => {
                read += 1;
                good &= value.ty == Type::Builder || there(value);
            }
            ExprKind::Assign { target, .. } if own(target) => given += 1,
            ExprKind::Op(op, args) if looks(op) => {
                read += args.iter().filter(|a| is(a) && field(a).is_some_and(|(_, on)| same(on, on))).count();
            }
            ExprKind::Concat(parts) => {
                read +=
                    parts.iter().filter(|a| is(a) && field(a).is_some_and(|(_, on)| same(on, on))).count();
            }
            _ => {}
        }
    });
    let starts = p.methods.iter().filter(|(k, m)| k.0 == place.0 && m.kind == MethodKind::Ctor);
    let starts: Vec<&Method> = starts.map(|(_, m)| m).collect();
    let begun = |m: &&Method| {
        m.body.iter().flatten().any(|s| {
            matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. })
                if is(target) && matches!(field(target), Some((_, Expr { kind: ExprKind::This, .. }))))
        })
    };
    good && all == read && !starts.is_empty() && given <= starts.len() && starts.iter().all(begun)
}

/// A text that cannot be missing.
fn there(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Str(_) | ExprKind::Concat(_) => true,
        ExprKind::Op(op, _) => op.starts_with("str.") || op == "text" || op == "sb.text",
        ExprKind::Cond { t, e, .. } => there(t) && there(e),
        ExprKind::Cast(e) => there(e),
        _ => false,
    }
}

/// Whether the operation is done with a text that it is given once it is over.
fn looks(op: &str) -> bool {
    ["str.", "sb.", "out.", "err."].iter().any(|k| op.starts_with(k)) || op == "text"
}

/// The builder's text where the field has none.
fn shown(e: &mut Expr, found: &BTreeMap<Place, String>, numbers: &mut Numbers) {
    match &mut e.kind {
        ExprKind::Assign { target, value } if value.ty == Type::Builder => {
            if field(target).is_some_and(|(place, _)| found.contains_key(&place)) {
                (value.ty, value.kind) = (Type::Null, ExprKind::Null);
            }
        }
        ExprKind::Op(op, args) if looks(op) => args.iter_mut().for_each(|a| either(a, found, numbers)),
        ExprKind::Concat(parts) => parts.iter_mut().for_each(|a| either(a, found, numbers)),
        _ => {}
    }
}

fn either(e: &mut Expr, found: &BTreeMap<Place, String>, numbers: &mut Numbers) {
    let ExprKind::Field { obj, class, name } = &e.kind else { return };
    let Some(builder) = found.get(&(class.clone(), name.clone())) else { return };
    let line = e.line;
    let mut new = |ty: Type, kind: ExprKind| {
        let mut e = Expr { id: 0, ty, line, kind };
        numbers.renew(&mut e);
        Box::new(e)
    };
    let own = ExprKind::Field { obj: obj.clone(), class: class.clone(), name: builder.clone() };
    let own = new(Type::Builder, own);
    let (one, two) = (new(Type::Str, e.kind.clone()), new(Type::Str, e.kind.clone()));
    let null = new(Type::Null, ExprKind::Null);
    let c = new(Type::Bool, ExprKind::Binary { op: BinOp::Ne, l: one, r: null });
    let other = new(Type::Str, ExprKind::Op("sb.text".into(), vec![*own]));
    *e = *new(Type::Str, ExprKind::Cond { c, t: two, e: other });
}
