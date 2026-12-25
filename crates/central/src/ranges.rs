//! Loops over the numbers of a range, as the loops with a counter that they are. All that is known
//! of those then holds for these: that the counter is a position, or that only the elements at it
//! matter.

use crate::ir::*;
use crate::specialize::assigns;
use std::collections::HashSet;

/// Rewrites the loops of the program whose range stays the same while they run.
pub fn count(program: &mut Program) {
    let mut given: HashSet<String> = HashSet::new();
    let mut look = |inside: bool, body: &[Stmt]| {
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { obj, name, .. } = &target.kind
                    && !(inside && matches!(obj.kind, ExprKind::This))
                {
                    given.insert(name.clone());
                }
            },
            &mut |_| {},
        );
    };
    for m in program.classes.iter().flat_map(|c| &c.methods) {
        look(m.kind == MethodKind::Ctor, m.body.as_deref().unwrap_or_default());
    }
    let mut count = Count { given, names: 0 };
    for m in program.classes.iter_mut().flat_map(|c| &mut c.methods) {
        count.stmts(m.body.as_mut().unwrap_or(&mut Vec::new()));
    }
}

struct Count {
    /// The fields that get another value outside of constructors.
    given: HashSet<String>,
    names: u32,
}

impl Count {
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        self.ends(body);
        for s in body {
            let mut inner: Vec<&mut Vec<Stmt>> = Vec::new();
            match &mut s.kind {
                StmtKind::If { t, e, .. } => inner.extend([t, e]),
                StmtKind::Loop { body, .. }
                | StmtKind::Each { body, .. }
                | StmtKind::Labeled { body, .. } => inner.push(body),
                StmtKind::Block(body) => inner.push(body),
                StmtKind::Try { body, catches, last, .. } => {
                    inner.extend([body, last]);
                    inner.extend(catches.iter_mut().map(|c| &mut c.body));
                }
                _ => {}
            }
            inner.into_iter().for_each(|b| self.stmts(b));
            if let Some(kind) = self.counted(s) {
                s.kind = kind;
            }
        }
    }

    /// `let end = n + 1;` before the loop that alone asks for it, where it stays the same number.
    fn ends(&self, body: &mut Vec<Stmt>) {
        let mut i = 0;
        while i + 1 < body.len() {
            let (before, rest) = body.split_at_mut(i + 1);
            i += 1;
            let StmtKind::Let { name, init: Some(end), .. } = &before[i - 1].kind else { continue };
            let named = |body: &[Stmt]| {
                let mut n = 0;
                walk(
                    body,
                    &mut |e| n += u32::from(matches!(&e.kind, ExprKind::Local(m) if m == name)),
                    &mut |_| {},
                );
                n
            };
            if named(rest) != 1 {
                continue;
            }
            let StmtKind::Block(parts) = &mut rest[0].kind else { continue };
            let steady = crate::positions::counted(parts).is_some_and(|c| {
                matches!(&c.bound.kind, ExprKind::Local(n) if n == name)
                    && self.steady(end, c.body)
                    && crate::infer::pure(c.start)
            });
            if let Some(Stmt { kind: StmtKind::Loop { cond: Some(cond), .. }, .. }) = parts.get_mut(1)
                && let ExprKind::Binary { r, .. } = &mut cond.kind
                && steady
            {
                **r = end.clone();
                body.remove(i - 1);
            }
        }
    }

    fn counted(&mut self, s: &Stmt) -> Option<StmtKind> {
        let StmtKind::Each { label, name, ty, over, body } = &s.kind else { return None };
        let ExprKind::Op(op, args) = &over.kind else { return None };
        let line = s.line;
        let new = |ty: Type, kind: ExprKind| Expr { id: 0, ty, line, kind };
        let block = |start: Expr, end: Expr, by: i64, name: &str, body: Vec<Stmt>| {
            let ty = start.ty.clone();
            let i = || Box::new(new(ty.clone(), ExprKind::Local(name.to_string())));
            let test = if by > 0 { BinOp::Lt } else { BinOp::Gt };
            let step = ExprKind::Update {
                target: i(),
                op: if by > 0 { BinOp::Add } else { BinOp::Sub },
                value: Box::new(new(ty.clone(), ExprKind::Int(by.abs()))),
                at: ty.clone(),
                post: false,
            };
            StmtKind::Block(vec![
                Stmt {
                    line,
                    kind: StmtKind::Let { name: name.to_string(), ty: ty.clone(), init: Some(start) },
                },
                Stmt {
                    line,
                    kind: StmtKind::Loop {
                        label: label.clone(),
                        cond: Some(new(Type::Bool, ExprKind::Binary { op: test, l: i(), r: Box::new(end) })),
                        update: vec![Stmt { line, kind: StmtKind::Expr(new(ty.clone(), step)) }],
                        body,
                        after: false,
                    },
                },
            ])
        };
        match (op.as_str(), &args[..]) {
            ("stream.range", [start, end]) | ("stream.range_by", [start, end, _]) => {
                let by = match args.get(2).map(|a| &a.kind) {
                    None => 1,
                    Some(ExprKind::Int(by)) if *by != 0 => *by,
                    _ => return None,
                };
                if assigns(body, name)
                    || in_function(body, name)
                    || *ty != start.ty
                    || !self.steady(end, body)
                {
                    return None;
                }
                // The range is worked out from its start to its end.
                if !crate::infer::pure(start) && !matches!(end.kind, ExprKind::Int(_)) {
                    return None;
                }
                Some(block(start.clone(), end.clone(), by, name, body.clone()))
            }
            // `for i, x in enumerate(xs):`
            ("stream.counted", [items, first]) => {
                let ExprKind::Op(op, list) = &items.kind else { return None };
                let (list, first) = (
                    list.first().filter(|_| op == "stream")?,
                    matches!(first.kind, ExprKind::Int(_)).then_some(first)?,
                );
                let Type::Tuple(parts) = ty else { return None };
                let [number, item] = &parts[..] else { return None };
                if !matches!(list.ty, Type::List(_))
                    || !self.steady_length(list, body)
                    || in_function(body, name)
                {
                    return None;
                }
                let at = |i: i64| {
                    move |e: &Expr| {
                        matches!(&e.kind, ExprKind::Op(op, args) if op == "tuple.get"
                        && matches!(&args[0].kind, ExprKind::Local(n) if n == name)
                        && matches!(args[1].kind, ExprKind::Int(n) if n == i))
                    }
                };
                let (mut named, mut read) = (0, 0);
                walk(
                    body,
                    &mut |e| {
                        named += u32::from(matches!(&e.kind, ExprKind::Local(n) if n == name));
                        read += u32::from(at(0)(e) || at(1)(e));
                    },
                    &mut |_| {},
                );
                if named != read {
                    return None;
                }
                let position = new(number.clone(), ExprKind::Local(name.clone()));
                let counted = match first.kind {
                    ExprKind::Int(0) => position.kind.clone(),
                    _ => ExprKind::Binary {
                        op: BinOp::Add,
                        l: Box::new(position.clone()),
                        r: Box::new(first.clone()),
                    },
                };
                let element = ExprKind::Op("list.get".into(), vec![list.clone(), position]);
                let mut body = body.clone();
                rewrite_stmts(&mut body, &mut |e| {
                    if at(0)(e) {
                        e.kind = counted.clone();
                    } else if at(1)(e) {
                        (e.kind, e.ty) = (element.clone(), item.clone());
                    }
                });
                let end = new(number.clone(), ExprKind::Op("len".into(), vec![list.clone()]));
                Some(block(new(number.clone(), ExprKind::Int(0)), end, 1, name, body))
            }
            _ => None,
        }
    }

    fn steady_length(&self, list: &Expr, body: &[Stmt]) -> bool {
        let same = |x: &Expr| crate::generate::same_place(x, list);
        self.steady(list, body) && (list.ty == Type::Str || !touched(body, &same))
    }

    /// Whether `e` is worked out to the same number after each round.
    fn steady(&self, e: &Expr, body: &[Stmt]) -> bool {
        match &e.kind {
            ExprKind::Int(_) => true,
            ExprKind::Local(n) => !assigns(body, n) && !in_function(body, n),
            ExprKind::This => true,
            ExprKind::Field { obj, name, .. } => !self.given.contains(name) && self.steady(obj, body),
            ExprKind::Binary { op: BinOp::Add | BinOp::Sub | BinOp::Mul, l, r } => {
                self.steady(l, body) && self.steady(r, body)
            }
            ExprKind::Op(name, args) if matches!(name.as_str(), "len" | "array.len" | "str.len") => {
                self.steady_length(&args[0], body)
            }
            _ => false,
        }
    }
}

