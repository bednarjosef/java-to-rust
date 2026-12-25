//! `T[] a = new T[n]; for (int i = 0; i < n; i++) a[i] = ..;` makes an array whose elements are
//! never seen missing. Written as an empty array that the loop pushes to, it says so: nothing has
//! to hold a `None` that no one ever finds.

use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, assigns};

/// Rewrites the arrays that a loop right after them fills, in the body of a method.
pub fn fill(p: &Closed, constructor: bool, body: &mut Vec<Stmt>) {
    let mut rows = 0;
    Fill { p, constructor, rows: &mut rows }.stmts(body);
}

struct Fill<'a> {
    p: &'a Closed,
    constructor: bool,
    rows: &'a mut usize,
}

impl Fill<'_> {
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        for i in 0..body.len() {
            let (before, after) = body.split_at_mut(i + 1);
            let made = match &before[i].kind {
                StmtKind::Let { name, init: Some(e), .. } => Some((
                    Expr { id: 0, ty: e.ty.clone(), line: e.line, kind: ExprKind::Local(name.clone()) },
                    e,
                )),
                StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                    if self.constructor
                        && matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This)) =>
                {
                    Some(((**target).clone(), &**value))
                }
                _ => None,
            };
            if let Some((place, new)) = made
                && let ExprKind::NewArray(dims) = &new.kind
                && let Some(next) = after.first_mut()
                && let Some(filled) = self.filled(&place, &new.ty, dims, next)
            {
                let empty = empty(new, &dims[0]);
                *next = filled;
                match &mut before[i].kind {
                    StmtKind::Let { init, .. } => *init = Some(empty),
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => **value = empty,
                    _ => unreachable!("matched above"),
                }
            }
        }
        for s in body {
            // What catches a failure in a constructor could find the array half filled.
            let whole = self.constructor;
            self.constructor &= !matches!(s.kind, StmtKind::Try { .. });
            for inside in bodies_mut(s) {
                self.stmts(inside);
            }
            self.constructor = whole;
        }
    }

    /// The loop that pushes the elements, for one that gives each of them its value in turn.
    fn filled(&mut self, place: &Expr, ty: &Type, dims: &[Expr], next: &Stmt) -> Option<Stmt> {
        let Type::Array(element) = ty else { return None };
        if self.weightless(element) || !dims.iter().all(steady) {
            return None;
        }
        let StmtKind::Block(block) = &next.kind else { return None };
        let [
            Stmt { kind: StmtKind::Let { name: i, init: Some(from), .. }, .. },
            Stmt { kind: StmtKind::Loop { label, cond: Some(cond), update, body, after: false }, .. },
        ] = &block[..]
        else {
            return None;
        };
        let ExprKind::Binary { op: test @ (BinOp::Lt | BinOp::Le), l, r } = &cond.kind else { return None };
        let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
        let ExprKind::Update { target, op: BinOp::Add, value: by, .. } = &step.kind else { return None };
        let is_i = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == i);
        // Numbers have a value before the loop, which is no trouble. What the loop does with them has
        // to be plain enough for a chain: `(0..n).map(|i| i * i).collect()`.
        if element.is_prim() {
            let [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }), .. }] =
                &body[..]
            else {
                return None;
            };
            if !calm(value) || matches!(dims[0].kind, ExprKind::Int(_)) || pure(value) && !uses(value, i) {
                return None;
            }
        } else if !dims.iter().all(plain) {
            return None;
        }
        // `i <= n` goes through `n + 1` of them.
        let more = |size: &Expr| {
            matches!(&size.kind, ExprKind::Binary { op: BinOp::Add, l, r: one }
                if matches!(one.kind, ExprKind::Int(1)) && same_size(r, l))
        };
        let whole = if *test == BinOp::Le { more(&dims[0]) } else { same_size(r, &dims[0]) }
            || *test == BinOp::Lt
                && matches!(&r.kind, ExprKind::Op(op, args) if matches!(op.as_str(), "len" | "array.len") && same(&args[0], place));
        let mut leaves = false;
        walk(body, &mut |_| {}, &mut |s| {
            leaves |= matches!(
                s.kind,
                StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Throw(_)
            )
        });
        if !whole
            || !matches!(from.kind, ExprKind::Int(0))
            || !matches!(by.kind, ExprKind::Int(1))
            || !is_i(l)
            || !is_i(target)
            || leaves
            || assigns(body, i)
            || dims.iter().any(|d| matches!(&d.kind, ExprKind::Local(n) if assigns(body, n)))
        {
            return None;
        }
        let element_at = |e: &Expr| matches!(&e.kind, ExprKind::Index { array, index } if same(array, place) && is_i(index));
        let (last, first) = body.split_last()?;
        let mut out: Vec<Stmt> = first.to_vec();
        let value = match &last.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if element_at(target) => {
                if dims.len() > 1 || self.sees(value, place) {
                    return None;
                }
                (**value).clone()
            }
            // The elements are arrays that a loop fills in turn.
            StmtKind::Block(_) => {
                let row = Expr {
                    id: 0,
                    ty: (**element).clone(),
                    line: last.line,
                    kind: ExprKind::Index { array: Box::new(place.clone()), index: Box::new((**l).clone()) },
                };
                let made;
                let inner = match first.last().map(|s| &s.kind) {
                    Some(StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }))
                        if dims.len() == 1 && element_at(target) =>
                    {
                        let ExprKind::NewArray(d) = &value.kind else { return None };
                        out.pop();
                        made = d.clone();
                        &made[..]
                    }
                    _ if dims.len() > 1 => &dims[1..],
                    _ => return None,
                };
                let next = self.filled(&row, element, inner, last)?;
                *self.rows += 1;
                let name = format!("row#fill{}", self.rows);
                let local = Expr { id: 0, kind: ExprKind::Local(name.clone()), ..row.clone() };
                let mut next = vec![next];
                rewrite_stmts(&mut next, &mut |e| {
                    if same(e, &row) {
                        *e = local.clone();
                    }
                });
                let new = Expr { kind: ExprKind::Null, ..row.clone() };
                out.push(Stmt {
                    line: last.line,
                    kind: StmtKind::Let { name, ty: (**element).clone(), init: Some(empty(&new, &inner[0])) },
                });
                out.append(&mut next);
                local
            }
            _ => return None,
        };
        // Nothing else may look at the array while it grows.
        if out.iter().any(|s| {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= self.sees_itself(e, place), &mut |_| {});
            found
        }) {
            return None;
        }
        out.push(Stmt {
            line: last.line,
            kind: StmtKind::Expr(Expr {
                id: 0,
                ty: Type::Void,
                line: last.line,
                kind: ExprKind::Op("array.push".into(), vec![place.clone(), value]),
            }),
        });
        let count = match test {
            BinOp::Le => cond.clone(),
            _ => Expr {
                kind: ExprKind::Binary { op: BinOp::Lt, l: l.clone(), r: Box::new(dims[0].clone()) },
                ..cond.clone()
            },
        };
        let mut block = block.clone();
        block[1].kind = StmtKind::Loop {
            label: label.clone(),
            cond: Some(count),
            update: update.clone(),
            body: out,
            after: false,
        };
        Some(Stmt { line: next.line, kind: StmtKind::Block(block) })
    }

    /// Whether objects of the type take no room: room for a negative number of them is no failure.
    fn weightless(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c, _) if self.p.classes.get(c).is_none_or(|c| c.fields.is_empty()))
    }

    fn sees(&self, e: &Expr, place: &Expr) -> bool {
        let mut found = false;
        walk_expr(e, &mut |e| found |= self.sees_itself(e, place), &mut |_| {});
        found
    }

    /// Whether `e` can look at the array: it names it, or gives away the object that has it.
    fn sees_itself(&self, e: &Expr, place: &Expr) -> bool {
        let root = {
            let mut at = place;
            while let ExprKind::Index { array, .. } = &at.kind {
                at = array;
            }
            at
        };
        match (&root.kind, &e.kind) {
            (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
            (ExprKind::Field { name: a, .. }, ExprKind::Field { name: b, .. }) => a == b,
            (ExprKind::Field { .. }, ExprKind::Call { recv, args, .. }) => {
                recv.iter().map(|r| &**r).chain(args).any(|a| matches!(a.kind, ExprKind::This))
            }
            (ExprKind::Field { .. }, ExprKind::New { args, .. } | ExprKind::Op(_, args)) => {
                args.iter().any(|a| matches!(a.kind, ExprKind::This))
            }
            (ExprKind::Field { .. }, ExprKind::Lambda { .. }) => true,
            (ExprKind::Field { .. }, ExprKind::Assign { value, .. }) => {
                matches!(value.kind, ExprKind::This)
            }
            _ => false,
        }
    }
}

