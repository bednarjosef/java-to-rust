//! Work that splits itself into parts, which other threads can take over:
//!
//! ```text
//! left.fork();                             let (l, r) = rayon::join(|| left.compute(), || right.compute());
//! long r = right.compute();                l + r
//! return left.join() + r;
//! ```
//!
//! Work that is forked and joined with nothing to do in between is as good as work that is done where
//! it is joined.

use crate::ir::*;
use crate::specialize::Closed;

/// Two functions that run at once, and give a pair.
pub const TWO: &str = "fork.two";
const FORK: &str = "fork.fork";
const JOIN: &str = "fork.join";
const BOTH: &str = "fork.both";
const INVOKE: &str = "fork.invoke";
/// The method that says what the work is.
const COMPUTE: &str = "compute/0";

pub fn split(p: &mut Closed) {
    let mut next = p.exprs;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let mut found = false;
        walk(
            body,
            &mut |e| found |= matches!(&e.kind, ExprKind::Op(n, _) if n.starts_with("fork.")),
            &mut |_| {},
        );
        if !found {
            continue;
        }
        let mut work = Work { next };
        crate::dissolve::each_list(body, &mut |list| work.list(list));
        rewrite_stmts(body, &mut |e| work.alone(e));
        next = work.next;
    }
    p.exprs = next;
}

struct Work {
    next: ExprId,
}

fn op<'e>(e: &'e Expr, name: &str) -> Option<&'e [Expr]> {
    match &e.kind {
        ExprKind::Op(n, args) if n == name => Some(args),
        _ => None,
    }
}

fn local(e: &Expr) -> Option<&str> {
    if let ExprKind::Local(n) = &e.kind { Some(n) } else { None }
}

/// Whether the expression waits for the work with the name.
fn waits(e: &Expr, name: &str) -> bool {
    op(e, JOIN).is_some_and(|a| local(&a[0]) == Some(name))
}

/// The work with a name that the expression does right there, and what does it.
fn does(e: &Expr) -> Option<(&str, Option<&Expr>)> {
    match &e.kind {
        ExprKind::Op(n, args) if n == INVOKE => Some((local(&args[0])?, Some(&args[1]))),
        ExprKind::Call { method, recv: Some(recv), .. } if method == COMPUTE => Some((local(recv)?, None)),
        _ => None,
    }
}

fn count(body: &[Stmt], f: &dyn Fn(&Expr) -> bool) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(f(e)), &mut |_| {});
    n
}

/// The expression that a function gives or runs, for what it is given.
fn done(function: &Expr, of: &Expr) -> Option<Expr> {
    let ExprKind::Lambda { params, body, .. } = &function.kind else { return None };
    let ([q], [Stmt { kind: StmtKind::Return(Some(e)) | StmtKind::Expr(e), .. }]) = (&params[..], &body[..])
    else {
        return None;
    };
    let mut e = e.clone();
    rewrite(&mut e, &mut |e| {
        if local(e) == Some(&q.name) {
            *e = of.clone();
        }
    });
    Some(e)
}

impl Work {
    fn make(&mut self, ty: Type, line: u32, kind: ExprKind) -> Expr {
        self.next += 1;
        Expr { id: self.next, ty, line, kind }
    }

    /// The expression with numbers of its own.
    fn anew(&mut self, e: &Expr) -> Expr {
        let mut e = e.clone();
        rewrite(&mut e, &mut |e| {
            self.next += 1;
            e.id = self.next;
        });
        e
    }

    fn list(&mut self, list: &mut Vec<Stmt>) {
        let mut i = 0;
        while i < list.len() {
            if self.halves(list, i).is_none() {
                i += 1;
            }
        }
    }

    /// Lets two parts run at once: the one that the statement at `i` hands to others, and the one that
    /// is done before it is waited for.
    fn halves(&mut self, list: &mut Vec<Stmt>, i: usize) -> Option<()> {
        let StmtKind::Expr(e) = &list[i].kind else { return None };
        let line = list[i].line;
        if let Some([a, of_a, b, of_b]) = op(e, BOTH) {
            // One without a name is not asked for what it gives.
            let [x, y] = [a, b].map(|e| local(e).unwrap_or_default().to_string());
            let (first, second) = (done(of_a, a)?, done(of_b, b)?);
            if (first.ty == Type::Void) != (second.ty == Type::Void) {
                return None;
            }
            list.remove(i);
            self.put(list, i, line, [(x, first), (y, second)]);
            return Some(());
        }
        let [a, of_a] = op(e, FORK)? else { return None };
        let x = local(a)?.to_string();
        let first = done(of_a, a)?;
        let end = i
            + 1
            + list[i + 1..].iter().position(|s| count(std::slice::from_ref(s), &|e| waits(e, &x)) > 0)?;
        // What is done in between, or handed to others as well.
        let mut second: Option<(usize, String, Expr)> = None;
        for (k, s) in list.iter().enumerate().take(end + 1).skip(i + 1) {
            let mut found: Option<(String, Expr)> = None;
            walk_stmt(
                s,
                &mut |e| {
                    if found.is_some() {
                        return;
                    }
                    found = match does(e) {
                        Some((y, how)) if y != x => match how {
                            Some(f) => {
                                done(f, &op(e, INVOKE).expect("it does it")[0]).map(|e| (y.to_string(), e))
                            }
                            None => Some((y.to_string(), e.clone())),
                        },
                        _ => None,
                    };
                },
                &mut |_| {},
            );
            if let StmtKind::Expr(e) = &s.kind
                && let Some([b, of_b]) = op(e, FORK)
                && let (Some(y), Some(work)) = (local(b), done(of_b, b))
            {
                found = Some((y.to_string(), work));
            }
            if let Some((y, work)) = found {
                second = Some((k, y, work));
                break;
            }
            if !matches!(s.kind, StmtKind::Let { .. }) {
                return None;
            }
        }
        let (k, y, second) = second.filter(|(_, _, e)| (e.ty == Type::Void) == (first.ty == Type::Void))?;
        // It is there before the statement that has the work done.
        if count(
            &list[k..],
            &|e| matches!(&e.kind, ExprKind::Assign { target, .. } if local(target) == Some(&y)),
        ) > 0
        {
            return None;
        }
        let once = |f: &dyn Fn(&Expr) -> bool| count(&list[i..], f) <= 1;
        if !once(&|e| waits(e, &x))
            || !once(&|e| waits(e, &y))
            || !once(&|e| does(e).is_some_and(|d| d.0 == y))
        {
            return None;
        }
        if matches!(&list[k].kind, StmtKind::Expr(e) if op(e, FORK).is_some()) {
            list.remove(k);
        }
        list.remove(i);
        self.put(list, k - 1, line, [(x, first), (y, second)]);
        Some(())
    }

