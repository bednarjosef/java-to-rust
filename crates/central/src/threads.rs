//! Threads that a method starts and waits for, with what they work on: they become one scope, which
//! ends where the method first waits for one of them. What a thread does then borrows what is around
//! it, and what a task gives is a value like any other after the scope.
//!
//! A thread may start later than the program says, and end sooner: it can only tell if it waits for
//! others, which nothing here does yet.

use crate::ir::*;
use crate::simplify::{take, uses};
use crate::specialize::Closed;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The label of a block that is a scope of threads. What is after the last of its statements gives
/// the locals before it their values.
pub const SCOPE: &str = "scope";

/// Where the program waits for threads that give nothing.
const WAIT: &str = "task.wait";

pub fn improve(p: &mut Closed) {
    crate::thread_names::give(p);
    crate::forks::split(p);
    let ours = |e: &Expr| matches!(&e.kind, ExprKind::Op(name, _) if is_ours(name));
    let mut keys = Vec::new();
    for (k, m) in &p.methods {
        let mut found = false;
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| found |= ours(e), &mut |_| {});
        if found {
            keys.push(k.clone());
        }
    }
    for k in keys {
        let method = p.methods.get_mut(&k).expect("one of the program's");
        let mut body = method.body.take().unwrap_or_default();
        let mut work = Work { next: p.exprs };
        work.method(&mut body);
        p.exprs = work.next;
        p.methods.get_mut(&k).expect("one of the program's").body = Some(body);
    }
    if !p.methods.values().any(starts) {
        crate::guards::unmark(p);
    }
    p.methods.values_mut().filter_map(|m| m.body.as_mut()).for_each(without_locks);
}

/// Takes away the tests that there is an object to lock, where it was just made.
fn without_locks(body: &mut Vec<Stmt>) {
    fn go(body: &mut Vec<Stmt>, made: &HashSet<String>) {
        body.retain(|s| {
            let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &s.kind else { return true };
            let mut of = args.first();
            while let Some(Expr { kind: ExprKind::Op(name, args), .. }) = of
                && matches!(name.as_str(), "needed" | "non_null")
            {
                of = args.first();
            }
            name != "lock" || !matches!(of, Some(Expr { kind: ExprKind::Local(n), .. }) if made.contains(n))
        });
        for s in body {
            own_bodies(s, &mut |b| go(b, made));
            inner_bodies(s, &mut |b| go(b, made));
        }
    }
    let mut made = HashSet::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(Expr { kind: ExprKind::New { .. }, .. }), .. } = &s.kind {
            made.insert(name.clone());
        }
    });
    made.retain(|n| !crate::specialize::assigns(body, n));
    if !made.is_empty() {
        go(body, &made);
    }
}

/// Whether the method has a scope of threads.
fn starts(m: &Method) -> bool {
    let mut found = false;
    walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
        found |= matches!(&s.kind, StmtKind::Labeled { label, .. } if label == SCOPE);
    });
    found
}

fn is_ours(op: &str) -> bool {
    !op.starts_with("thread.name") && ["thread.", "task.", "pool."].iter().any(|n| op.starts_with(n))
}

struct Work {
    next: ExprId,
}

/// Whether the type is a task's, or holds tasks, of the kind that `f` finds.
fn holds(ty: &Type, f: &dyn Fn(&Type) -> bool) -> bool {
    match ty {
        Type::Task(of) => f(of),
        _ => ty.parts().iter().any(|t| holds(t, f)),
    }
}

fn is_tasks(ty: &Type) -> bool {
    holds(ty, &|_| true)
}

fn gives_nothing(ty: &Type) -> bool {
    holds(ty, &|of| *of == Type::Void)
}

/// The type with what each task gives in the place of the task.
fn given(ty: &Type) -> Type {
    match ty {
        Type::Task(of) => given(of),
        _ => ty.map(&mut given),
    }
}

fn op<'e>(e: &'e Expr, name: &str) -> Option<&'e [Expr]> {
    match &e.kind {
        ExprKind::Op(n, args) if n == name => Some(args),
        _ => None,
    }
}

/// The statement's own expression, if it is one that is only run.
fn effect(s: &Stmt) -> Option<&Expr> {
    if let StmtKind::Expr(e) = &s.kind { Some(e) } else { None }
}

fn is_wait(s: &Stmt) -> bool {
    effect(s).is_some_and(|e| op(e, WAIT).is_some())
}

/// The same place: a local, or an element of one at the same index.
fn same(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
        (ExprKind::Int(a), ExprKind::Int(b)) => a == b,
        (ExprKind::Index { array: a, index: i }, ExprKind::Index { array: b, index: j }) => {
            same(a, b) && same(i, j)
        }
        (ExprKind::Binary { op: p, l: a, r: i }, ExprKind::Binary { op: q, l: b, r: j }) => {
            p == q && same(a, b) && same(i, j)
        }
        _ => false,
    }
}

/// The local that has the element: `all[i]`, `all.get(i)`.
fn element_of(e: &Expr) -> Option<&str> {
    let of = match &e.kind {
        ExprKind::Index { array, .. } => array,
        ExprKind::Op(name, args) if name == "list.get" => &args[0],
        _ => return None,
    };
    if let ExprKind::Local(n) = &of.kind { Some(n) } else { None }
}

/// Calls `f` on each list of statements, those within others first.
fn each_list(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    for s in body.iter_mut() {
        own_bodies(s, &mut |b| each_list(b, f));
        inner_bodies(s, &mut |b| each_list(b, f));
    }
    f(body);
}

fn count(body: &[Stmt], f: &dyn Fn(&Expr) -> bool) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(f(e)), &mut |_| {});
    n
}

