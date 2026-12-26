//! `initCause` gives an exception its cause after it was made, for classes whose constructors take
//! none. In the port, any of them can have it from the start. Where the program never asks for a
//! cause, nobody needs it.

use crate::ir::*;
use crate::specialize::Closed;

const GIVES: &str = "exc.init_cause";

pub fn given(p: &mut Closed) {
    let (mut gives, mut asks) = (false, false);
    crate::dissolve::each_expr(p, &mut |e| {
        if let ExprKind::Op(name, _) = &e.kind {
            gives |= name == GIVES;
            asks |= name == "exc.cause";
        }
    });
    if !gives {
        return;
    }
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        crate::dissolve::each_list(body, &mut at_once);
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Op(name, args) = &mut e.kind else { return };
            if name != GIVES {
                return;
            }
            let kept = takes(&mut args[0]);
            if kept || !asks && crate::infer::pure(&args[1]) {
                let cause = args.pop().expect("the cause");
                let mut made = args.pop().expect("the exception");
                if kept {
                    give(&mut made, cause);
                }
                *e = made;
            }
        });
        // Only the giving was the point of such a statement.
        crate::dissolve::each_list(body, &mut |list| {
            list.retain(|s| !matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Local(_), .. })));
        });
    }
}

/// The new exception that the expression is, where that has no cause yet.
fn made(e: &mut Expr) -> Option<&mut Vec<Expr>> {
    match &mut e.kind {
        ExprKind::New { ctor, args } if ctor == "library" && args.iter().all(|a| a.ty == Type::Str) => {
            Some(args)
        }
        ExprKind::Cast(inner) => made(inner),
        _ => None,
    }
}

fn takes(e: &mut Expr) -> bool {
    made(e).is_some_and(|args| args.len() < 2)
}

fn give(e: &mut Expr, cause: Expr) {
    if let Some(args) = made(e) {
        if args.is_empty() {
            args.push(Expr { ty: Type::Str, kind: ExprKind::Null, ..cause.clone() });
        }
        args.push(cause);
    }
}

/// `E e = new E(text); e.initCause(cause);` is `E e = new E(text, cause);`.
fn at_once(list: &mut Vec<Stmt>) {
    let mut at = 1;
    while at < list.len() {
        let (before, after) = list.split_at_mut(at);
        if let StmtKind::Let { name, init: Some(init), .. } = &mut before[at - 1].kind
            && let StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }) = &mut after[0].kind
            && op == GIVES
            && matches!(&args[0].kind, ExprKind::Local(n) if n == name)
            && takes(init)
        {
            give(init, args.pop().expect("the cause"));
            list.remove(at);
            continue;
        }
        at += 1;
    }
}
