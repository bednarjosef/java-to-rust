//! What is to be done with what a task gives: `price.thenApply(p -> p * 2)`. Where the task is started
//! right there, its own thread goes on with that. One that has a name already is waited for, and so
//! are the two of `price.thenCombine(tax, Double::sum)`: from there on there is a value, and no task.
//! When another thread does its work is not said anywhere, so it may as well have done it by then.

use crate::ir::*;
use std::collections::{HashMap, HashSet};

/// What a function makes of the value of a task.
const THEN: &str = "task.then";
/// The same, where that is a task again.
const THEN_TASK: &str = "task.then_task";
/// What a function makes of the values of two.
const WITH: &str = "task.with";
/// A value that is there from the start.
const DONE: &str = "task.done";
/// Ends when all of the others have ended.
const ALL: &str = "task.all_of";
const JOIN: &str = "task.join";
const STARTS: [&str; 3] = ["task.run", "task.run_by", "pool.submit"];

/// Makes tasks and values of them. `made` numbers a new expression.
pub fn values(body: &mut Vec<Stmt>, next: &mut ExprId) {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            found |= matches!(&e.kind, ExprKind::Op(n, _)
                if [THEN, THEN_TASK, WITH, DONE, ALL, "task.run_by"].contains(&n.as_str()));
        },
        &mut |_| {},
    );
    if !found {
        return;
    }
    let mut work = Work { next, known: HashMap::new() };
    rewrite_stmts(body, &mut |e| {
        // Each of them is waited for at the same place.
        if op(e, JOIN).is_some_and(|a| matches!(a, [all] if op(all, ALL).is_some())) {
            e.kind = ExprKind::Op("task.wait".into(), Vec::new());
        }
        work.go_on(e);
    });
    crate::dissolve::each_list(body, &mut |list| work.apart(list));
    work.named(body);
    rewrite_stmts(body, &mut |e| {
        if let ExprKind::Local(n) = &e.kind
            && let Some(ty) = work.known.get(n)
        {
            e.ty = ty.clone();
        }
    });
    rewrite_stmts(body, &mut |e| {
        if let Some(value) = work.joined(e) {
            *e = value;
        }
    });
    let known = std::mem::take(&mut work.known);
    crate::dissolve::each_list(body, &mut |list| {
        for s in list {
            if let StmtKind::Let { name, ty, init: Some(init) } = &mut s.kind
                && let Some(of) = known.get(name)
            {
                *ty = of.clone();
                if let Some(value) = work.value(init) {
                    *init = value;
                }
            }
        }
    });
}

struct Work<'a> {
    next: &'a mut ExprId,
    /// The names of tasks that are values from the start, with the types of these.
    known: HashMap<String, Type>,
}

fn op<'e>(e: &'e Expr, name: &str) -> Option<&'e [Expr]> {
    match &e.kind {
        ExprKind::Op(n, args) if n == name => Some(args),
        _ => None,
    }
}

fn is_start(e: &Expr) -> bool {
    STARTS.iter().any(|n| op(e, n).is_some())
}

