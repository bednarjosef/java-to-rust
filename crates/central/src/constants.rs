//! What a program has written out once and never changes is known when it is compiled, so that nothing
//! has to be made of it when the program starts.
//!
//! - `filled`: a block of code that only puts such values into a table is part of the table's value.
//! - `sets`: one that is only asked whether it has something is a list: `const KEYWORDS: [&str; 4]`, and
//!   `KEYWORDS.contains(&word)`. Looking through a few values is quicker than hashing one.
//! - `lookups`: a map that is only looked into is a function: `match name { "small" => Some(1), .. }`.

mod filled;
mod lookups;
mod sets;

use crate::ir::{Expr, ExprKind};
use crate::specialize::Closed;
use hashbrown::HashSet;

type Name = (String, String);

pub fn improve(p: &mut Closed) {
    let known = Known::of(p);
    filled::improve(p, &known);
    sets::improve(p, &known);
    lookups::improve(p, &known);
}

/// The statics that are a number, a text or the like, written out.
struct Known(HashSet<Name>);

impl Known {
    fn of(p: &Closed) -> Known {
        let mut known = Known(HashSet::new());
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
            _ => false,
        }
    }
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
