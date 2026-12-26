//! What a program has written out once and never changes is known when it is compiled, so that nothing
//! has to be made of it when the program starts.
//!
//! - `checked`: an object whose constructor finds nothing wrong with such values is written out, too.
//! - `evaluated`: a number or a text that takes calls and tables to find is found when the program is
//!   ported: `const KING_TOWER: i32 = 31`.
//! - `filled`: a block of code that only puts such values into a table is part of the table's value.
//! - `sets`: one that is only asked whether it has something is a list: `const KEYWORDS: [&str; 4]`, and
//!   `KEYWORDS.contains(&word)`. Looking through a few values is quicker than hashing one.
//! - `once`: a number that several classes declare under the same name is declared once.
//! - `lookups`: a map that is only looked into is a function: `match name { "small" => Some(1), .. }`.

mod checked;
mod evaluated;
mod filled;
mod lookups;
mod once;
mod sets;

use crate::construct::{Part, plan};
use crate::ir::{BinOp, Expr, ExprKind, Method, MethodKind, Type, walk};
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashSet;

type Name = (String, String);

pub fn improve(p: &mut Closed) {
    if crate::enums::starts_watched(p.methods.values()) {
        p.failing = evaluated::failing(p);
    }
    evaluated::improve(p);
    evaluated::give(p);
    once::improve(p);
    checked::improve(p, &Known::of(p));
    let known = Known::of(p);
    filled::improve(p, &known);
    sets::improve(p, &known);
    lookups::improve(p, &known);
}

/// The statics that are a number, a text or the like, written out, and the constructors of objects that
/// are no more than their arguments.
struct Known(HashSet<Name>, HashSet<MethodKey>);

impl Known {
    fn of(p: &Closed) -> Known {
        let mut known = Known(HashSet::new(), records(p));
        // One can be named after another that comes later.
        loop {
            let before = known.0.len();
            for s in p.statics.iter().filter(|s| s.is_final) {
                if s.init.as_ref().is_some_and(|e| known.has(e)) {
                    known.0.insert((s.class.clone(), s.name.clone()));
                }
            }
            if known.0.len() == before {
                return known;
            }
        }
    }

    /// Whether the expression is a number, a text or the like, written out.
    fn has(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. } => true,
            ExprKind::Unary { e, .. } | ExprKind::Cast(e) => self.has(e),
            ExprKind::Static { class, name } => self.0.contains(&(class.clone(), name.clone())),
            ExprKind::New { ctor, args } => {
                matches!(&e.ty, Type::Class(c, _) if self.1.contains(&(c.clone(), ctor.clone())))
                    && args.iter().all(|a| self.has(a))
            }
            _ => false,
        }
    }
}

/// The constructors that only keep what they are given, in fields that never change, where nothing asks
/// whether two objects are the same one: another object with the same in it is as good.
fn records(p: &Closed) -> HashSet<MethodKey> {
    let fixed = crate::subjects::fixed(p);
    let mut same: HashSet<&String> = HashSet::new();
    let mut any = false;
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } = &e.kind
                    && !matches!(l.kind, ExprKind::Null)
                    && !matches!(r.kind, ExprKind::Null)
                {
                    let classes = [l, r].into_iter().filter_map(|e| match &e.ty {
                        Type::Class(c, _) => Some(c),
                        _ => None,
                    });
                    same.extend(classes);
                    any |= l.ty == Type::Any || r.ty == Type::Any;
                }
            },
            &mut |_| {},
        );
    }
    if any {
        return HashSet::new();
    }
    let is = |(key, m): &(&MethodKey, &Method)| {
        let Some(class) = p.classes.get(&key.0).filter(|_| m.kind == MethodKind::Ctor) else { return false };
        let plan = plan(m.body.as_deref().unwrap_or_default());
        class.fields.iter().all(|f| fixed.contains(&(key.0.clone(), f.name.clone())))
            && class.fields.len() == plan.fields.len()
            && p.supers(&key.0).all(|c| p.classes.get(c).is_none_or(|c| c.fields.is_empty()))
            && plan.rest.is_empty()
            && plan.parts.iter().all(|p| {
                matches!(p, Part::Field(_, Expr { kind: ExprKind::Local(n), .. })
                    if m.params.iter().any(|p| p.name == *n))
            })
            && !same.iter().any(|c| p.extends(&key.0, c) || p.extends(c, &key.0))
    };
    p.methods.iter().filter(is).map(|(key, _)| key.clone()).collect()
}

/// The values that such an operation is given: side by side, or in an array.
fn listed(args: &[Expr]) -> &[Expr] {
    match args {
        [Expr { kind: ExprKind::Items(items), .. }] => items,
        _ => args,
    }
}

/// The values of a set that is written out.
fn values(e: &Expr) -> Option<&[Expr]> {
    let ExprKind::Op(op, args) = &e.kind else { return None };
    match (op.as_str(), &args[..]) {
        ("set.of" | "set.with" | "set.enum_of" | "set.new_hash" | "set.new_linked", _) => Some(listed(args)),
        ("set.copy_hash" | "set.copy_linked" | "set.frozen_copy" | "set.view", [from]) => match &from.kind {
            ExprKind::Op(op, args) if matches!(op.as_str(), "array.to_list" | "list.of") => {
                Some(listed(args))
            }
            _ => values(from),
        },
        _ => None,
    }
}