/// Whether others see that the statements run, or they take time.
fn is_quiet(body: &[Stmt]) -> bool {
    let mut quiet = true;
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Call { .. } => quiet = false,
            ExprKind::Op(name, _) => {
                quiet &=
                    !["out.", "err.", "fs.", "time.", "input.", "sys."].iter().any(|n| name.starts_with(n));
            }
            _ => {}
        },
        &mut |_| {},
    );
    quiet
}

impl Work {
    fn make(&mut self, ty: Type, line: u32, kind: ExprKind) -> Expr {
        self.next += 1;
        Expr { id: self.next, ty, line, kind }
    }

    fn operation(&mut self, ty: Type, line: u32, name: &str, args: Vec<Expr>) -> Expr {
        self.make(ty, line, ExprKind::Op(name.into(), args))
    }

    fn wait(&mut self, line: u32) -> Stmt {
        let e = self.operation(Type::Void, line, WAIT, Vec::new());
        Stmt { line, kind: StmtKind::Expr(e) }
    }

    fn spawn(&mut self, line: u32, function: Expr) -> Stmt {
        let e = self.operation(Type::Task(Type::Void.into()), line, "task.spawn", vec![function]);
        Stmt { line, kind: StmtKind::Expr(e) }
    }

    fn name(&mut self, base: &str) -> String {
        self.next += 1;
        format!("{}#{}", base.split('#').next().unwrap_or(base), self.next)
    }

    fn method(&mut self, body: &mut Vec<Stmt>) {
        crate::walks::loops(body);
        crate::futures::values(body, &mut self.next);
        self.pools(body);
        each_list(body, &mut |b| self.apart(b));
        each_list(body, &mut |b| self.started_here(b));
        self.started_by_name(body);
        self.started_together(body);
        self.workers(body);
        rewrite_stmts(body, &mut |e| {
            if op(e, "thread.join").is_some() {
                e.kind = ExprKind::Op(WAIT.into(), Vec::new());
            }
        });
        self.numbers_of_threads(body);
        each_list(body, &mut |b| self.without_threads(b));
        if self.scopes(body, true) {
            self.refuse(body, "threads that run on where the method that started them has ended");
        }
        self.leftovers(body);
    }