/// Whether something in `body` can change what the place holds: an operation on it, or anything
/// that it is given to.
fn touched(body: &[Stmt], same: &dyn Fn(&Expr) -> bool) -> bool {
    let (mut by_expr, mut by_stmt) = (false, false);
    walk(
        body,
        &mut |e| {
            by_expr |= match &e.kind {
                ExprKind::Op(name, args) => {
                    args.first().is_some_and(same) && crate::plan::resizes(name)
                        || args.iter().skip(1).any(same)
                }
                ExprKind::Call { args, recv, .. } => {
                    args.iter().any(same) || recv.as_deref().is_some_and(same)
                }
                ExprKind::New { args, .. } | ExprKind::Items(args) => args.iter().any(same),
                ExprKind::Assign { target, value } => same(value) || same(target),
                _ => false,
            }
        },
        &mut |s| {
            by_stmt |= match &s.kind {
                StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) | StmtKind::Yield(e) => {
                    same(e)
                }
                _ => false,
            }
        },
    );
    by_expr || by_stmt
}

/// Whether a function value in `body` names the local, which it then has to itself.
fn in_function(body: &[Stmt], local: &str) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(
                    body,
                    &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == local),
                    &mut |_| {},
                );
            }
        },
        &mut |_| {},
    );
    found
}
