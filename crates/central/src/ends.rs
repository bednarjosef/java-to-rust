//! What is at the end of a container that is not empty. Where the code after a test first looks at one
//! end, the test asks whether something is there, and the generator gives it a name:
//!
//! ```text
//! while (!stack.isEmpty() && a[stack.peek()] >= x) {     while let Some(&top) = stack.last()
//!     stack.pop();                                           && a[top] >= x
//! }                                                      {
//!                                                            stack.pop();
//!                                                        }
//! ```

use crate::generate::same_spot;
use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};

/// The container that the expression looks at an end of, and whether that is its front.
pub fn end_of(e: &Expr) -> Option<(&Expr, bool)> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let front = match name.as_str() {
        "list.first" | "deque.first" | "set.first" | "deque.peek_front" => true,
        "list.last" | "deque.last" | "set.last" | "deque.peek_back" | "str.last" => false,
        "list.get" | "str.char_at" if matches!(args[1].kind, ExprKind::Int(0)) => true,
        "list.get" if is_last(&args[1], &args[0]) => false,
        _ => return None,
    };
    Some((there(&args[0]), front))
}

/// What the program only asks to be there, as Java's `peek()` does with the stack.
pub fn there(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(name, args) if name == "needed" => there(&args[0]),
        _ => e,
    }
}

/// Whether the index is that of the last element: `list.size() - 1`.
pub fn is_last(index: &Expr, of: &Expr) -> bool {
    let ExprKind::Binary { op: BinOp::Sub, l, r } = &index.kind else { return false };
    matches!(r.kind, ExprKind::Int(1))
        && matches!(&l.kind, ExprKind::Op(len, args) if len == "len" && same_spot(&args[0], of))
}

/// The container that the test looks into, and whether it is true for one that has something in it.
pub fn tested(e: &Expr) -> Option<(&Expr, bool)> {
    match &e.kind {
        ExprKind::Unary { op: UnOp::Not, e } => tested(e).map(|(of, holds)| (of, !holds)),
        ExprKind::Op(name, args) if name == "is_empty" || name == "str.is_empty" => {
            Some((there(&args[0]), false))
        }
        ExprKind::Binary { op, l, r } => match (&l.kind, &r.kind, op) {
            (ExprKind::Op(name, args), ExprKind::Int(0), BinOp::Gt | BinOp::Ne)
                if name == "len" || name == "str.len" =>
            {
                Some((there(&args[0]), true))
            }
            (ExprKind::Op(name, args), ExprKind::Int(0), BinOp::Eq) if name == "len" || name == "str.len" => {
                Some((there(&args[0]), false))
            }
            (ExprKind::Op(name, args), ExprKind::Int(1), BinOp::Ge) if name == "len" || name == "str.len" => {
                Some((there(&args[0]), true))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Whether the expression is the place itself, and not the question whether that is there.
fn is_name(e: &Expr, place: &Expr) -> bool {
    std::ptr::eq(there(e), e) && same_spot(e, place)
}

/// The kinds of queues that something is put in front of, by their nodes.
pub fn stacks(p: &Closed, f: &Facts) -> HashSet<u32> {
    let mut found = HashSet::new();
    let mut see = |e: &Expr| {
        if let ExprKind::Op(name, args) = &e.kind
            && matches!(name.as_str(), "deque.push_front" | "deque.offer_front")
        {
            found.insert(f.root(f.of(&args[0]).node));
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    found
}

/// The program with such tests, if it has any. The new expressions have the types of those that they
/// stand for: it is only for the generator to read.
pub fn asked(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut found: HashMap<ExprId, Expr> = HashMap::new();
    let taken = |e: &Expr| {
        f.filled.contains(&e.id) && matches!(&e.kind, ExprKind::Op(op, _) if op == "list.remove_at")
    };
    let mut last = false;
    for m in p.methods.values() {
        let mut all: Vec<&Expr> = Vec::new();
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| all.push(e), &mut |_| {});
        last |= all.iter().any(|e| taken(e));
        for (i, e) in all.iter().enumerate() {
            let Some((of, holds)) = tested(e) else { continue };
            // `!x.isEmpty()` is one test.
            if !crate::infer::pure(of) || i > 0 && found.contains_key(&all[i - 1].id) {
                continue;
            }
            let of_type = f.of(of);
            let fits = match f.shape(of_type) {
                Shape::List | Shape::Deque | Shape::Set => !f.null(f.arg(of_type, 0)),
                Shape::Str => !f.null(of_type),
                _ => false,
            };
            if !fits {
                continue;
            }
            // What comes next to look at it.
            let next = (i + 1..all.len()).filter(|k| is_name(all[*k], of)).find_map(|k| {
                let around = (0..k).rev().map(|i| all[i]).find(|e| !std::ptr::eq(there(e), all[k]))?;
                let counts = matches!(&around.kind, ExprKind::Op(n, _)
                    if matches!(n.as_str(), "is_empty" | "len" | "str.is_empty" | "str.len"));
                (!counts).then_some(around)
            });
            if let Some(end) = next.filter(|e| end_of(e).is_some_and(|(at, _)| same_spot(at, of))) {
                let null = Expr { id: e.id, ty: Type::Null, line: e.line, kind: ExprKind::Null };
                let op = if holds { BinOp::Ne } else { BinOp::Eq };
                let kind = ExprKind::Binary { op, l: Box::new(end.clone()), r: Box::new(null) };
                found.insert(e.id, Expr { kind, ..(*e).clone() });
            }
        }
    }
    if found.is_empty() && !last {
        return None;
    }
    let mut p = p.clone();
    for m in p.methods.values_mut() {
        for s in m.body.iter_mut().flatten() {
            rewrite_stmt(s, &mut |e| {
                if let Some(test) = found.get(&e.id)
                    && tested(e).is_some()
                {
                    *e = test.clone();
                } else if taken(e)
                    && let ExprKind::Op(op, args) = &mut e.kind
                {
                    // The last element of a list that is not empty.
                    *op = "list.remove_last".into();
                    args.truncate(1);
                }
            });
        }
    }
    Some(p)
}
