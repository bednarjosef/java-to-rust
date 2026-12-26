//! What a function gives, as statements that stand where it would be called.

use crate::dissolve::Numbers;
use crate::ir::*;

/// Whether the body can stand there: it gives a value at the end of each of its ways, none of them out
/// of a loop, and each of its values is one of these.
pub fn gives(body: &[Stmt], fits: &dyn Fn(&Expr) -> bool) -> bool {
    let mut all = true;
    walk(body, &mut |_| {}, &mut |s| match &s.kind {
        StmtKind::Return(e) => all &= e.as_ref().is_some_and(fits),
        StmtKind::Try { .. } | StmtKind::Loop { .. } | StmtKind::Each { .. } | StmtKind::Labeled { .. } => {
            all &= !returns(std::slice::from_ref(s));
        }
        _ => {}
    });
    all && leaves(body) && !body.is_empty() && nested(&mut body.to_vec(), &mut |_| {})
}

/// The value that the statements end with, which is taken out of them; nothing, if they only fail.
pub fn value(body: &mut Vec<Stmt>, ty: &Type, numbers: &mut Numbers) -> Option<Expr> {
    if !returns(body) {
        return None;
    }
    if !returns(&body[..body.len() - 1])
        && let Some(Stmt { kind: StmtKind::Return(_), .. }) = body.last()
        && let Some(Stmt { kind: StmtKind::Return(value), .. }) = body.pop()
    {
        return value;
    }
    let name = numbers.name("value");
    let line = body[0].line;
    let local = |line| Expr { id: 0, ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) };
    nested(body, &mut |s| {
        if let StmtKind::Return(value) = &mut s.kind
            && let Some(value) = value.take()
        {
            let target = Box::new(Expr { id: numbers.id(), ..local(s.line) });
            let kind = ExprKind::Assign { target, value: Box::new(value) };
            s.kind = StmtKind::Expr(Expr { id: numbers.id(), ty: ty.clone(), line: s.line, kind });
        }
    });
    body.insert(0, Stmt { line, kind: StmtKind::Let { name: name.clone(), ty: ty.clone(), init: None } });
    Some(Expr { id: numbers.id(), ..local(line) })
}

/// Has what follows an `if` that leaves in its `else`, and calls `f` with each `return`. Whether that
/// can be.
fn nested(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Stmt)) -> bool {
    let Some(i) = body.iter().position(|s| returns(std::slice::from_ref(s))) else { return true };
    let mut rest = body.split_off(i + 1);
    let last = body.last_mut().expect("it was found");
    match &mut last.kind {
        StmtKind::Return(_) => {
            f(last);
            true
        }
        StmtKind::If { t, e, .. } => {
            match (leaves(t), leaves(e)) {
                (true, true) => {}
                (true, false) => e.append(&mut rest),
                (false, true) => t.append(&mut rest),
                (false, false) => return false,
            }
            nested(t, f) && nested(e, f)
        }
        _ => false,
    }
}

pub fn returns(body: &[Stmt]) -> bool {
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| found |= matches!(s.kind, StmtKind::Return(_)));
    found
}

/// Whether nothing after the statements runs.
fn leaves(body: &[Stmt]) -> bool {
    match body.last().map(|s| &s.kind) {
        Some(StmtKind::Return(_) | StmtKind::Throw(_)) => true,
        Some(StmtKind::If { t, e, .. }) => leaves(t) && leaves(e),
        _ => false,
    }
}