fn empty(new: &Expr, size: &Expr) -> Expr {
    Expr { id: 0, kind: ExprKind::Op("array.empty".into(), vec![size.clone()]), ..new.clone() }
}

/// A size that is the same each time it is worked out, as long as no local in it changes.
fn plain(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Int(_) | ExprKind::Local(_))
}

/// Whether working it out gives nothing a new value.
fn calm(e: &Expr) -> bool {
    let mut calm = true;
    walk_expr(
        e,
        &mut |e| {
            calm &=
                !matches!(e.kind, ExprKind::Assign { .. } | ExprKind::Update { .. } | ExprKind::Match { .. })
        },
        &mut |_| {},
    );
    calm
}

/// The same for a loop that changes nothing but the array.
fn steady(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Binary { op: BinOp::Add | BinOp::Sub | BinOp::Mul, l, r } => steady(l) && steady(r),
        ExprKind::Op(op, args) if is_length(op) => pure(&args[0]),
        ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::This),
        _ => plain(e),
    }
}

fn is_length(op: &str) -> bool {
    matches!(op, "len" | "array.len" | "str.len")
}

pub fn same_size(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Op(x, a), ExprKind::Op(y, b)) => x == y && is_length(x) && same(&a[0], &b[0]),
        (ExprKind::Binary { op: o, l: a, r: b }, ExprKind::Binary { op: p, l: c, r: d }) => {
            o == p && same_size(a, c) && same_size(b, d)
        }
        _ => same(a, b),
    }
}

fn uses(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

pub fn same(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Local(x), ExprKind::Local(y)) => x == y,
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Int(x), ExprKind::Int(y)) => x == y,
        (ExprKind::Static { class: c, name: m }, ExprKind::Static { class: d, name: n }) => c == d && m == n,
        (ExprKind::Field { obj: x, name: m, class: c }, ExprKind::Field { obj: y, name: n, class: d }) => {
            m == n && c == d && same(x, y)
        }
        (ExprKind::Index { array: x, index: i }, ExprKind::Index { array: y, index: j }) => {
            same(x, y) && same(i, j)
        }
        (ExprKind::Binary { op: o, l: a, r: b }, ExprKind::Binary { op: p, l: c, r: d }) => {
            o == p && same(a, c) && same(b, d)
        }
        _ => false,
    }
}