impl Work<'_> {
    fn make(&mut self, ty: Type, line: u32, kind: ExprKind) -> Expr {
        *self.next += 1;
        Expr { id: *self.next, ty, line, kind }
    }

    /// `supplyAsync(() -> ask()).thenApply(p -> p * 2)` as `supplyAsync(() -> ask() * 2)`. Who runs a
    /// task makes no difference.
    fn go_on(&mut self, e: &mut Expr) {
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        if name == "task.run_by" {
            args.truncate(1);
            *name = "task.run".into();
            return;
        }
        if name != THEN && name != THEN_TASK && name != WITH {
            return;
        }
        // The one that would run it.
        args.truncate(if name == WITH { 3 } else { 2 });
        if name != THEN || !is_start(&args[0]) {
            return;
        }
        let then = args.pop().expect("two operands");
        let ExprKind::Op(_, mut task) = args.remove(0).kind else { unreachable!("a start") };
        let first = task.pop().expect("what to do");
        let Type::Task(gives) = e.ty.clone() else { return };
        let ty = Type::Fn(Vec::new(), gives);
        let body = self.one_after_the_other(first, then);
        let both = self.make(ty, e.line, ExprKind::Lambda { params: Vec::new(), body, method: None });
        e.kind = ExprKind::Op("task.run".into(), vec![both]);
    }

    /// The statements of the first function, and those of the second with what the first gives.
    fn one_after_the_other(&mut self, first: Expr, then: Expr) -> Vec<Stmt> {
        let line = first.line;
        let gives = match &first.ty {
            Type::Fn(_, gives) => (**gives).clone(),
            _ => Type::Void,
        };
        let (mut body, value) = match first.kind {
            ExprKind::Lambda { params, mut body, .. } if params.is_empty() && is_straight(&body) => {
                let value = match body.last().map(|s| &s.kind) {
                    Some(StmtKind::Return(Some(_))) => match body.pop().map(|s| s.kind) {
                        Some(StmtKind::Return(e)) => e,
                        _ => None,
                    },
                    _ => None,
                };
                (body, value)
            }
            kind => {
                let f = Expr { kind, ..first };
                let call = self.make(gives.clone(), line, ExprKind::Op("call".into(), vec![f]));
                (Vec::new(), Some(call))
            }
        };
        let ExprKind::Lambda { mut params, body: rest, method } = then.kind else {
            let args = [Some(then), value].into_iter().flatten().collect();
            let call = self.make(gives, line, ExprKind::Op("call".into(), args));
            body.push(Stmt { line, kind: StmtKind::Return(Some(call)) });
            return body;
        };
        drop(method);
        match (params.pop(), value) {
            (Some(q), Some(value)) => {
                let value = match value.ty == q.ty {
                    true => value,
                    false => self.make(q.ty.clone(), line, ExprKind::Cast(Box::new(value))),
                };
                body.push(Stmt { line, kind: StmtKind::Let { name: q.name, ty: q.ty, init: Some(value) } });
            }
            (_, Some(value)) if !crate::infer::pure(&value) => {
                body.push(Stmt { line, kind: StmtKind::Expr(value) });
            }
            _ => {}
        }
        body.extend(rest);
        body
    }

    /// Starts what a statement starts and waits for in the same breath before it, so that all of it
    /// runs at once.
    fn apart(&mut self, list: &mut Vec<Stmt>) {
        let mut out = Vec::new();
        for mut s in std::mem::take(list) {
            let e = match &mut s.kind {
                StmtKind::Let { init: Some(e), .. }
                | StmtKind::Expr(e)
                | StmtKind::Return(Some(e))
                | StmtKind::If { c: e, .. } => e,
                _ => {
                    out.push(s);
                    continue;
                }
            };
            rewrite(e, &mut |e| {
                let line = e.line;
                let ExprKind::Op(name, args) = &mut e.kind else { return };
                if name != WITH {
                    return;
                }
                for task in args.iter_mut().take(2).filter(|a| is_start(a)) {
                    let ty = task.ty.clone();
                    *self.next += 1;
                    let name = format!("task#{}", *self.next);
                    let local = self.make(ty.clone(), line, ExprKind::Local(name.clone()));
                    let init = Some(std::mem::replace(task, local));
                    out.push(Stmt { line, kind: StmtKind::Let { name, ty, init } });
                }
            });
            out.push(s);
        }
        *list = out;
    }

    /// Finds the names of tasks that are values as soon as they have their names: all that is done with
    /// them is to wait for them, or to go on with what they give.
    fn named(&mut self, body: &[Stmt]) {
        let mut lets: HashMap<String, Type> = HashMap::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, ty: Type::Task(of), init: Some(e) } = &s.kind
                && [THEN, THEN_TASK, WITH, DONE].iter().any(|n| op(e, n).is_some())
                && !crate::specialize::assigns(body, name)
            {
                lets.insert(name.clone(), (**of).clone());
            }
        });
        let mut all: HashMap<&str, usize> = HashMap::new();
        let mut fine: HashSet<(&str, ExprId)> = HashSet::new();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Local(n) => *all.entry(n).or_default() += 1,
                ExprKind::Op(name, args) => {
                    let tasks = match name.as_str() {
                        JOIN | THEN | THEN_TASK => 1,
                        WITH => 2,
                        ALL => args.len(),
                        _ => 0,
                    };
                    for a in &args[..tasks] {
                        if let ExprKind::Local(n) = &a.kind {
                            fine.insert((n, a.id));
                        }
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        lets.retain(|n, of| {
            *of != Type::Void
                && all.get(n.as_str()).copied().unwrap_or(0)
                    == fine.iter().filter(|f| f.0 == n.as_str()).count()
        });
        self.known = lets;
    }

    /// What a task gives, in the place of waiting for it.
    fn joined(&mut self, e: &Expr) -> Option<Expr> {
        let [task] = op(e, JOIN)? else { return None };
        self.value(task)
    }

    /// The value of a task that is not one: `None` for one that runs beside the others.
    fn value(&mut self, task: &Expr) -> Option<Expr> {
        let Type::Task(of) = &task.ty else {
            // It was made a value before.
            return matches!(task.kind, ExprKind::Local(_)).then(|| task.clone());
        };
        let ExprKind::Op(name, args) = &task.kind else { return None };
        let given = match name.as_str() {
            DONE => return args.first().cloned(),
            THEN | THEN_TASK => &args[..1],
            WITH => &args[..2],
            _ => return None,
        };
        let f = args.last()?.clone();
        let mut call = vec![f];
        for task in given {
            let value = self.value(task).unwrap_or_else(|| self.wait(task));
            // One that gives nothing has no part in what comes then.
            if value.ty != Type::Void {
                call.push(value);
            }
        }
        if let ExprKind::Lambda { params, body, .. } = &mut call[0].kind {
            if let ([q], [_]) = (&params[..], given)
                && !crate::simplify::uses(body, &q.name)
            {
                params.clear();
            }
            if params.len() + 1 != call.len() {
                return None;
            }
        }
        let gives = if name == THEN_TASK { task.ty.clone() } else { (**of).clone() };
        let call = self.make(gives, task.line, ExprKind::Op("call".into(), call));
        Some(if name == THEN_TASK { self.wait(&call) } else { call })
    }

    fn wait(&mut self, task: &Expr) -> Expr {
        let of = match &task.ty {
            Type::Task(of) => (**of).clone(),
            ty => ty.clone(),
        };
        self.make(of, task.line, ExprKind::Op(JOIN.into(), vec![task.clone()]))
    }
}

/// Whether the statements end where the last of them does.
fn is_straight(body: &[Stmt]) -> bool {
    let m = |body: &[Stmt]| {
        let mut all = 0;
        body.iter().for_each(|s| {
            let mut found = false;
            walk_stmt(s, &mut |_| {}, &mut |s| found |= matches!(s.kind, StmtKind::Return(_)));
            all += usize::from(found);
        });
        all
    };
    match body.split_last() {
        Some((Stmt { kind: StmtKind::Return(_), .. }, before)) => m(before) == 0,
        _ => m(body) == 0,
    }
}
