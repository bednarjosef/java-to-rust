//! Whole numbers that are positions and counts, which are a `usize`, next to those that are an
//! `i32`: how each is read where the other is wanted, with the fewest conversions.

use super::expr::{sign, tight};
use super::*;
use crate::ir::*;
use crate::positions::{Counted, Numbers, Sum};

impl Numbers for Gen<'_> {
    fn is_size(&self, local: &str) -> bool {
        self.locals.get(local).is_some_and(|l| l.size)
    }

    fn is_natural(&self, place: &Expr) -> bool {
        matches!(&place.kind, ExprKind::Local(n) if self.locals.get(n).is_some_and(|l| l.size || l.natural))
            || self.f.positions.natural(&self.method, place)
    }

    fn proven(&self, e: &Expr) -> bool {
        self.f.positions.proven(e)
    }

    fn is_short(&self, place: &Expr) -> bool {
        self.f.positions.short(&self.method, place)
    }
}

/// A limit that the counter of a loop around keeps to: it is no more than the expression and `by`.
#[derive(Clone, Debug)]
pub struct Limit {
    local: String,
    most: Expr,
    by: i64,
}

fn is_length(name: &str) -> bool {
    matches!(name, "len" | "array.len" | "str.len")
}

fn alike(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Op(m, x), ExprKind::Op(n, y)) => {
            is_length(m) && is_length(n) && expr::same_place(&x[0], &y[0])
        }
        _ => expr::same_place(a, b),
    }
}