    /// A pool of threads is only who runs its tasks.
    fn pools(&mut self, body: &mut Vec<Stmt>) {
        let is_pool = |t: &Type| *t == Type::Lib("Pool".into());
        each_list(body, &mut |list| {
            let mut out = Vec::new();
            for mut s in std::mem::take(list) {
                let line = s.line;
                match &mut s.kind {
                    StmtKind::Let { ty, .. } if is_pool(ty) => continue,
                    StmtKind::Expr(e) if op(e, "pool.shutdown").is_some() => continue,
                    StmtKind::Expr(e) if matches!(&e.kind, ExprKind::Assign { target, .. } if is_pool(&target.ty)) =>
                    {
                        continue;
                    }
                    StmtKind::Expr(e) if op(e, "pool.wait").is_some() => s = self.wait(line),
                    // It has waited long enough.
                    StmtKind::If { c, t, e } => {
                        let (test, done) = match &c.kind {
                            ExprKind::Unary { op: UnOp::Not, e: test } => (&**test, e),
                            _ => (&*c, t),
                        };
                        if op(test, "pool.wait").is_some() {
                            let done = std::mem::take(done);
                            out.push(self.wait(line));
                            out.extend(done);
                            continue;
                        }
                    }
                    StmtKind::Loop { cond: Some(c), body, .. } if body.is_empty() => {
                        if matches!(&c.kind, ExprKind::Unary { op: UnOp::Not, e } if op(e, "pool.wait").is_some())
                        {
                            s = self.wait(line);
                        }
                    }
                    StmtKind::Try { resources, body, catches, last } => {
                        let before = resources.len();
                        resources.retain(|r| !is_pool(&r.ty));
                        if resources.len() < before {
                            body.push(self.wait(line));
                        }
                        if resources.is_empty() && catches.is_empty() && last.is_empty() {
                            s.kind = StmtKind::Block(std::mem::take(body));
                        }
                    }
                    _ => {}
                }
                out.push(s);
            }
            *list = out;
        });
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Op(name, args) = &mut e.kind
                && matches!(name.as_str(), "pool.submit" | "task.run")
            {
                let function = args.pop().expect("what to do");
                *name = "task.spawn".into();
                *args = vec![function];
            }
        });
        self.all_at_once(body);
    }

    /// `pool.invokeAll(tasks)`: each of the tasks runs from where the list gets it.
    fn all_at_once(&mut self, body: &mut Vec<Stmt>) {
        let mut lists = HashMap::new();
        walk(
            body,
            &mut |e| {
                if let Some([_, Expr { kind: ExprKind::Local(n), .. }]) = op(e, "pool.all") {
                    lists.insert(n.clone(), e.ty.clone());
                }
            },
            &mut |_| {},
        );
        lists.retain(|n, _| {
            let all = count(body, &|e| matches!(&e.kind, ExprKind::Local(x) if x == n));
            let known = |e: &Expr| {
                let on = |args: &[Expr], i: usize| matches!(&args[i].kind, ExprKind::Local(x) if x == n);
                op(e, "pool.all").is_some_and(|a| on(a, 1))
                    || op(e, "list.push")
                        .is_some_and(|a| on(a, 0) && matches!(a[1].kind, ExprKind::Lambda { .. }))
            };
            let mut made = false;
            walk(body, &mut |_| {}, &mut |s| {
                made |= matches!(&s.kind, StmtKind::Let { name, init: Some(e), .. }
                    if name == n && op(e, "list.new").is_some_and(<[_]>::is_empty));
            });
            made && all == count(body, &known)
                && count(body, &|e| op(e, "pool.all").is_some_and(|_| known(e))) == 1
        });
        rewrite_stmts(body, &mut |e| match &mut e.kind {
            ExprKind::Local(n) if lists.contains_key(n) => e.ty = lists[n].clone(),
            ExprKind::Op(name, args) if name == "list.push" => {
                if let ExprKind::Local(n) = &args[0].kind
                    && let Some(ty) = lists.get(n)
                {
                    let of = ty.parts().remove(0);
                    let function = take(&mut args[1]);
                    args[1] = self.operation(of, function.line, "task.spawn", vec![function]);
                }
            }
            _ => {}
        });
        each_list(body, &mut |list| {
            let mut out = Vec::new();
            for mut s in std::mem::take(list) {
                if let StmtKind::Let { name, ty, init: Some(init) } = &mut s.kind
                    && let Some(of) = lists.get(name)
                {
                    *ty = of.clone();
                    init.ty = of.clone();
                }
                let mut waits = false;
                own_exprs(&mut s, &mut |e| {
                    rewrite(e, &mut |e| {
                        if let ExprKind::Op(name, args) = &mut e.kind
                            && name == "pool.all"
                            && matches!(&args[1].kind, ExprKind::Local(n) if lists.contains_key(n))
                        {
                            *e = take(&mut args[1]);
                            waits = true;
                        }
                    });
                });
                if waits {
                    out.push(self.wait(s.line));
                }
                // The list by itself says nothing.
                if !effect(&s).is_some_and(|e| matches!(e.kind, ExprKind::Local(_))) {
                    out.push(s);
                }
            }
            *list = out;
        });
    }

    /// A thread that is an object of the program's own is made before it is one.
    fn apart(&mut self, list: &mut Vec<Stmt>) {
        let mut out = Vec::new();
        for mut s in std::mem::take(list) {
            let mut before = Vec::new();
            own_exprs(&mut s, &mut |e| {
                rewrite(e, &mut |e| {
                    let (line, ty) = (e.line, e.ty.clone());
                    let ExprKind::Op(name, args) = &mut e.kind else { return };
                    if !matches!(name.as_str(), "thread.of" | "thread.start") || args.len() != 2 {
                        return;
                    }
                    let run = args.pop().expect("two operands");
                    let mut worker = args.pop().expect("two operands");
                    if !matches!(worker.kind, ExprKind::Local(_)) && element_of(&worker).is_none() {
                        let name = self.name(&called(&worker.ty));
                        let local = self.make(worker.ty.clone(), line, ExprKind::Local(name.clone()));
                        let init = std::mem::replace(&mut worker, local);
                        let kind = StmtKind::Let { name, ty: init.ty.clone(), init: Some(init) };
                        before.push(Stmt { line, kind });
                    }
                    let start = name == "thread.start";
                    let function = self.running(&worker, run);
                    *e = if start {
                        self.operation(ty, line, "thread.start", vec![worker, function])
                    } else {
                        self.operation(ty, line, "thread.with", vec![function])
                    };
                });
            });
            out.append(&mut before);
            out.push(s);
        }
        *list = out;
    }

    /// The function that runs the object: `worker -> worker.run()` for the one that it is.
    fn running(&mut self, worker: &Expr, mut run: Expr) -> Expr {
        let ExprKind::Lambda { params, body, .. } = &mut run.kind else { return run };
        if let Some(q) = params.pop() {
            rewrite_stmts(body, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == q.name) {
                    *e = worker.clone();
                }
            });
            rewrite_stmts(body, &mut |e| {
                self.next += 1;
                e.id = self.next;
            });
        }
        if let Type::Fn(from, _) = &mut run.ty {
            from.clear();
        }
        run
    }

    /// `all[i] = new Thread(f); all[i].start();`, and `new Thread(f).start()`.
    fn started_here(&mut self, list: &mut Vec<Stmt>) {
        let mut i = 0;
        while i < list.len() {
            let line = list[i].line;
            if let StmtKind::Expr(e) = &mut list[i].kind
                && let ExprKind::Op(name, args) = &mut e.kind
                && name == "thread.start"
                && let [thread] = &mut args[..]
            {
                if let ExprKind::Op(name, of) = &mut thread.kind
                    && name == "thread.with"
                {
                    let function = of.pop().expect("what to do");
                    list[i] = self.spawn(line, function);
                } else {
                    let thread = thread.clone();
                    let made = list[..i].iter().rposition(|s| {
                        effect(s).is_some_and(|e| {
                            matches!(&e.kind, ExprKind::Assign { target, value }
                                if same(target, &thread) && op(value, "thread.with").is_some())
                        })
                    });
                    if let Some(at) = made {
                        let StmtKind::Expr(mut e) = list.remove(at).kind else {
                            unreachable!("an assignment")
                        };
                        i -= 1;
                        if let ExprKind::Assign { value, .. } = &mut e.kind
                            && let ExprKind::Op(_, of) = &mut value.kind
                        {
                            let function = of.pop().expect("what to do");
                            list[i] = self.spawn(line, function);
                        }
                    }
                }
            }
            i += 1;
        }
    }

    /// `Thread t = new Thread(f); .. t.start();`: what it does begins where it starts.
    fn started_by_name(&mut self, body: &mut Vec<Stmt>) {
        let mut made: HashMap<String, usize> = HashMap::new();
        let mut started: HashMap<String, usize> = HashMap::new();
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Op(name, args) if name == "thread.start" && args.len() == 1 => {
                    if let ExprKind::Local(n) = &args[0].kind {
                        *started.entry(n.clone()).or_default() += 1;
                    }
                }
                ExprKind::Assign { target, .. } => {
                    if let ExprKind::Local(n) = &target.kind {
                        *made.entry(n.clone()).or_default() += 1;
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, init: Some(e), .. } = &s.kind {
                *made.entry(name.clone()).or_default() += usize::from(!matches!(e.kind, ExprKind::Null));
            }
        });
        started.retain(|n, times| *times == 1 && made.get(n) == Some(&1));
        let mut functions: HashMap<String, Expr> = HashMap::new();
        each_list(body, &mut |list| {
            list.retain_mut(|s| {
                let (name, made) = match &mut s.kind {
                    StmtKind::Let { name, init: Some(e), .. } => (&*name, e),
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
                        match &target.kind {
                            ExprKind::Local(n) => (n, &mut **value),
                            _ => return true,
                        }
                    }
                    _ => return true,
                };
                let ExprKind::Op(op, args) = &mut made.kind else { return true };
                if op != "thread.with" || !started.contains_key(name) {
                    return true;
                }
                functions.insert(name.clone(), args.pop().expect("what to do"));
                false
            });
        });
        rewrite_stmts(body, &mut |e| {
            if let Some([Expr { kind: ExprKind::Local(n), .. }]) = op(e, "thread.start")
                && let Some(function) = functions.remove(n)
            {
                *e = self.operation(Type::Task(Type::Void.into()), e.line, "task.spawn", vec![function]);
            }
        });
    }

    /// Threads that a list has first and that all start then: each starts where it is made, if
    /// nobody sees the difference.
    fn started_together(&mut self, body: &mut Vec<Stmt>) {
        let mut lists: BTreeSet<String> = BTreeSet::new();
        walk(
            body,
            &mut |e| {
                if let Some([thread]) = op(e, "thread.start")
                    && let Some(list) = element_of(thread)
                {
                    lists.insert(list.to_string());
                }
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Each { name, over, body, .. } = &s.kind
                && let ExprKind::Local(list) = &over.kind
                && count(body, &|e| op(e, "thread.start").is_some_and(|a| is_local(&a[0], name))) == 1
            {
                lists.insert(list.clone());
            }
        });
        for list in lists {
            let starts = |s: &Stmt| {
                let mut found = false;
                walk_stmt(
                    s,
                    &mut |e| {
                        found |= op(e, "thread.start")
                            .is_some_and(|a| a.len() == 1 && element_of(&a[0]) == Some(&list));
                    },
                    &mut |_| {},
                );
                walk_stmt(s, &mut |_| {}, &mut |s| {
                    found |= matches!(&s.kind, StmtKind::Each { over, body, name, .. }
                            if is_local(over, &list)
                                && count(body, &|e| op(e, "thread.start").is_some_and(|a| is_local(&a[0], name))) > 0);
                });
                found
            };
            let is_made = |s: &Stmt| {
                let mut found = false;
                walk_stmt(s, &mut |e| found |= op(e, "thread.with").is_some(), &mut |_| {});
                found && uses(std::slice::from_ref(s), &list)
                    || matches!(&s.kind, StmtKind::Let { name, init: Some(e), .. }
                        if *name == list && contains(e, "thread.with"))
            };
            // Where all of them are made, and where they start.
            let Some((from, to)) = place(body, &mut |b| {
                let from = b.iter().position(is_made)?;
                let to = b.iter().rposition(starts)?;
                (from < to && is_quiet(&without_functions(&b[from..to]))).then_some((from, to))
            }) else {
                continue;
            };
            self.start_where_made(body, &list, from, to, &starts);
        }
    }

    fn start_where_made(
        &mut self,
        body: &mut Vec<Stmt>,
        list: &str,
        from: usize,
        to: usize,
        starts: &dyn Fn(&Stmt) -> bool,
    ) {
        let mut done = false;
        each_list(body, &mut |b| {
            if done || !b.get(to).is_some_and(starts) || from >= to {
                return;
            }
            done = true;
            rewrite_stmts_at(&mut b[to], &mut |e| {
                if op(e, "thread.start").is_some() {
                    e.kind = ExprKind::Op("thread.go_on".into(), Vec::new());
                }
            });
            let mut part: Vec<Stmt> = b.drain(from..to).collect();
            // Those with a name of their own before the list gets them.
            let mut named: HashMap<String, Expr> = HashMap::new();
            each_list(&mut part, &mut |b| {
                let mut out = Vec::new();
                for mut s in std::mem::take(b) {
                    let line = s.line;
                    if let StmtKind::Let {
                        name, init: Some(Expr { kind: ExprKind::Op(op, args), .. }), ..
                    } = &mut s.kind
                        && op == "thread.with"
                    {
                        named.insert(name.clone(), args.pop().expect("what to do"));
                        continue;
                    }
                    let put = match &mut s.kind {
                        StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. })
                            if op == "list.push" && is_local(&args[0], list) =>
                        {
                            args.pop()
                        }
                        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                            if element_of(target) == Some(list) =>
                        {
                            Some(take(value))
                        }
                        _ => None,
                    };
                    match put.map(|e| (e.ty.clone(), e.line, e.kind)) {
                        Some((_, _, ExprKind::Op(op, mut args))) if op == "thread.with" => {
                            let function = args.pop().expect("what to do");
                            out.push(self.spawn(line, function));
                        }
                        Some((_, _, ExprKind::Local(n))) if named.contains_key(&n) => {
                            let function = named.remove(&n).expect("looked for above");
                            out.push(self.spawn(line, function));
                        }
                        Some((ty, at, kind)) => {
                            let e = Expr { id: 0, ty, line: at, kind };
                            out.push(Stmt { line, kind: StmtKind::Expr(self.refusal(e.line, "a thread")) });
                        }
                        None => {
                            // `Thread[] all = {new Thread(f), new Thread(g)};`
                            if let StmtKind::Let { name, init: Some(init), .. } = &mut s.kind
                                && name == list
                            {
                                let items = match &mut init.kind {
                                    ExprKind::Items(items) => std::mem::take(items),
                                    ExprKind::Op(op, items)
                                        if op.starts_with("list.") && op.ends_with("of") =>
                                    {
                                        std::mem::take(items)
                                    }
                                    _ => Vec::new(),
                                };
                                for item in items {
                                    let function = match item.kind {
                                        ExprKind::Op(op, mut args) if op == "thread.with" => args.pop(),
                                        ExprKind::Local(n) => named.remove(&n),
                                        _ => None,
                                    };
                                    out.push(match function {
                                        Some(function) => self.spawn(line, function),
                                        None => {
                                            let e = self.refusal(line, "a thread");
                                            Stmt { line, kind: StmtKind::Expr(e) }
                                        }
                                    });
                                }
                            }
                            out.push(s);
                        }
                    }
                }
                *b = out;
            });
            b.splice(from..from, part);
        });
    }

    /// Threads that are objects of the program's own, which it asks for what they have found.
    fn workers(&mut self, body: &mut Vec<Stmt>) {
        // A list has them: they start once it has them all.
        each_list(body, &mut |list| {
            let mut i = 0;
            while i < list.len() {
                let mut started: Vec<(String, Type, Expr)> = Vec::new();
                let known: Vec<String> = list[..i]
                    .iter()
                    .filter_map(|s| match &s.kind {
                        StmtKind::Let { name, ty: Type::List(_) | Type::Array(_), .. } => Some(name.clone()),
                        _ => None,
                    })
                    .collect();
                own_bodies(&mut list[i], &mut |b| {
                    each_list(b, &mut |b| {
                        let mut j = 0;
                        while j < b.len() {
                            if let Some(e) = effect(&b[j])
                                && let Some([worker, run]) = op(e, "thread.start")
                                && let Some((all, whole)) = held_by(worker, b)
                                && known.contains(&all)
                            {
                                let (worker, run) = (worker.clone(), run.clone());
                                started.push((all, whole, self.function_of(&worker, run)));
                                b.remove(j);
                                continue;
                            }
                            if let Some((worker, run)) = effect(&b[j]).and_then(|e| ran_object(e, b))
                                && let Some((all, whole)) = held_by(&worker, b)
                                && known.contains(&all)
                            {
                                started.push((all, whole, self.function_of(&worker, run)));
                                b.remove(j);
                                continue;
                            }
                            j += 1;
                        }
                    });
                });
                for (all, whole, (name, ty, run)) in started.into_iter().map(|(a, w, e)| (a, w, taken(e))) {
                    let line = list[i].line;
                    let over = self.make(whole, line, ExprKind::Local(all));
                    let start = self.spawn(line, run);
                    let kind = StmtKind::Each { label: None, name, ty, over, body: vec![start] };
                    i += 1;
                    list.insert(i, Stmt { line, kind });
                }
                i += 1;
            }
        });
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Op(name, args) = &mut e.kind
                && name == "thread.start"
                && args.len() == 2
            {
                *name = "task.spawn".into();
                args.remove(0);
                e.ty = Type::Task(Type::Void.into());
            }
        });
    }

    /// The function that runs `worker` as one that takes it.
    fn function_of(&mut self, worker: &Expr, mut run: Expr) -> Expr {
        let name = self.name(&called(&worker.ty));
        if let ExprKind::Lambda { params, body, .. } = &mut run.kind {
            params.push(Param { name: name.clone(), ty: worker.ty.clone() });
            rewrite_stmts(body, &mut |e| {
                if same(e, worker) || element_of(e).is_some() && element_of(e) == element_of(worker) {
                    e.kind = ExprKind::Local(name.clone());
                }
            });
        }
        run
    }

    /// How many threads an array has is known without it.
    fn numbers_of_threads(&mut self, body: &mut Vec<Stmt>) {
        let mut asked = HashSet::new();
        walk(
            body,
            &mut |e| {
                if let Some([Expr { kind: ExprKind::Local(n), ty, .. }]) = op(e, "array.len")
                    && gives_nothing(ty)
                {
                    asked.insert(n.clone());
                }
            },
            &mut |_| {},
        );
        let mut known: HashMap<String, Expr> = HashMap::new();
        each_list(body, &mut |list| {
            let mut i = 0;
            while i < list.len() {
                let line = list[i].line;
                if let StmtKind::Let { name, init: Some(init), .. } = &mut list[i].kind
                    && asked.contains(name)
                {
                    let number = match &mut init.kind {
                        ExprKind::NewArray(dims) if dims.len() == 1 => dims.remove(0),
                        ExprKind::Items(items) => {
                            let kind = ExprKind::Int(items.len() as i64);
                            Expr { kind, ..self.make(Type::I32, line, ExprKind::Null) }
                        }
                        _ => {
                            i += 1;
                            continue;
                        }
                    };
                    let mut value = number.clone();
                    if !matches!(number.kind, ExprKind::Int(_)) {
                        let count = self.name("count");
                        value = self.make(Type::I32, line, ExprKind::Local(count.clone()));
                        let kind = StmtKind::Let { name: count, ty: Type::I32, init: Some(number) };
                        known.insert(name.clone(), value);
                        list.insert(i, Stmt { line, kind });
                        i += 2;
                        continue;
                    }
                    value.line = line;
                    known.insert(name.clone(), value);
                }
                i += 1;
            }
        });
        rewrite_stmts(body, &mut |e| {
            if let Some([Expr { kind: ExprKind::Local(n), .. }]) = op(e, "array.len")
                && let Some(number) = known.get(n)
            {
                self.next += 1;
                *e = Expr { id: self.next, ..number.clone() };
            }
        });
    }

    /// Nobody asks a thread that gives nothing for anything: only that the program waits is left.
    fn without_threads(&mut self, list: &mut Vec<Stmt>) {
        let waits = |b: &[Stmt]| b.iter().all(|s| is_wait(s) || is_go_on(s));
        let mut out: Vec<Stmt> = Vec::new();
        for mut s in std::mem::take(list) {
            let line = s.line;
            let mut wait = |b: &[Stmt]| b.iter().any(is_wait).then(|| self.wait(line));
            match &mut s.kind {
                StmtKind::Expr(e) if op(e, "thread.go_on").is_some() => continue,
                StmtKind::Let { ty, init, .. } if gives_nothing(ty) => {
                    if init.as_ref().is_none_or(|e| !contains(e, "task.spawn") && !contains(e, "thread.with"))
                    {
                        continue;
                    }
                }
                StmtKind::Expr(e) => {
                    let on = match &e.kind {
                        ExprKind::Op(name, args) if !is_ours(name) => args.first(),
                        ExprKind::Assign { target, .. } => Some(&**target),
                        _ => None,
                    };
                    if on.is_some_and(|on| gives_nothing(&on.ty)) && !contains(e, "thread.with") {
                        // `all.add(pool.submit(f))`: only the task counts.
                        let mut found = None;
                        rewrite(e, &mut |e| {
                            if op(e, "task.spawn").is_some() {
                                found = Some(take(e));
                            }
                        });
                        let Some(task) = found else { continue };
                        s.kind = StmtKind::Expr(task);
                    }
                }
                StmtKind::Each { body, .. } | StmtKind::Loop { body, .. } if waits(body) => {
                    let tasks = matches!(&s.kind, StmtKind::Each { over, .. } if is_tasks(&over.ty));
                    let (StmtKind::Each { body, .. } | StmtKind::Loop { body, .. }) = &s.kind else {
                        unreachable!("a loop")
                    };
                    if tasks || !body.is_empty() {
                        out.extend(wait(body));
                        continue;
                    }
                }
                StmtKind::Block(body) => {
                    if body.iter().any(is_wait)
                        && body.iter().all(|s| is_wait(s) || matches!(s.kind, StmtKind::Let { .. }))
                    {
                        out.extend(wait(body));
                        continue;
                    }
                }
                StmtKind::Try { resources, body, last, .. } if resources.is_empty() && waits(body) => {
                    out.extend(wait(body));
                    out.append(last);
                    continue;
                }
                _ => {}
            }
            out.push(s);
        }
        *list = out;
    }

    // ---- scopes

    /// Finds the scopes in the list. Whether threads that start in it are left to run on.
    fn scopes(&mut self, list: &mut Vec<Stmt>, whole: bool) -> bool {
        let mut open: Vec<bool> = Vec::new();
        for s in list.iter_mut() {
            let mut inner = false;
            own_bodies(s, &mut |b| inner |= self.scopes(b, false));
            open.push(inner || starts_itself(s));
        }
        let mut done = 0;
        while let Some(from) = (done..list.len()).find(|i| open[*i]) {
            let to = (from + 1..list.len()).find(|i| joins(&list[*i]));
            if joins(&list[from]) && starts_itself(&list[from]) {
                return true;
            }
            let mut to = match to {
                Some(to) => to,
                None if whole => list.len(),
                None => return true,
            };
            if to == list.len() {
                while matches!(list[to - 1].kind, StmtKind::Return(_)) && to - 1 > from {
                    to -= 1;
                }
            }
            // What only gets ready for what comes after it comes after it.
            while to - 1 > from && !starts_within(&list[to - 1]) && is_quiet(&list[to - 1..to]) {
                to -= 1;
            }
            let Some(end) = self.scope(list, from, to) else { return true };
            open = vec![false; end];
            for s in &list[end..] {
                let mut found = starts_itself(s);
                stmt_parts(s, &mut |part| {
                    if let Part::Stmt(s) = part {
                        found |= starts_within(s);
                    }
                });
                open.push(found);
            }
            done = end;
        }
        false
    }

    /// Makes one scope of a part of the list, and gives the place after it.
    fn scope(&mut self, list: &mut Vec<Stmt>, mut from: usize, mut to: usize) -> Option<usize> {
        let line = list[from].line;
        if list[from..to].iter().any(leaves) {
            return None;
        }
        // What the tasks are kept in is made in it.
        let mut kept = HashSet::new();
        walk(
            &list[from..to],
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind
                    && is_tasks(&e.ty)
                {
                    kept.insert(n.clone());
                }
            },
            &mut |_| {},
        );
        for name in kept {
            let is_let = |s: &Stmt| matches!(&s.kind, StmtKind::Let { name: n, .. } if *n == name);
            let mut here = false;
            walk(&list[from..to], &mut |_| {}, &mut |s| {
                here |= is_let(s) || matches!(&s.kind, StmtKind::Each { name: n, .. } if *n == name);
            });
            if here {
                continue;
            }
            let at = list[..from].iter().position(is_let)?;
            if list[at + 1..from].iter().any(|s| uses(std::slice::from_ref(s), &name)) {
                return None;
            }
            let s = list.remove(at);
            from -= 1;
            list.insert(from, s);
        }
        // What the threads work on, and what takes no time, is there before them.
        let mut last = from;
        for i in from..to {
            if let StmtKind::Let { name, ty, init } = &list[i].kind
                && !is_tasks(ty)
                && uses(&list[to..], name)
                && (init.is_none()
                    || is_quiet(std::slice::from_ref(&list[i]))
                    || list[from..to].iter().any(|s| starts_within(s) && uses(std::slice::from_ref(s), name)))
            {
                last = i + 1;
            }
        }
        let mut threads = Vec::new();
        let mut left = last - from;
        while left > 0 {
            left -= 1;
            let s = list.remove(from);
            let kept = matches!(&s.kind, StmtKind::Let { ty, .. } if is_tasks(ty));
            if starts_within(&s) || kept {
                threads.push(s);
            } else {
                // What it asks a thread's list for would come too soon.
                let mut asks = false;
                walk_stmt(&s, &mut |e| asks |= is_tasks(&e.ty), &mut |_| {});
                if asks {
                    return None;
                }
                list.insert(from, s);
                from += 1;
            }
        }
        let moved = threads.len();
        list.splice(from..from, threads);
        debug_assert!(from + moved <= to);
        let mut inside: Vec<Stmt> = list.drain(from..to).collect();
        to = from;
        // What the scope gives.
        let mut before = Vec::new();
        let mut last = Vec::new();
        let mut outside = HashSet::new();
        for s in &mut inside {
            let StmtKind::Let { name, ty, .. } = &mut s.kind else { continue };
            if !uses(&list[to..], name) {
                continue;
            }
            let out = name.clone();
            let inner = self.name(name);
            let held = self.make(ty.clone(), line, ExprKind::Local(inner.clone()));
            let gives = given(ty);
            let value = match ty {
                _ if !is_tasks(ty) => held,
                Type::Task(_) => self.operation(gives.clone(), line, "task.join", vec![held]),
                Type::List(of) | Type::Array(of) if matches!(**of, Type::Task(_)) => {
                    self.operation(gives.clone(), line, "task.join_all", vec![held])
                }
                _ => return None,
            };
            outside.insert(out.clone());
            before.push(Stmt {
                line,
                kind: StmtKind::Let { name: out.clone(), ty: gives.clone(), init: None },
            });
            let target = self.make(gives.clone(), line, ExprKind::Local(out));
            let assign =
                self.make(gives, line, ExprKind::Assign { target: target.into(), value: value.into() });
            last.push((inner.clone(), Stmt { line, kind: StmtKind::Expr(assign) }));
            *name = inner;
        }
        let names: HashMap<String, String> = last
            .iter()
            .zip(&before)
            .filter_map(|((inner, _), s)| match &s.kind {
                StmtKind::Let { name, .. } => Some((name.clone(), inner.clone())),
                _ => None,
            })
            .collect();
        rewrite_stmts(&mut inside, &mut |e| {
            if let ExprKind::Local(n) = &mut e.kind
                && let Some(inner) = names.get(n)
            {
                *n = inner.clone();
            }
        });
        inside.extend(last.into_iter().map(|(_, s)| s));
        let kind = StmtKind::Labeled { label: SCOPE.into(), body: inside };
        let count = before.len() + 1;
        list.splice(from..from, before.into_iter().chain([Stmt { line, kind }]));
        settled(&mut list[from + count..], &mut outside);
        Some(from + count)
    }

    // ---- what is left

    fn refusal(&mut self, line: u32, what: &str) -> Expr {
        let text = self.make(Type::Str, line, ExprKind::Str(what.into()));
        self.operation(Type::Void, line, "todo", vec![text])
    }

    fn refuse(&mut self, body: &mut Vec<Stmt>, what: &str) {
        let mut found = false;
        rewrite_stmts(body, &mut |e| {
            if op(e, "task.spawn").is_some() && !found {
                found = true;
                let text = self.make(Type::Str, e.line, ExprKind::Str(what.into()));
                e.kind = ExprKind::Op("todo".into(), vec![text]);
            }
        });
    }

    fn leftovers(&mut self, body: &mut Vec<Stmt>) {
        each_list(body, &mut |b| b.retain(|s| !is_wait(s) && !is_go_on(s)));
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Op(name, _) = &e.kind else { return };
            let what = match name.as_str() {
                WAIT => return e.kind = ExprKind::Bool(true),
                "thread.go_on" | "task.spawn" | "task.join" | "task.join_all" => return,
                "thread.start" => "the start of a thread that was made elsewhere",
                "thread.with" | "thread.of" => "a thread that is kept",
                "task.then" | "task.then_task" | "task.with" | "task.done" | "task.all_of" => {
                    "what is to be done when a task has ended"
                }
                name if is_ours(name) => "a pool of threads that is kept",
                _ => return,
            };
            let text = self.make(Type::Str, e.line, ExprKind::Str(what.into()));
            e.kind = ExprKind::Op("todo".into(), vec![text]);
        });
    }
}

