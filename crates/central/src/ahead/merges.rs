//! `map.merge(key, value, (old, new) -> ..)` that is about more than a number is what one
//! writes without `merge`: a look at the map, then a change of what is there, or a new entry.
//!
//! ```text
//! if let Some(old) = parts.get_mut(&key) {
//!     old.extend(new);
//! } else {
//!     parts.insert(key, new);
//! }
//! ```

use super::{Ahead, is_place};
use crate::dissolve::Numbers;
use crate::ir::*;
use crate::layout::unboxed;

impl Ahead<'_> {
    pub fn merged(&self, s: &Stmt, numbers: &mut Numbers) -> Option<Vec<Stmt>> {
        let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &s.kind else { return None };
        let ("map.merge", [map, key, value, f]) = (name.as_str(), &args[..]) else { return None };
        let ExprKind::Lambda { params, body, .. } = &f.kind else { return None };
        let ([old, new], Type::Map(_, of)) = (&params[..], &map.ty) else { return None };
        let small = unboxed(of).is_prim();
        if !is_place(map) || small && body.len() == 1 && !self.fails(body) {
            return None;
        }
        let (Stmt { kind: StmtKind::Return(Some(made)), .. }, first) = body.split_last()? else {
            return None;
        };
        let mut others = 0;
        walk(first, &mut |_| {}, &mut |s| others += usize::from(matches!(s.kind, StmtKind::Return(_))));
        let mut gone = false;
        walk_expr(made, &mut |e| gone |= matches!(e.kind, ExprKind::Null), &mut |_| {});
        if others > 0 || gone {
            return None;
        }
        let line = s.line;
        let stmt = |kind| Stmt { line, kind };
        let mut out = Vec::new();
        let mut called = |e: &Expr, name: &str, numbers: &mut Numbers| {
            if matches!(e.kind, ExprKind::Local(_) | ExprKind::Str(_) | ExprKind::Int(_)) {
                return e.clone();
            }
            let name = numbers.name(name);
            let kind = StmtKind::Let { name: name.clone(), ty: e.ty.clone(), init: Some(e.clone()) };
            out.push(stmt(kind));
            Expr { id: numbers.id(), ty: e.ty.clone(), line, kind: ExprKind::Local(name) }
        };
        let key = called(key, "key", numbers);
        let value = called(value, &new.name, numbers);
        let again = |e: &Expr, numbers: &mut Numbers| {
            let mut e = e.clone();
            numbers.renew(&mut e);
            e
        };
        let op = |name: &str, args: Vec<Expr>, ty: &Type, numbers: &mut Numbers| Expr {
            id: numbers.id(),
            ty: ty.clone(),
            line,
            kind: ExprKind::Op(name.into(), args),
        };
        let name = numbers.name(&old.name);
        let at = vec![again(map, numbers), again(&key, numbers)];
        let init = Some(op("map.get", at, of, numbers));
        out.push(stmt(StmtKind::Let { name: name.clone(), ty: (**of).clone(), init }));
        let there = Expr { id: numbers.id(), ty: (**of).clone(), line, kind: ExprKind::Local(name) };

        let mut body = body.clone();
        rewrite_stmts(&mut body, &mut |e| {
            let ExprKind::Local(n) = &e.kind else { return };
            let to = if *n == old.name {
                &there
            } else if *n == new.name {
                &value
            } else {
                return;
            };
            *e = again(to, numbers);
        });
        if let Some(Stmt { kind: StmtKind::Return(Some(made)), .. }) = body.pop()
            && !crate::generate::same_place(&made, &there)
        {
            let args = vec![again(map, numbers), again(&key, numbers), made];
            body.push(stmt(StmtKind::Expr(op("map.put", args, of, numbers))));
        }
        let args = vec![again(map, numbers), again(&key, numbers), again(&value, numbers)];
        let other = vec![stmt(StmtKind::Expr(op("map.put", args, of, numbers)))];
        let null = Expr { id: numbers.id(), ty: Type::Null, line, kind: ExprKind::Null };
        let kind = ExprKind::Binary { op: BinOp::Ne, l: Box::new(there), r: Box::new(null) };
        let c = Expr { id: numbers.id(), ty: Type::Bool, line, kind };
        out.push(stmt(StmtKind::If { c, t: body, e: other }));
        Some(out)
    }
}