    /// Puts the statement there that has both done, and what they gave where they were waited for.
    fn put(&mut self, list: &mut Vec<Stmt>, at: usize, line: u32, both: [(String, Expr); 2]) {
        let nothing = both.iter().all(|(_, e)| e.ty == Type::Void);
        let types: Vec<Type> = both.iter().map(|(_, e)| e.ty.clone()).collect();
        let functions = both.each_ref().map(|(_, e)| {
            let e = self.anew(e);
            let ty = Type::Fn(Vec::new(), Box::new(e.ty.clone()));
            let kind = if e.ty == Type::Void { StmtKind::Expr(e) } else { StmtKind::Return(Some(e)) };
            let body = vec![Stmt { line, kind }];
            self.make(ty, line, ExprKind::Lambda { params: Vec::new(), body, method: None })
        });
        let pair = if nothing { Type::Void } else { Type::Tuple(types) };
        let two = self.make(pair.clone(), line, ExprKind::Op(TWO.into(), functions.into()));
        self.next += 1;
        let name = format!("both#{}", self.next);
        let gives = |e: &Expr, work: &str| waits(e, work) || does(e).is_some_and(|d| d.0 == work);
        // What each of them gave goes by the name that it gets, or by that of the work.
        let mut given = Vec::new();
        for (i, (work, e)) in both.iter().enumerate() {
            if nothing {
                let mut n = 0;
                list.retain(|s| {
                    n += 1;
                    n <= at || !matches!(&s.kind, StmtKind::Expr(e) if gives(e, work))
                });
                continue;
            }
            let named = list[at..].iter().position(
                |s| matches!(&s.kind, StmtKind::Let { init: Some(x), ty, .. } if gives(x, work) && *ty == e.ty),
            );
            let whole = self.make(pair.clone(), line, ExprKind::Local(name.clone()));
            let part = self.make(Type::I32, line, ExprKind::Int(i as i64));
            let part = self.make(e.ty.clone(), line, ExprKind::Op("tuple.get".into(), vec![whole, part]));
            if let Some(n) = named {
                let mut s = list.remove(at + n);
                if let StmtKind::Let { init, .. } = &mut s.kind {
                    *init = Some(part);
                }
                given.push(s);
                continue;
            }
            self.next += 1;
            let mark = if count(&list[at..], &|e| local(e) == Some(work)) > 1 { '#' } else { '\'' };
            let of = format!("{work}{mark}{}", self.next);
            let kind = StmtKind::Let { name: of.clone(), ty: e.ty.clone(), init: Some(part) };
            given.push(Stmt { line, kind });
            for s in &mut list[at..] {
                rewrite_stmt(s, &mut |x| {
                    if !gives(x, work) {
                        return;
                    }
                    let part = self.make(e.ty.clone(), x.line, ExprKind::Local(of.clone()));
                    *x = match x.ty == part.ty {
                        true => part,
                        false => Expr { kind: ExprKind::Cast(Box::new(part)), ..x.clone() },
                    };
                });
            }
        }
        let kind = match nothing {
            true => StmtKind::Expr(two),
            false => StmtKind::Let { name, ty: pair, init: Some(two) },
        };
        list.splice(at..at, std::iter::once(Stmt { line, kind }).chain(given));
    }

    /// What nobody does at the same time is done where it is waited for.
    fn alone(&mut self, e: &mut Expr) {
        let ExprKind::Op(name, args) = &e.kind else { return };
        let work = match name.as_str() {
            INVOKE => done(&args[1], &args[0]),
            FORK | JOIN | BOTH => None,
            _ => return,
        };
        match work {
            Some(work) => *e = self.anew(&work),
            None => {
                let what = "work for other threads that is not waited for in the same method";
                let text = self.make(Type::Str, e.line, ExprKind::Str(what.into()));
                e.kind = ExprKind::Op("todo".into(), vec![text]);
            }
        }
    }
}