fn is_go_on(s: &Stmt) -> bool {
    effect(s).is_some_and(|e| op(e, "thread.go_on").is_some())
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

fn contains(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= op(e, name).is_some(), &mut |_| {});
    found
}

fn rewrite_stmts_at(s: &mut Stmt, f: &mut dyn FnMut(&mut Expr)) {
    rewrite_stmt(s, f);
}

/// What `find` finds in the first list of statements in which it finds something.
fn place<T>(body: &[Stmt], find: &mut dyn FnMut(&[Stmt]) -> Option<T>) -> Option<T> {
    if let Some(found) = find(body) {
        return Some(found);
    }
    body.iter().find_map(|s| {
        let mut s = s.clone();
        let mut found = None;
        own_bodies(&mut s, &mut |b| {
            if found.is_none() {
                found = place(b, find);
            }
        });
        found
    })
}

/// The statements without what the functions in them do.
fn without_functions(body: &[Stmt]) -> Vec<Stmt> {
    let mut body = body.to_vec();
    rewrite_stmts(&mut body, &mut |e| {
        if let ExprKind::Lambda { body, .. } = &mut e.kind {
            body.clear();
        }
    });
    body
}

/// What an object of the type is called where it has no name of its own.
fn called(ty: &Type) -> String {
    let Type::Class(class, _) = ty else { return "worker".into() };
    let short = class.rsplit(['.', '$']).next().unwrap_or(class);
    let mut letters = short.chars();
    match letters.next() {
        Some(c) if c.is_alphabetic() && letters.as_str().chars().all(char::is_alphanumeric) => {
            c.to_lowercase().chain(letters).collect()
        }
        _ => "worker".into(),
    }
}

