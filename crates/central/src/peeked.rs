//! What is looked at and then taken away is taken: `int top = queue.peek(); queue.remove();` is
//! `let top = queue.pop_front()`.

use crate::fill::same;
use crate::infer::pure;
use crate::ir::*;
use crate::stretches::each_list;

/// Rewrites such pairs of statements. `missing` says that the program catches what comes of an element
/// that is not there.
pub fn peeked(body: &mut Vec<Stmt>, missing: bool) {
    each_list(body, &mut |list| {
        for i in (1..list.len()).rev() {
            let (first, second) = list.split_at_mut(i);
            let StmtKind::Let { init: Some(value), .. } = &mut first[i - 1].kind else { continue };
            let StmtKind::Expr(Expr { kind: ExprKind::Op(take, of), .. }) = &second[0].kind else { continue };
            if of.iter().all(pure) && takes(value, take, of, missing) {
                list.remove(i);
            }
        }
    });
}

/// Makes the value take what it only looks at, if that is what `take` takes from `of`.
fn takes(value: &mut Expr, take: &str, of: &[Expr], missing: bool) -> bool {
    let mut at = value;
    loop {
        match &mut at.kind {
            ExprKind::Cast(inner) if !missing => at = inner,
            ExprKind::Op(look, args) => {
                let Some(taking) = taking(look, take, args.len()) else { return false };
                if args.len() != of.len() || !args.iter().zip(of).all(|(a, b)| same(a, b)) {
                    return false;
                }
                *look = taking.into();
                return true;
            }
            _ => return false,
        }
    }
}

/// The operation that takes what `look` gives and `take` takes, and fails where one of them does.
fn taking(look: &str, take: &str, args: usize) -> Option<&'static str> {
    Some(match (look, take) {
        ("deque.peek_front", "deque.poll_front") => "deque.poll_front",
        ("deque.peek_front" | "deque.first", "deque.pop_front") | ("deque.first", "deque.poll_front") => {
            "deque.pop_front"
        }
        ("deque.peek_back", "deque.poll_back") => "deque.poll_back",
        ("deque.peek_back" | "deque.last", "deque.pop_back") | ("deque.last", "deque.poll_back") => {
            "deque.pop_back"
        }
        ("list.last", "list.remove_last") => "list.remove_last",
        ("list.first", "list.remove_first") => "list.remove_first",
        ("list.get", "list.remove_at") if args == 2 => "list.remove_at",
        _ => return None,
    })
}
