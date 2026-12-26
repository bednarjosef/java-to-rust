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
                && let Some(at) = after.iter().position(|s| self.names(s, &place))
                && dims.iter().all(|d| stays(d, &after[..at]))
                && !after[..at].iter().any(leaves)
                && let Some(filled) = self.filled(&place, &new.ty, dims, &after[at])
            {
                let next = &mut after[at];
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
            start,
            Stmt { kind: StmtKind::Loop { label, cond: Some(cond), update, body, after: false }, .. },
        ] = &block[..]
        else {
            return None;
        };
        let (i, from) = match &start.kind {
            StmtKind::Let { name: i, init: Some(from), .. } => (i, from),
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => match &target.kind {
                ExprKind::Local(i) => (i, &**value),
                _ => return None,
            },
            _ => return None,
        };
        let ExprKind::Binary { op: test @ (BinOp::Lt | BinOp::Le), l, r } = &cond.kind else { return None };
        let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
        let ExprKind::Update { target, op: BinOp::Add, value: by, .. } = &step.kind else { return None };
        let is_i = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == i);
        // Numbers have a value before the loop, which is no trouble. What the loop does with them has
        // to be plain enough for a chain: `(0..n).map(|i| i * i).collect()`.
        if element.is_prim() {
            let (last, named) = body.split_last()?;
            let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &last.kind else {
                return None;
            };
            let named = named.iter().map(|s| match &s.kind {
                StmtKind::Let { init: Some(init), .. } => Some(init),
                _ => None,
            });
            let named = named.collect::<Option<Vec<_>>>()?;
            // An array of a size that is known is one of Rust's, unless its values are known, too.
            let known = matches!(dims[0].kind, ExprKind::Int(_));
            if !calm(value)
                || !named.iter().all(|init| calm(init))
                || known && !matches!(place.kind, ExprKind::Local(_))
                || named.is_empty() && pure(value) && !uses(value, i)
            {
                return None;
            }
        } else if !dims.iter().all(|d| stays(d, body)) {
            return None;
        }
        // `i <= n` goes through `n + 1` of them.
        let more = |size: &Expr| {
            matches!(&size.kind, ExprKind::Binary { op: BinOp::Add, l, r: one }
                if matches!(one.kind, ExprKind::Int(1)) && same_size(r, l))
                || matches!((&size.kind, &r.kind), (ExprKind::Int(n), ExprKind::Int(last)) if *n == last + 1)
        };
        let whole = if *test == BinOp::Le { more(&dims[0]) } else { same_size(r, &dims[0]) }
            || *test == BinOp::Lt
                && matches!(&r.kind, ExprKind::Op(op, args) if matches!(op.as_str(), "len" | "array.len") && same(&args[0], place));
        let local = matches!(place.kind, ExprKind::Local(_));
        if !whole
            || !matches!(from.kind, ExprKind::Int(0))
            || !matches!(by.kind, ExprKind::Int(1))
            || !is_i(l)
            || !is_i(target)
            || skips(body, local, false)
            || assigns(body, i)
            || !dims.iter().all(|d| stays(d, body))
        {
            return None;
        }
        let element_at = |e: &Expr| matches!(&e.kind, ExprKind::Index { array, index } if same(array, place) && is_i(index));
        let (last, first) = body.split_last()?;
        let mut out: Vec<Stmt> = first.to_vec();
        let mut rows = || match &last.kind {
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
                // Nothing else may look at the array while it grows.
                let kept = !out.iter().any(|s| self.names(s, place));
                kept.then(|| out.push(push(last.line, place, local)))
            }
            _ => None,
        };
        if rows().is_none() {
            if dims.len() > 1 {
                return None;
            }
            out = self.pushed(body, place, element, &element_at)?;
        }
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

    /// The body of the loop that gives each element its value by pushing it, if every way through it
    /// gives the element one, once, and nothing in it looks at the rest of the array.
    fn pushed(
        &mut self,
        body: &[Stmt],
        place: &Expr,
        element: &Type,
        element_at: &dyn Fn(&Expr) -> bool,
    ) -> Option<Vec<Stmt>> {
        let at = body.iter().position(|s| self.names(s, place))?;
        let (before, rest) = body.split_at(at);
        let (s, after) = rest.split_first()?;
        let seen = after.iter().any(|s| self.names(s, place));
        let mut out = before.to_vec();
        match &s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if element_at(target) => {
                if self.sees(value, place) {
                    return None;
                }
                if !seen {
                    out.push(push(s.line, place, (**value).clone()));
                    out.extend_from_slice(after);
                    return Some(out);
                }
                // What comes after works with the element before it is in the array.
                *self.rows += 1;
                let name = format!("{}#fill{}", element_name(place, element), self.rows);
                let local =
                    Expr { id: 0, ty: element.clone(), line: s.line, kind: ExprKind::Local(name.clone()) };
                let mut after = after.to_vec();
                rewrite_stmts(&mut after, &mut |e| {
                    if element_at(e) {
                        (e.kind, e.ty) = (local.kind.clone(), local.ty.clone());
                    }
                });
                if after.iter().any(|s| self.names(s, place)) || assigns(&after, &name) {
                    return None;
                }
                let kind = StmtKind::Let { name, ty: element.clone(), init: Some((**value).clone()) };
                out.push(Stmt { line: s.line, kind });
                out.append(&mut after);
                out.push(push(s.line, place, local));
            }
            StmtKind::If { c, t, e } if !seen && !self.sees(c, place) => {
                let t = self.pushed(t, place, element, element_at)?;
                let e = self.pushed(e, place, element, element_at)?;
                out.push(Stmt { line: s.line, kind: StmtKind::If { c: c.clone(), t, e } });
                out.extend_from_slice(after);
            }
            _ => return None,
        }
        Some(out)
    }

    /// Whether anything in the statement can look at the array.
    fn names(&self, s: &Stmt, place: &Expr) -> bool {
        let mut found = false;
        walk_stmt(s, &mut |e| found |= self.sees_itself(e, place), &mut |_| {});
        found
    }

    /// Whether objects of the type take no room: room for a negative number of them is no failure.
    fn weightless(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c, _)
            if self.p.classes.get(c).is_none_or(|c| c.fields.is_empty() && c.constants.len() < 2))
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