/// The object that the thread which starts is made for, and what it runs: that is the only thing it
/// has of `here`.
fn ran_object(e: &Expr, here: &[Stmt]) -> Option<(Expr, Expr)> {
    let [run] = op(e, "task.spawn")? else { return None };
    let ExprKind::Lambda { body, .. } = &run.kind else { return None };
    let own = here.iter().filter_map(|s| match &s.kind {
        StmtKind::Let { name, ty, .. } if uses(body, name) => Some((name, ty)),
        _ => None,
    });
    let own: Vec<_> = own.collect();
    let [(name, ty @ Type::Class(..))] = own[..] else { return None };
    let worker = Expr { id: 0, ty: ty.clone(), line: e.line, kind: ExprKind::Local(name.clone()) };
    Some((worker, run.clone()))
}

/// The list that has the object which starts: an element of it, or one that it gets here.
fn held_by(worker: &Expr, here: &[Stmt]) -> Option<(String, Type)> {
    let list =
        |e: &Expr| if let ExprKind::Local(n) = &e.kind { Some((n.clone(), e.ty.clone())) } else { None };
    match &worker.kind {
        ExprKind::Index { array, .. } => list(array),
        ExprKind::Op(name, args) if name == "list.get" => list(&args[0]),
        ExprKind::Local(n) => here.iter().filter_map(effect).find_map(|e| match &e.kind {
            ExprKind::Op(name, args) if name == "list.push" && is_local(&args[1], n) => list(&args[0]),
            ExprKind::Assign { target, value } if is_local(value, n) => match &target.kind {
                ExprKind::Index { array, .. } => list(array),
                _ => None,
            },
            _ => None,
        }),
        _ => None,
    }
}

