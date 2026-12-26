//! What is only made to be walked is made where it is walked: `for c in text.chars()` for
//! `char[] letters = text.toCharArray();` and a loop over `letters`.

use crate::dissolve::{is_const, made_empty};
use crate::ir::*;
use crate::specialize::Closed;
use crate::stretches::each_list;

/// How much a loop walks at most that is made where it begins.
const SMALL: usize = 12;

/// Whether there are threads: a lock for what a loop walks would be held until its end.
pub fn threads(p: &Closed) -> bool {
    let mut found = false;
    let mut see = |e: &Expr| {
        found |= matches!(&e.kind, ExprKind::Op(name, _) if ["thread.", "lock.", "pool."].iter().any(|n| name.starts_with(n)));
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    found
}

/// Makes what only the head of a loop asks for there.
pub fn walked(body: &mut Vec<Stmt>) {
    each_list(body, &mut |list| {
        for i in (0..list.len()).rev() {
            let Some(at) = walker(&list[i..]) else { continue };
            let Stmt { kind: StmtKind::Let { init: Some(made), .. }, .. } = list.remove(i) else { continue };
            if let StmtKind::Each { over, .. } = &mut list[i + at - 1].kind {
                *over = made;
            }
        }
    });
}

/// Where the loop is that is the only one to ask for what the first of the statements makes, if
/// nothing before it does anything.
fn walker(list: &[Stmt]) -> Option<usize> {
    let StmtKind::Let { name, init: Some(made), .. } = &list[0].kind else { return None };
    let mut size = 0;
    walk_expr(made, &mut |_| size += 1, &mut |_| {});
    if size > SMALL || matches!(made.kind, ExprKind::Items(_) | ExprKind::NewArray(_) | ExprKind::Cond { .. })
    {
        return None;
    }
    let calm = |s: &Stmt| match &s.kind {
        StmtKind::Let { init: None, .. } => true,
        StmtKind::Let { init: Some(e), .. } => {
            is_const(e) || matches!(&e.kind, ExprKind::Op(op, args) if made_empty(op) && args.is_empty())
        }
        _ => false,
    };
    let at = 1 + list[1..].iter().position(|s| !calm(s))?;
    let StmtKind::Each { over, .. } = &list[at].kind else { return None };
    let mut asked = 0;
    walk(
        &list[1..],
        &mut |e| asked += usize::from(matches!(&e.kind, ExprKind::Local(n) if n == name)),
        &mut |_| {},
    );
    (asked == 1 && matches!(&over.kind, ExprKind::Local(n) if n == name)).then_some(at)
}