impl Gen<'_> {
    /// Whether the local, just declared, is a `usize`.
    pub fn is_position(&self, core: &str) -> bool {
        self.f.positions.size(&self.method, core)
    }

    /// An index: whole numbers index as `usize`.
    pub fn index(&mut self, e: &Expr) -> String {
        self.index_code(e).0
    }

    pub fn index_code(&mut self, e: &Expr) -> (String, u8) {
        if let ExprKind::Update { target, op, value, at, post } = &e.kind
            && let ExprKind::Local(n) = &target.kind
            && self.is_size(n)
        {
            let name = self.locals[n].rust.clone();
            let code = self.update(target, *op, value, at);
            let code = if *post {
                let before = self.free_name("before");
                format!("{{ let {before} = {name}; {code}; {before} }}")
            } else {
                format!("{{ {code}; {name} }}")
            };
            return (code, BLOCK);
        }
        if matches!(e.kind, ExprKind::Int(0..)) || self.leaves(e).0 > 0 && self.indexes(e) {
            return self.in_size(e);
        }
        let v = self.prim(e);
        (format!("{} as usize", tight(&v.0, v.1, AS)), AS)
    }

    /// How many of the parts that `e` is worked out from are a `usize`, and how many are not.
    fn leaves(&self, e: &Expr) -> (u32, u32) {
        let both = |a: (u32, u32), b: (u32, u32)| (a.0 + b.0, a.1 + b.1);
        match &e.kind {
            ExprKind::Int(_) => (0, 0),
            ExprKind::Local(n) if self.is_size(n) => (1, 0),
            ExprKind::Op(name, _) if is_length(name) => (1, 0),
            ExprKind::Op(name, args) if name == "math.min" || name == "math.max" => {
                both(self.leaves(&args[0]), self.leaves(&args[1]))
            }
            ExprKind::Cond { t, e, .. } => both(self.leaves(t), self.leaves(e)),
            ExprKind::Binary {
                op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Rem | BinOp::Div | BinOp::And | BinOp::Shr,
                l,
                r,
            } => both(self.leaves(l), self.leaves(r)),
            _ => (0, 1),
        }
    }

    /// Whether `e` is worked out from positions alone, and comes out right in `usize`.
    fn all_size(&self, e: &Expr) -> bool {
        e.ty == Type::I32 && matches!(self.leaves(e), (1.., 0)) && self.fits(e)
    }

    /// Whether the last 32 bits of `e` in `usize` are the number that the program works out.
    fn wraps(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Binary { op: BinOp::Add | BinOp::Sub | BinOp::Mul, l, r } => {
                self.wraps(l) && self.wraps(r)
            }
            _ => self.fits(e),
        }
    }

    /// `e` in `usize`, where `indexes` says that it can be.
    fn in_size(&mut self, e: &Expr) -> (String, u8) {
        if let ExprKind::Int(n) = e.kind {
            return (if n >= 100_000 { expr::grouped(n) } else { n.to_string() }, ATOM);
        }
        if self.leaves(e).0 == 0 {
            let v = self.prim(e);
            return (format!("{} as usize", tight(&v.0, v.1, AS)), AS);
        }
        match &e.kind {
            ExprKind::Local(n) => (self.locals[n].rust.clone(), ATOM),
            ExprKind::Op(name, args) if is_length(name) => (self.length(name, &args[0]), ATOM),
            ExprKind::Op(name, args) => {
                let (a, b) = if matches!(args[0].kind, ExprKind::Int(_)) { (1, 0) } else { (0, 1) };
                let (a, b) = (self.in_size(&args[a]), self.in_size(&args[b]));
                (format!("{}.{}({})", tight(&a.0, a.1, ATOM), &name[5..], b.0), ATOM)
            }
            ExprKind::Cond { c, t, e } => {
                let test = self.cond(c, t);
                let a = self.in_size(t);
                self.leave(test.1);
                let b = self.in_size(e);
                (format!("if {} {{ {} }} else {{ {} }}", test.0, a.0, b.0), BLOCK)
            }
            ExprKind::Binary { op, l, r } => {
                let level = expr::level(*op);
                let (a, b) = (self.in_size(l), self.in_size(r));
                let code =
                    format!("{} {} {}", tight(&a.0, a.1, level), sign(*op), tight(&b.0, b.1, level + 1));
                (code, level)
            }
            _ => unreachable!("nothing else is made of positions"),
        }
    }

    /// `e` from positions alone, where its value goes on as something that prints the same or that
    /// `as` turns into the same.
    pub fn plain_size(&mut self, e: &Expr) -> Option<(String, u8)> {
        self.all_size(e).then(|| self.in_size(e))
    }

    /// The same where only the last bits are kept.
    pub fn cut_size(&mut self, e: &Expr) -> Option<(String, u8)> {
        (e.ty == Type::I32 && matches!(self.leaves(e), (1.., 0)) && self.wraps(e)).then(|| self.in_size(e))
    }

    /// The value of a sum of several positions: one conversion instead of one for each.
    pub fn whole_size(&mut self, e: &Expr) -> Option<(String, u8)> {
        if self.leaves(e).0 < 2 {
            return None;
        }
        let v = self.cut_size(e)?;
        Some((format!("{} as i32", tight(&v.0, v.1, AS)), AS))
    }

    /// `l op r` for two numbers that are mostly positions.
    pub fn compare_sizes(&mut self, op: BinOp, l: &Expr, r: &Expr) -> Option<(String, u8)> {
        let (a, b) = (self.leaves(l), self.leaves(r));
        if l.ty != Type::I32 || r.ty != Type::I32 || a.0 + b.0 == 0 || a.0 + b.0 < a.1 + b.1 {
            return None;
        }
        if self.fits(l) && self.fits(r) {
            let (a, b) = (self.in_size(l), self.in_size(r));
            return Some((compared(op, &a, &b), 50));
        }
        // `i < n - 1` as `i + 1 < n`: nothing gets below zero.
        let (a, b) = (self.sum(l)?, self.sum(r)?);
        let by = a.by - b.by;
        let left: Vec<&Expr> = a.plus.into_iter().chain(b.minus).collect();
        let right: Vec<&Expr> = b.plus.into_iter().chain(a.minus).collect();
        let (op, by) = match (op, by) {
            (BinOp::Le, 1) => (BinOp::Lt, 0),
            (BinOp::Gt, 1) => (BinOp::Ge, 0),
            (BinOp::Ge, -1) => (BinOp::Gt, 0),
            (BinOp::Lt, -1) => (BinOp::Le, 0),
            other => other,
        };
        let (a, b) = (self.added(&left, by.max(0)), self.added(&right, (-by).max(0)));
        Some((compared(op, &a, &b), 50))
    }

    fn added(&mut self, terms: &[&Expr], by: i64) -> (String, u8) {
        let mut parts: Vec<(String, u8)> = terms.iter().map(|t| self.in_size(t)).collect();
        if by > 0 || parts.is_empty() {
            parts.push((by.to_string(), ATOM));
        }
        if parts.len() == 1 {
            return parts.remove(0);
        }
        (parts.iter().map(|p| tight(&p.0, p.1, 76)).collect::<Vec<_>>().join(" + "), 75)
    }

    /// The least that `plus - minus` can be, for what loops around keep to.
    fn least(&self, s: &Sum) -> Option<i64> {
        let [ExprKind::Local(n)] = s.minus.iter().map(|m| &m.kind).collect::<Vec<_>>()[..] else {
            return s.minus.is_empty().then_some(0);
        };
        self.limits.iter().filter(|l| l.local == *n).find_map(|l| {
            let most = self.sum(&l.most)?;
            let mut plus = s.plus.clone();
            for p in &most.plus {
                let at = plus.iter().position(|q| alike(p, q))?;
                plus.remove(at);
            }
            Some(-(most.by + l.by))
        })
    }

    /// `e + by` as the end of a range: nothing where that is less than zero.
    fn end(&mut self, e: &Expr, by: i64) -> (String, u8) {
        if self.leaves(e).0 > 0
            && let Some(s) = self.sum(e)
        {
            let c = s.by + by;
            if self.least(&s).is_some_and(|least| least + c >= 0) {
                if by == 0 && self.indexes(e) {
                    return self.in_size(e);
                }
                let mut code = self.added(&s.plus, c.max(0));
                for m in &s.minus {
                    let m = self.in_size(m);
                    code = (format!("{} - {}", code.0, tight(&m.0, m.1, 76)), 75);
                }
                return if c < 0 { (format!("{} - {}", code.0, -c), 75) } else { code };
            }
            let (plus, minus) = (self.added(&s.plus, c.max(0)), self.added(&s.minus, (-c).max(0)));
            return (format!("{}.saturating_sub({})", tight(&plus.0, plus.1, ATOM), minus.0), ATOM);
        }
        if self.natural(e) {
            let v = self.index_code(e);
            return if by == 0 { v } else { (format!("{} + {by}", tight(&v.0, v.1, 75)), 75) };
        }
        let v = self.prim(e);
        let place = tight(&v.0, v.1, ATOM);
        if by == 0 {
            (format!("{place}.max(0) as usize"), AS)
        } else {
            (format!("({place}.max(-{by}) + {by}) as usize"), AS)
        }
    }

    /// The numbers that a loop counts through, in `usize`.
    pub fn size_range(&mut self, c: &Counted) -> String {
        if !c.up {
            let least = self.index_code(c.bound);
            let least = if c.test == BinOp::Ge {
                least
            } else if let ExprKind::Int(n) = c.bound.kind {
                ((n + 1).to_string(), ATOM)
            } else {
                (format!("{} + 1", tight(&least.0, least.1, 75)), 75)
            };
            let end = self.end(c.start, 1);
            return format!("({}..{}).rev()", tight(&least.0, least.1, 36), tight(&end.0, end.1, 36));
        }
        let from = self.index_code(c.start);
        let from = tight(&from.0, from.1, 36);
        if c.test == BinOp::Le && self.natural(c.bound) {
            let end = self.index_code(c.bound);
            return format!("{from}..={}", tight(&end.0, end.1, 36));
        }
        let end = self.end(c.bound, i64::from(c.test == BinOp::Le));
        format!("{from}..{}", tight(&end.0, end.1, 36))
    }

    /// What is known about the counter in the body of its loop.
    pub fn limit(&self, c: &Counted) -> Option<Limit> {
        let (most, by) = match (c.up, c.test) {
            (true, BinOp::Le) => (c.bound, 0),
            (true, _) => (c.bound, -1),
            (false, _) => (c.start, 0),
        };
        self.steady(most, c.body).then(|| Limit { local: c.name.to_string(), most: most.clone(), by })
    }
}

fn compared(op: BinOp, a: &(String, u8), b: &(String, u8)) -> String {
    // `a as usize < b` reads as a generic type.
    let left = if a.1 == AS && matches!(op, BinOp::Lt | BinOp::Le) { ATOM } else { 51 };
    format!("{} {} {}", tight(&a.0, a.1, left), sign(op), tight(&b.0, b.1, 51))
}
