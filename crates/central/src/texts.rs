//! Texts that are still being built, where any text can stand: `count(builder)` for a
//! `CharSequence` that is only read. Whoever reads it reads what the text is by then.

use crate::copies::{Of, copied, returned};
use crate::ir::*;
use crate::specialize::Closed;
use crate::there::targets;

/// Gives the text of such a builder, where nothing adds to it until it has been read; says whether there
/// was one.
pub fn texts(p: &mut Closed) -> bool {
    if !p.methods.values().any(|m| takes_builders(p, m)) {
        return false;
    }
    let of = Of {
        place: |t| *t == Type::Str,
        other: |t| *t == Type::Builder,
        reads,
        copied: |_| (Type::Str, "sb.text"),
        changes: false,
        missing: &|_| false,
    };
    let mut out = p.clone();
    copied(p, &of, &mut out);
    *p = out;
    true
}

fn reads(op: &str, i: usize) -> bool {
    let starts = |of: &str| op.starts_with(of);
    matches!(op, "text" | "regex.matches" | "regex.split")
        || starts("str.")
        || starts("out.")
        || starts("err.")
        || starts("sb.") && i > 0
}

/// Whether something in the method gives a builder to a place for a text.
fn takes_builders(p: &Closed, m: &Method) -> bool {
    fn builds(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Cond { t, e, .. } => builds(t) || builds(e),
            _ => e.ty == Type::Builder,
        }
    }
    let found = std::cell::Cell::new(false);
    walk(
        m.body.as_deref().unwrap_or_default(),
        &mut |e| {
            let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &e.kind else { return };
            for (i, _) in args.iter().enumerate().filter(|(_, a)| builds(a)) {
                let text =
                    |k| p.methods.get(k).and_then(|m| m.params.get(i)).is_some_and(|q| q.ty == Type::Str);
                found.set(found.get() || targets(p, e).iter().any(text));
            }
        },
        &mut |s| {
            if let StmtKind::Let { ty: Type::Str, init: Some(e), .. } = &s.kind {
                found.set(found.get() || builds(e));
            }
        },
    );
    if m.ret == Type::Str {
        returned(m, &mut |e| found.set(found.get() || builds(e)));
    }
    found.get()
}
