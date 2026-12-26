//! An array that the program looks at as a list, `Arrays.asList(names)`: that is no list of its own,
//! what is put into it is in the array. Both are a `Vec` in Rust, so that the array itself is the list.
//! Where the list is only asked something on the spot, it stays a list of what is in the array.

use crate::dissolve::each_expr;
use crate::ir::*;
use crate::specialize::Closed;

/// The operation of the front ends, for an array or for values that are listed.
const LISTED: &str = "array.to_list";

/// The same for now, where the list goes when it has been asked.
const ASKED: &str = "array.to_list of its own";

/// What changes the list that it is asked of.
const CHANGERS: [&str; 13] = [
    "list.clear",
    "list.fill",
    "list.replace_all",
    "list.reverse",
    "list.rotate",
    "list.set",
    "list.shuffle",
    "list.sort",
    "list.sort_by",
    "list.sort_natural",
    "list.swap",
    "list.view",
    "list.sub",
];

/// What keeps the list that it is given.
const KEEPERS: [&str; 12] = [
    ".add",
    ".push",
    ".push_first",
    ".push_value",
    ".put",
    ".offer",
    ".insert",
    ".set",
    ".get_or",
    ".new_with",
    ".of",
    ".put_new",
];

pub fn listed(p: &mut Closed) {
    let mut any = false;
    each_expr(p, &mut |e| any |= is_listed(e));
    if !any {
        return;
    }
    let mut viewed = false;
    let mut ask = |e: &mut Expr| {
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        if name == LISTED {
            return;
        }
        let changes = CHANGERS.contains(&name.as_str());
        let keeps = KEEPERS.iter().any(|k| name.ends_with(k));
        for (i, a) in args.iter_mut().enumerate() {
            if is_listed(a)
                && !(i == 0 && changes || i > 0 && keeps)
                && let ExprKind::Op(name, _) = &mut a.kind
            {
                *name = ASKED.into();
            }
        }
    };
    each_mut(p, &mut ask);
    each_mut(p, &mut |e| {
        if is_listed(e)
            && let ExprKind::Op(_, args) = &mut e.kind
        {
            *e = args.remove(0);
            viewed = true;
        }
    });
    each_mut(p, &mut |e| {
        if let ExprKind::Op(name, _) = &mut e.kind
            && name == ASKED
        {
            *name = LISTED.into();
        }
    });
    p.listed |= viewed;
}

/// Whether the expression makes a list of an array that is there already.
fn is_listed(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, args) if name == LISTED
        && matches!(args[0].ty, Type::Array(_))
        && !matches!(args[0].kind, ExprKind::Items(_) | ExprKind::NewArray(_)))
}

fn each_mut(p: &mut Closed, f: &mut dyn FnMut(&mut Expr)) {
    p.methods.values_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, f));
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, f));
}
