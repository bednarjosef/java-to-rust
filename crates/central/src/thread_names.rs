//! The names of threads, for a program that asks for them: `Thread.currentThread().getName()`. What a
//! thread does begins with its name then, `() -> { name("worker"); .. }`, and it is started with it.
//! One that is given no name has the number that Java gives it, where the text shows how many were
//! made before it.

use crate::ir::*;
use crate::specialize::Closed;

/// What the thread that asks is called.
const ASKED: &str = "thread.name";
/// The name of the thread that runs the function that begins with it.
const NAMED: &str = "thread.named";
/// A thread that has something to do, and maybe a name.
const MADE: &str = "thread.with";

/// The name in a function that begins with one.
pub fn of(function: &Expr) -> Option<&Expr> {
    let ExprKind::Lambda { body, .. } = &function.kind else { return None };
    let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &body.first()?.kind else {
        return None;
    };
    args.first().filter(|_| name == NAMED)
}

/// The function without its name.
pub fn without(function: &Expr) -> Expr {
    let mut function = function.clone();
    if of(&function).is_some()
        && let ExprKind::Lambda { body, .. } = &mut function.kind
    {
        body.remove(0);
    }
    function
}

pub fn give(p: &mut Closed) {
    let mut asked = false;
    let mut made = Vec::new();
    let mut pools = false;
    for (key, m) in &p.methods {
        let mut here = 0;
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind {
                    asked |= name == ASKED;
                    pools |= name == "pool.submit" || name == "task.run" || name == "pool.all";
                    here += usize::from(name == MADE && args.len() == 1);
                    pools |= name == "thread.of" || name == "thread.start" && args.len() == 2;
                }
            },
            &mut |_| {},
        );
        if here > 0 {
            made.push(key.clone());
        }
    }
    let mut next = p.exprs;
    // Java counts all that have no name, whoever makes them.
    let mut known = !pools || !asked;
    if !asked {
        // Nobody can tell what they are called.
    } else if let [key] = &made[..]
        && *key == p.entry
    {
        let mut body = p.methods.get_mut(key).and_then(|m| m.body.take()).unwrap_or_default();
        let mut count = Some(0);
        numbered(&mut body, &mut count, &mut next);
        known &= count.is_some();
        p.methods.get_mut(key).expect("looked up above").body = Some(body);
    } else {
        known &= made.is_empty();
    }
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut |e| begin(e, &mut next));
    }
    p.exprs = next;
    if !known {
        for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
            rewrite_stmts(body, &mut |e| {
                if matches!(&e.kind, ExprKind::Op(name, _) if name == ASKED) {
                    let text = "the name of a thread that has none".to_string();
                    let text = Expr { id: 0, ty: Type::Str, line: e.line, kind: ExprKind::Str(text) };
                    e.kind = ExprKind::Op("todo".into(), vec![text]);
                }
            });
        }
    }
}

fn make(next: &mut ExprId, ty: Type, line: u32, kind: ExprKind) -> Expr {
    *next += 1;
    Expr { id: *next, ty, line, kind }
}

/// Puts the name of a thread at the beginning of what it does.
fn begin(e: &mut Expr, next: &mut ExprId) {
    let line = e.line;
    let ExprKind::Op(op, args) = &mut e.kind else { return };
    if op != MADE || args.len() != 2 {
        return;
    }
    let name = args.pop().expect("two operands");
    let named = make(next, Type::Void, line, ExprKind::Op(NAMED.into(), vec![name]));
    let named = Stmt { line, kind: StmtKind::Expr(named) };
    let function = &mut args[0];
    if let ExprKind::Lambda { body, .. } = &mut function.kind {
        body.insert(0, named);
        return;
    }
    let ty = function.ty.clone();
    let given = std::mem::replace(function, make(next, ty, line, ExprKind::Null));
    let call = make(next, Type::Void, line, ExprKind::Op("call".into(), vec![given]));
    let body = vec![named, Stmt { line, kind: StmtKind::Expr(call) }];
    function.kind = ExprKind::Lambda { params: Vec::new(), body, method: None };
}

/// Gives those without a name their numbers. `count`: how many there are before, as long as that is known.
fn numbered(body: &mut [Stmt], count: &mut Option<i64>, next: &mut ExprId) {
    for i in 0..body.len() {
        let (before, rest) = body.split_at_mut(i);
        let s = &mut rest[0];
        let round = position(before.last(), s);
        let some = nameless(std::slice::from_ref(s)) > 0;
        match &mut s.kind {
            StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => {
                let made = nameless(body);
                if made == 0 {
                    continue;
                }
                if let (Some(first), Some(i), 1) = (*count, round, made) {
                    let position = |next: &mut ExprId| {
                        let local = make(next, Type::I32, 0, ExprKind::Local(i.clone()));
                        if first == 0 {
                            return local;
                        }
                        let first = make(next, Type::I32, 0, ExprKind::Int(first));
                        let (l, r) = (local.into(), first.into());
                        make(next, Type::I32, 0, ExprKind::Binary { op: BinOp::Add, l, r })
                    };
                    rewrite_stmts(body, &mut |e| {
                        name(e, next, &mut |next| {
                            let position = position(next);
                            let word = make(next, Type::Str, 0, ExprKind::Str("Thread-".into()));
                            let parts = vec![word, position];
                            make(next, Type::Str, 0, ExprKind::Concat(parts))
                        });
                    });
                }
                *count = None;
            }
            StmtKind::Let { .. } | StmtKind::Expr(_) => rewrite_stmt(s, &mut |e| {
                name(e, next, &mut |next| {
                    let n = count.unwrap_or_default();
                    *count = count.map(|n| n + 1);
                    make(next, Type::Str, 0, ExprKind::Str(format!("Thread-{n}")))
                });
            }),
            StmtKind::Block(body) | StmtKind::Try { body, .. } => numbered(body, count, next),
            _ if some => *count = None,
            _ => {}
        }
    }
}

fn name(e: &mut Expr, next: &mut ExprId, called: &mut dyn FnMut(&mut ExprId) -> Expr) {
    let line = e.line;
    if let ExprKind::Op(op, args) = &mut e.kind
        && op == MADE
        && args.len() == 1
    {
        args.push(Expr { line, ..called(next) });
    }
}

/// How many threads without a name the statements make.
fn nameless(body: &[Stmt]) -> usize {
    let mut found = 0;
    walk(
        body,
        &mut |e| {
            found += usize::from(matches!(&e.kind, ExprKind::Op(op, args) if op == MADE && args.len() == 1));
        },
        &mut |_| {},
    );
    found
}

/// The variable that says which round of the loop it is, from 0 on.
fn position(before: Option<&Stmt>, s: &Stmt) -> Option<String> {
    let StmtKind::Let { name, init: Some(Expr { kind: ExprKind::Int(0), .. }), .. } = &before?.kind else {
        return None;
    };
    let StmtKind::Loop { cond: Some(_), update, body, .. } = &s.kind else { return None };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op: BinOp::Add, value, .. } = &step.kind else { return None };
    let one = matches!(value.kind, ExprKind::Int(1));
    let this = matches!(&target.kind, ExprKind::Local(n) if n == name);
    let mut leaves = false;
    walk(body, &mut |_| {}, &mut |s| {
        leaves |= matches!(s.kind, StmtKind::Continue(_) | StmtKind::Break(_));
    });
    (one && this && !leaves && !crate::specialize::assigns(body, name)).then(|| name.clone())
}