/// A function that takes one object: the object's name and type, and the function that runs it.
fn taken(mut run: Expr) -> (String, Type, Expr) {
    let mut q = None;
    if let ExprKind::Lambda { params, .. } = &mut run.kind {
        q = params.pop();
    }
    let q = q.expect("a function of one object");
    (q.name, q.ty, run)
}

/// Whether the statement itself starts a thread.
fn starts_itself(s: &Stmt) -> bool {
    let mut found = false;
    stmt_parts(s, &mut |part| {
        if let Part::Expr(e) = part {
            found |= contains(e, "task.spawn");
        }
    });
    found
}

/// Whether the statement or one in it starts a thread that has no scope yet.
fn starts_within(s: &Stmt) -> bool {
    if matches!(&s.kind, StmtKind::Labeled { label, .. } if label == SCOPE) {
        return false;
    }
    let mut found = starts_itself(s);
    stmt_parts(s, &mut |part| {
        if let Part::Stmt(s) = part {
            found |= starts_within(s);
        }
    });
    found
}

/// Whether the statement waits for a thread.
fn joins(s: &Stmt) -> bool {
    if matches!(&s.kind, StmtKind::Labeled { label, .. } if label == SCOPE) {
        return false;
    }
    let mut found = false;
    stmt_parts(s, &mut |part| match part {
        Part::Expr(e) => {
            walk_expr(
                e,
                &mut |e| found |= op(e, WAIT).is_some() || op(e, "task.join").is_some(),
                &mut |_| {},
            );
        }
        Part::Stmt(s) => found |= joins(s),
    });
    found
}

