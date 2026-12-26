//! A shift without a sign, `x >>> 16`, takes two conversions in Rust: `(x as u32 >> 16) as i32`. Where
//! only the lower bits of it are used, the sign is never seen, and it is a shift like any other:
//! `(x >>> 16) & 255` is `x >> 16 & 255`, and `(int) (x ^ (x >>> 32))` is `(x ^ x >> 32) as i32`.

use crate::ir::*;
use crate::specialize::Closed;

pub fn plain(p: &mut Closed) {
    let bodies = p.methods.values_mut().filter_map(|m| m.body.as_mut());
    bodies.for_each(|body| rewrite_stmts(body, &mut |e| ask(e)));
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut ask));
}

/// How many bits a number of the type has.
fn bits(ty: &Type) -> Option<u32> {
    Some(match ty {
        Type::I8 => 8,
        Type::I16 | Type::Char => 16,
        Type::I32 => 32,
        Type::I64 => 64,
        _ => return None,
    })
}

/// Tells the parts of `e` how many of their bits it uses, if that is not all.
fn ask(e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Binary { op: BinOp::And, l, r } => {
            if let Some(n) = mask(r) {
                low(l, n);
            } else if let Some(n) = mask(l) {
                low(r, n);
            }
        }
        // A shift that keeps the sign makes -1 of what the other one makes more than 0 of.
        ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Int(0)) => {
            if let ExprKind::Binary { op: op @ BinOp::UShr, .. } = &mut l.kind {
                *op = BinOp::Shr;
            }
        }
        ExprKind::Cast(inner) => {
            if let (Some(n), Some(all)) = (bits(&e.ty), bits(&inner.ty))
                && n < all
            {
                low(inner, n);
            }
        }
        _ => {}
    }
}

/// How many bits the number has that is not negative, as a mask.
fn mask(e: &Expr) -> Option<u32> {
    match e.kind {
        ExprKind::Int(n @ 0..) => Some(64 - n.leading_zeros()),
        _ => None,
    }
}

/// Only the `n` lowest bits of `e` are used.
fn low(e: &mut Expr, n: u32) {
    let Some(all) = bits(&e.ty) else { return };
    match &mut e.kind {
        // Not through a sum: with a sign it can be too large where it was not.
        ExprKind::Binary { op, l, r } => match op {
            BinOp::And | BinOp::Or | BinOp::Xor => {
                low(l, n);
                low(r, n);
            }
            BinOp::Shr | BinOp::UShr => {
                // By how much it can be at most: more than that are taken without the bits above.
                let by = match r.kind {
                    ExprKind::Int(by) => (by as u32) % all,
                    _ => all - 1,
                };
                if n + by <= all {
                    *op = BinOp::Shr;
                    low(l, n + by);
                }
            }
            BinOp::Shl => {
                if let ExprKind::Int(by) = r.kind
                    && let Some(n) = n.checked_sub((by as u32) % all)
                {
                    low(l, n);
                }
            }
            _ => {}
        },
        ExprKind::Cast(inner) if bits(&inner.ty).is_some_and(|there| there >= n) => low(inner, n),
        ExprKind::Cond { t, e, .. } => {
            low(t, n);
            low(e, n);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(ty: Type, kind: ExprKind) -> Expr {
        Expr { id: 0, ty, line: 1, kind }
    }

    fn two(op: BinOp, l: Expr, r: Expr) -> Expr {
        e(l.ty.clone(), ExprKind::Binary { op, l: Box::new(l), r: Box::new(r) })
    }

    fn int(n: i64) -> Expr {
        e(Type::I32, ExprKind::Int(n))
    }

    /// `x >>> by` where only these bits are used.
    fn shift(ty: Type, by: Expr, mask: Option<i64>, to: Option<Type>) -> BinOp {
        let mut all = two(BinOp::UShr, e(ty.clone(), ExprKind::Local("x".into())), by);
        if let Some(mask) = mask {
            all = two(BinOp::And, all, e(ty, ExprKind::Int(mask)));
        }
        if let Some(to) = to {
            all = e(to, ExprKind::Cast(Box::new(all)));
        }
        rewrite(&mut all, &mut ask);
        let mut found = None;
        walk_expr(
            &all,
            &mut |e| {
                if let ExprKind::Binary { op: op @ (BinOp::Shr | BinOp::UShr), .. } = e.kind {
                    found = Some(op);
                }
            },
            &mut |_| {},
        );
        found.expect("there is a shift")
    }

    #[test]
    fn signs_that_nobody_sees() {
        let n = || e(Type::I32, ExprKind::Local("n".into()));
        assert_eq!(shift(Type::I32, int(16), Some(0xffff), None), BinOp::Shr);
        assert_eq!(shift(Type::I32, int(16), Some(0x1ffff), None), BinOp::UShr);
        assert_eq!(shift(Type::I32, int(48), Some(0xffff), None), BinOp::Shr);
        assert_eq!(shift(Type::I32, int(16), Some(-1), None), BinOp::UShr);
        assert_eq!(shift(Type::I32, n(), Some(1), None), BinOp::Shr);
        assert_eq!(shift(Type::I32, n(), Some(3), None), BinOp::UShr);
        assert_eq!(shift(Type::I64, int(32), None, Some(Type::I32)), BinOp::Shr);
        assert_eq!(shift(Type::I64, int(33), None, Some(Type::I32)), BinOp::UShr);
        assert_eq!(shift(Type::I32, int(16), None, Some(Type::Char)), BinOp::Shr);
        assert_eq!(shift(Type::I32, int(8), None, None), BinOp::UShr);
        assert_eq!(shift(Type::I32, int(8), None, Some(Type::I64)), BinOp::UShr);
    }
}
