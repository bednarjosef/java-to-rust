//! What an iterator still has, as a stream: `Stream.of(..)` of a reader's own iterator that goes into
//! a list, or that something is done with. Asking for the next one has effects, and can fail: that is
//! a loop, `while reader.has_next()? { records.push(reader.next()?) }`, and the rest of the statement
//! goes on with the list.

use crate::dissolve::{Numbers, each_list, first_part_mut};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, declared};
use hashbrown::HashSet;

/// The steps that ask for all elements.
const WHOLE: [&str; 17] = [
    "average",
    "collect",
    "count",
    "distinct",
    "filter",
    "fold",
    "for_each",
    "map",
    "max",
    "max_by",
    "min",
    "min_by",
    "reduce",
    "sorted",
    "sorted_by",
    "sum",
    "to_array",
];

/// Makes loops of the streams that are gone through where they are made.
pub fn gather(p: &mut Closed) -> bool {
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let mut names = declared(body);
        names.extend(m.params.iter().map(|q| q.name.clone()));
        let names: HashSet<String> =
            names.iter().map(|n| n.split('#').next().unwrap_or(n).to_string()).collect();
        each_list(body, &mut |list| {
            for mut s in std::mem::take(list) {
                if let Some(ahead) = gathered(&mut s, &names, &mut numbers) {
                    list.extend(ahead);
                    changed = true;
                }
                if !matches!(&s.kind, StmtKind::Block(b) if b.is_empty()) {
                    list.push(s);
                }
            }
        });
    }
    numbers.give_back(p);
    changed
}

/// The loop that has to run before the statement, which has the list then; or instead of it.
fn gathered(s: &mut Stmt, names: &HashSet<String>, numbers: &mut Numbers) -> Option<Vec<Stmt>> {
    let line = s.line;
    let stmt = |kind| Stmt { line, kind };
    if let StmtKind::Expr(e) = &mut s.kind
        && let ExprKind::Op(op, args) = &mut e.kind
        && op == "stream.for_each"
        && let [stream, Expr { kind: ExprKind::Lambda { params, body, .. }, .. }] = &mut args[..]
        && let [q] = &params[..]
        && !returns(body)
        && let Some((more, next)) = source(stream)
    {
        let mut all = vec![stmt(StmtKind::Let { name: q.name.clone(), ty: q.ty.clone(), init: Some(next) })];
        all.append(body);
        all.retain(|s| !matches!(s.kind, StmtKind::Return(None)));
        s.kind = StmtKind::Block(Vec::new());
        return Some(vec![stmt(turns(more, all))]);
    }
    let mut at = match &mut s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if matches!(target.kind, ExprKind::Local(_)) =>
        {
            value
        }
        StmtKind::Expr(e)
        | StmtKind::Let { init: Some(e), .. }
        | StmtKind::Return(Some(e))
        | StmtKind::Each { over: e, .. } => e,
        _ => return None,
    };
    // Whether something before that takes only some of the elements.
    let mut some = false;
    let (list, from) = loop {
        if let ExprKind::Op(op, _) = &at.kind {
            some |= op.strip_prefix("stream.").is_some_and(|step| !WHOLE.contains(&step));
        }
        if let ExprKind::Op(op, args) = &at.kind
            && op == "stream.collect"
            && !some
            && matches!(&args[1].kind, ExprKind::Op(into, _) if into == "into.list")
            && is_source(&args[0])
        {
            break (at.ty.clone(), true);
        }
        // Steps that only look at the elements can as well do so when all are there.
        if !some
            && let ExprKind::Op(op, args) = &at.kind
            && ["filter", "map", "sorted", "distinct"]
                .iter()
                .any(|step| op.strip_prefix("stream.") == Some(step))
            && args[1..].iter().all(still)
            && is_source(&args[0])
            && let Type::Stream(of) = &args[0].ty
        {
            break (Type::List(of.clone()), false);
        }
        at = first_part_mut(at)?;
    };
    let Type::List(of) = &list else { return None };
    let of = (**of).clone();
    let stream = match &mut at.kind {
        ExprKind::Op(_, args) => &mut args[0],
        _ => return None,
    };
    let kept = stream.ty.clone();
    let (more, next) = source(stream)?;
    let mut new = |ty: &Type, kind| Expr { id: numbers.id(), ty: ty.clone(), line, kind };
    let name = match &of {
        Type::Class(c, _) => format!("{}s", crate::generate::snake(c.rsplit('.').next().unwrap_or(c))),
        _ => String::new(),
    };
    let name = if name.is_empty() || names.contains(&name) { "all".to_string() } else { name };
    let empty = new(&list, ExprKind::Op("list.new".into(), Vec::new()));
    let (local, value) = (new(&list, ExprKind::Null), new(&list, ExprKind::Null));
    let name = numbers.name(&name);
    let local = Expr { kind: ExprKind::Local(name.clone()), ..local };
    let push = ExprKind::Op("list.push".into(), vec![local, next]);
    let push = Expr { id: numbers.id(), ty: Type::Bool, line, kind: push };
    let value = Expr { kind: ExprKind::Local(name.clone()), ..value };
    if from {
        *at = value;
    } else {
        *stream = Expr { id: numbers.id(), ty: kept, line, kind: ExprKind::Op("stream".into(), vec![value]) };
    }
    Some(vec![
        stmt(StmtKind::Let { name, ty: list, init: Some(empty) }),
        stmt(turns(more, vec![stmt(StmtKind::Expr(push))])),
    ])
}

fn turns(cond: Expr, body: Vec<Stmt>) -> StmtKind {
    StmtKind::Loop { label: None, cond: Some(cond), update: Vec::new(), body, after: false }
}

/// Whether a function gives something, or ends before its last statement.
fn returns(body: &[Stmt]) -> bool {
    let (mut all, mut some) = (0, false);
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Return(e) = &s.kind {
            (all, some) = (all + 1, some || e.is_some());
        }
    });
    some || all > usize::from(matches!(body.last(), Some(Stmt { kind: StmtKind::Return(None), .. })))
}

/// Whether a function only works out something of what it is given.
fn still(f: &Expr) -> bool {
    match &f.kind {
        ExprKind::Lambda { body, .. } => match &body[..] {
            [Stmt { kind: StmtKind::Return(Some(e)), .. }] => pure(e),
            _ => false,
        },
        _ => false,
    }
}

/// `Stream.until_none(() -> it.hasNext() ? it.next() : null)`
pub fn is_source(e: &Expr) -> bool {
    let ExprKind::Op(op, args) = &e.kind else { return false };
    let [Expr { kind: ExprKind::Lambda { params, body, .. }, .. }] = &args[..] else { return false };
    let [Stmt { kind: StmtKind::Return(Some(Expr { kind: ExprKind::Cond { e, .. }, .. })), .. }] = &body[..]
    else {
        return false;
    };
    op == "stream.until_none" && params.is_empty() && matches!(e.kind, ExprKind::Null)
}

/// Whether there is another one, and the next one.
fn source(e: &mut Expr) -> Option<(Expr, Expr)> {
    if !is_source(e) {
        return None;
    }
    let ExprKind::Op(_, args) = &mut e.kind else { return None };
    let ExprKind::Lambda { body, .. } = &mut args[0].kind else { return None };
    let Some(StmtKind::Return(Some(e))) = body.pop().map(|s| s.kind) else { return None };
    let ExprKind::Cond { c, t, .. } = e.kind else { return None };
    Some((*c, *t))
}