fn push(line: u32, place: &Expr, value: Expr) -> Stmt {
    let kind = ExprKind::Op("array.push".into(), vec![place.clone(), value]);
    Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: Type::Void, line, kind }) }
}

/// What a person calls one of the elements of an array.
fn element_name(array: &Expr, element: &Type) -> String {
    let name = match &array.kind {
        ExprKind::Local(n) | ExprKind::Field { name: n, .. } => n.split('#').next().unwrap_or(n),
        _ => "",
    };
    if matches!(element, Type::Array(_) | Type::List(_)) {
        return "row".to_string();
    }
    crate::unions::one_of(name).unwrap_or_else(|| "item".to_string())
}

/// Whether the loop with this body can end early or leave out what comes last in the body, other
/// than by leaving the method where `may_leave` says so. `inside`: a loop of its own is around it.
pub fn skips(body: &[Stmt], may_leave: bool, inside: bool) -> bool {
    body.iter().any(|s| match &s.kind {
        StmtKind::Return(_) => !may_leave,
        StmtKind::Break(None) | StmtKind::Continue(None) => !inside,
        StmtKind::Break(Some(_)) | StmtKind::Continue(Some(_)) | StmtKind::Labeled { .. } => true,
        StmtKind::If { t, e, .. } => skips(t, may_leave, inside) || skips(e, may_leave, inside),
        StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => skips(body, may_leave, true),
        StmtKind::Block(b) => skips(b, may_leave, inside),
        // What catches a failure goes on without what should have come after it.
        StmtKind::Try { .. } => true,
        _ => false,
    })
}

/// Whether the statement can go somewhere else than to the next one.
fn leaves(s: &Stmt) -> bool {
    skips(std::slice::from_ref(s), true, false)
}

/// Whether working out a size gives the same before the statements as after them.
pub fn stays(size: &Expr, body: &[Stmt]) -> bool {
    let changed = |found: &mut dyn FnMut(&Expr) -> bool| {
        let mut any = false;
        walk(body, &mut |e| any |= found(e), &mut |_| {});
        any
    };
    match &size.kind {
        ExprKind::Int(_) => true,
        ExprKind::Local(n) => !assigns(body, n),
        ExprKind::Binary { l, r, .. } => stays(l, body) && stays(r, body),
        ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
            !changed(&mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    matches!(&target.kind, ExprKind::Field { name: n, .. } if n == name)
                }
                ExprKind::Call { .. } | ExprKind::New { .. } | ExprKind::Lambda { .. } => true,
                ExprKind::Op(op, _) => op == "call",
                _ => false,
            })
        }
        // The length of an array is the same for as long as it is the same array.
        ExprKind::Op(op, args) if matches!(op.as_str(), "array.len" | "str.len") => stays(&args[0], body),
        ExprKind::Op(op, args) if op == "len" => match &args[0].kind {
            ExprKind::Local(n) => {
                let (mut named, mut read) = (0, 0);
                walk(
                    body,
                    &mut |e| match &e.kind {
                        ExprKind::Local(x) => named += usize::from(x == n),
                        ExprKind::Op(op, args) if matches!(op.as_str(), "len" | "list.get" | "is_empty") => {
                            read += usize::from(matches!(&args[0].kind, ExprKind::Local(x) if x == n));
                        }
                        _ => {}
                    },
                    &mut |_| {},
                );
                named == read
            }
            _ => false,
        },
        _ => false,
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
        (ExprKind::Op(x, a), ExprKind::Op(y, b)) => x == y && is_length(x) && same(&a[0], &b[0]),
        _ => false,
    }
}