/// Whether the statement can leave the list that it is in.
fn leaves(s: &Stmt) -> bool {
    fn go(s: &Stmt, inside: bool) -> bool {
        match &s.kind {
            StmtKind::Return(_) | StmtKind::Yield(_) => true,
            StmtKind::Break(None) | StmtKind::Continue(None) => !inside,
            StmtKind::Break(Some(_)) | StmtKind::Continue(Some(_)) => true,
            _ => {
                let inside = inside || matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
                let mut found = false;
                stmt_parts(s, &mut |part| {
                    if let Part::Stmt(s) = part {
                        found |= go(s, inside);
                    }
                });
                found
            }
        }
    }
    go(s, false)
}

/// After the scope, the tasks are what they gave.
fn settled(rest: &mut [Stmt], done: &mut HashSet<String>) {
    for s in rest {
        settled_in(s, done);
    }
}

fn settled_in(s: &mut Stmt, done: &mut HashSet<String>) {
    let mut there = |e: &mut Expr| {
        rewrite(e, &mut |e| {
            if !is_tasks(&e.ty) {
                if let ExprKind::Op(name, args) = &mut e.kind
                    && name == "task.join"
                    && !is_tasks(&args[0].ty)
                {
                    *e = take(&mut args[0]);
                }
                return;
            }
            let known = match &e.kind {
                ExprKind::Local(n) => done.contains(n),
                ExprKind::Op(name, _) if is_ours(name) => false,
                _ => {
                    let mut all = true;
                    children(e, &mut |e| all &= !is_tasks(&e.ty), &mut |_| {});
                    let mut some = false;
                    let is_done = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if done.contains(n));
                    walk_expr(e, &mut |e| some |= is_done(e), &mut |_| {});
                    all && some
                }
            };
            if known {
                e.ty = given(&e.ty);
            }
        });
    };
    match &mut s.kind {
        StmtKind::Let { name, ty, init: Some(e) } => {
            there(e);
            if is_tasks(ty) && !is_tasks(&e.ty) {
                *ty = given(ty);
                done.insert(name.clone());
            }
        }
        StmtKind::Each { name, ty, over, body, .. } => {
            there(over);
            if is_tasks(ty) && !is_tasks(&over.ty) {
                *ty = given(ty);
                done.insert(name.clone());
            }
            settled(body, done);
        }
        _ => {
            own_exprs(s, &mut there);
            own_bodies(s, &mut |b| settled(b, done));
        }
    }
}
