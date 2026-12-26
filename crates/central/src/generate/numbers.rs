//! Whole numbers that are positions and counts, which are a `usize`, next to those that are an
//! `i32`: how each is read where the other is wanted, with the fewest conversions.

use super::expr::{sign, tight};
use super::*;
use crate::facts::is_length;
use crate::ir::*;
use crate::positions::{Counted, Numbers, Sum, counts, floored, is_plain, least_of, of_its_own};

impl Numbers for Gen<'_> {
    fn is_size(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Local(n) => self.locals.get(n).is_some_and(|l| l.size || self.is_size_type(l.ty)),
            ExprKind::Op(name, _)
                if crate::missing::searches(name) || crate::matchers::gives_position(name) =>
            {
                true
            }
            _ => self.f.exprs.get(e.id as usize).copied().flatten().is_some_and(|t| self.is_size_type(t)),
        }
    }

    fn is_natural(&self, place: &Expr) -> bool {
        matches!(&place.kind, ExprKind::Local(n) if self.locals.get(n).is_some_and(|l| l.size || l.natural))
            || self.f.positions.natural(&self.method, place)
    }

    fn is_short(&self, place: &Expr) -> bool {
        self.f.positions.short(&self.method, place)
    }

    fn proved(&self, e: &Expr) -> Option<bool> {
        self.f.positions.proved(e)
    }
}

/// A limit that the counter of a loop around keeps to: it is no more than the expression and `by`.
#[derive(Clone, Debug)]
pub struct Limit {
    local: String,
    most: Expr,
    by: i64,
}

fn alike(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Op(m, x), ExprKind::Op(n, y)) => {
            is_length(m) && is_length(n) && expr::same_place(&x[0], &y[0])
        }
        _ => expr::same_place(a, b),
    }
}

/// Whether nothing but literals says what kind of number it is.
pub fn undecided(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) => true,
        ExprKind::Cast(inner) => matches!(inner.kind, ExprKind::Int(_) | ExprKind::Float(_)),
        ExprKind::Unary { op: UnOp::Neg, e } => undecided(e),
        ExprKind::Binary { op, l, r } => {
            matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem)
                && undecided(l)
                && undecided(r)
        }
        ExprKind::Cond { t, e, .. } => undecided(t) && undecided(e),
        _ => false,
    }
}

/// The code of a number without the conversion at its end.
fn unconverted(code: &str) -> Option<&str> {
    [" as i32", " as i64"].iter().find_map(|kind| code.strip_suffix(kind))
}

impl Gen<'_> {
    pub fn is_size_type(&self, t: Ty) -> bool {
        *self.f.shape(t) == Shape::Prim(Type::Size)
    }

    /// What a place that is a `usize` holds, as the number that the program works with.
    pub fn as_int(&self, v: Val) -> Val {
        if !self.is_size_type(v.ty) {
            return v;
        }
        let ty = self.f.int(v.ty);
        let int = if *self.f.shape(ty) == Shape::Prim(Type::I64) { "i64" } else { "i32" };
        if v.null {
            let code = format!("{}.map(|n| n as {int})", tight(&v.code, v.prec, ATOM));
            return Val { null: true, ..self.own_val(code, ATOM, ty) };
        }
        self.own_val(format!("{} as {int}", tight(&v.code, v.prec, AS)), AS, ty)
    }

    /// Two values to compare: both as a `usize` if they are.
    pub fn both(&mut self, a: &Expr, b: &Expr) -> (Val, Val) {
        let ty = self.f.of(a);
        if let Some(l) = self.plain_size(a)
            && let Some(r) = self.plain_size(b)
        {
            return (self.own_val(l.0, l.1, ty), self.own_val(r.0, r.1, ty));
        }
        (self.val(a, false), self.val(b, false))
    }

    /// Whether the local, just declared, is a `usize`.
    pub fn is_position(&self, core: &str) -> bool {
        self.f.positions.size(&self.method, core)
    }

    /// An index: whole numbers index as `usize`.
    pub fn index(&mut self, e: &Expr) -> String {
        self.index_code(e).0
    }

    pub fn index_code(&mut self, e: &Expr) -> (String, u8) {
        if e.ty == Type::Index {
            return self.prim(e);
        }
        let e = self.bare(e);
        if let ExprKind::Update { target, op, value, at, post } = &e.kind
            && self.is_size(target)
        {
            let name = self.val_as_is(target, false).code;
            let code = self.update(target, *op, value, at);
            let code = if *post {
                let before = self.free_name("before");
                format!("{{ let {before} = {name}; {code}; {before} }}")
            } else {
                format!("{{ {code}; {name} }}")
            };
            return (code, BLOCK);
        }
        // A character that is no digit has no position either.
        if let ExprKind::Op(op, args) = &e.kind
            && op == "char.number"
        {
            let c = self.prim(&args[0]);
            self.panics = true;
            return (format!("{}.to_digit(36).unwrap() as usize", tight(&c.0, c.1, ATOM)), AS);
        }
        // `(n % 10) as i32 as usize`: the rest is small enough for either.
        if let ExprKind::Cast(rest) = &e.kind
            && rest.ty == Type::I64
            && let ExprKind::Binary { op: BinOp::Rem, r, .. } = &rest.kind
            && let ExprKind::Int(n) = super::expr::uncast(r).kind
            && (1..=i32::MAX as i64).contains(&n)
        {
            let v = self.prim(rest);
            return (format!("{} as usize", tight(&v.0, v.1, AS)), AS);
        }
        if let Some(code) = self.sized_index(e) {
            return code;
        }
        // What a smaller number is made to be an `int` for makes it no other index.
        let e = match &e.kind {
            ExprKind::Cast(small) if matches!(small.ty, Type::I8 | Type::U8 | Type::I16) => small,
            _ => e,
        };
        let v = self.prim(e);
        (format!("{} as usize", tight(&v.0, v.1, AS)), AS)
    }

    /// An index that can be worked out in `usize`, from places that are one.
    pub fn sized_index(&mut self, e: &Expr) -> Option<(String, u8)> {
        let (sizes, others) = self.leaves(e);
        ((sizes > 0 || others == 0) && self.indexes(e)).then(|| self.in_size(e))
    }

    /// How many of the parts that `e` is worked out from are a `usize`, and how many are not.
    fn leaves(&self, e: &Expr) -> (u32, u32) {
        let e = self.bare(e);
        let both = |a: (u32, u32), b: (u32, u32)| (a.0 + b.0, a.1 + b.1);
        match &e.kind {
            ExprKind::Int(_) => (0, 0),
            // A character takes a conversion either way.
            ExprKind::Cast(c) if c.ty == Type::Char => (0, 0),
            ExprKind::Op(name, _) if name == "enum.ordinal" => (0, 0),
            _ if let Some(int) = crate::positions::widened(e) => match self.fits(int) {
                true => self.leaves(int),
                false => (0, 1),
            },
            _ if self.is_size(e) => (1, 0),
            ExprKind::Op(name, _) if is_length(name) || counts(name) => (1, 0),
            ExprKind::Op(name, _) if of_its_own(name) => (0, 0),
            ExprKind::Op(name, args) if name == "rand.below" => match undecided(&args[1]) {
                true => (0, 0),
                false if self.all_size(&args[1]) => (1, 0),
                false => (0, 1),
            },
            ExprKind::Op(name, args) if name == "math.min" || name == "math.max" => {
                both(self.leaves(&args[0]), self.leaves(&args[1]))
            }
            ExprKind::Cond { t, e, .. } => both(self.leaves(t), self.leaves(e)),
            ExprKind::Binary {
                op:
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::Rem
                    | BinOp::Div
                    | BinOp::And
                    | BinOp::Shr
                    | BinOp::UShr,
                l,
                r,
            } => both(self.leaves(l), self.leaves(r)),
            _ => (0, 1),
        }
    }

    /// Whether `e` is worked out from positions alone, and comes out right in `usize`.
    fn all_size(&self, e: &Expr) -> bool {
        let length = matches!(&e.kind, ExprKind::Op(name, _) if is_length(name));
        let e = self.bare(e);
        let there = match &e.kind {
            ExprKind::Local(n) => self.narrow.get(n).or(self.locals.get(n)).is_some_and(|l| !l.null),
            _ => false,
        };
        length || (there || is_plain(&e.ty)) && matches!(self.leaves(e), (1.., 0)) && self.fits(e)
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
        let e = self.bare(e);
        if let Some(int) = crate::positions::widened(e).filter(|int| self.fits(int)) {
            return self.in_size(int);
        }
        if let ExprKind::Int(n) = e.kind {
            return (if n >= 100_000 { expr::grouped(n) } else { n.to_string() }, ATOM);
        }
        let known = match &e.kind {
            ExprKind::Cast(c) => c,
            _ => e,
        };
        if matches!(self.leaves(e), (0, 1..)) || known.ty == Type::Char {
            let v = self.prim(known);
            return (format!("{} as usize", tight(&v.0, v.1, AS)), AS);
        }
        match &e.kind {
            ExprKind::Local(n) if self.locals[n].mode == Mode::Own && !self.locals[n].null => {
                (self.locals[n].rust.clone(), ATOM)
            }
            _ if self.is_size(e) => {
                let v = self.val_there(e, false);
                let v = self.solid(v, false);
                // `s[from..].find(x).unwrap() + from`: the sum outside.
                if let Some((found, by)) =
                    v.code.strip_suffix(").unwrap()").and_then(|c| c.rsplit_once(".map(|i| i + "))
                {
                    return (format!("{found}.unwrap() + {by}"), super::expr::level(BinOp::Add));
                }
                (v.code, v.prec)
            }
            ExprKind::Op(name, args) if is_length(name) => (self.length(name, &args[0]), ATOM),
            ExprKind::Op(name, _) if counts(name) || of_its_own(name) || name == "rand.below" => {
                let (code, prec) = self.prim(e);
                match unconverted(&code) {
                    Some(code) if of_its_own(name) => (format!("{code} as usize"), AS),
                    Some(code) => (code.to_string(), ATOM),
                    // A literal is any kind of number.
                    None if name == "rand.below" && let Some((random, end)) = code.rsplit_once(".below(") => {
                        self.helpers.insert("random_index");
                        (format!("{random}.index({end}"), prec)
                    }
                    None => (format!("{} as usize", tight(&code, prec, AS)), AS),
                }
            }
            _ if let Some((l, r)) = floored(e) => {
                // A literal does not say what kind of number a method is called on.
                let kind = if matches!(l.kind, ExprKind::Int(_)) { "_usize" } else { "" };
                let (l, r) = (self.in_size(l), self.in_size(r));
                (format!("{}{kind}.saturating_sub({})", tight(&l.0, l.1, ATOM), r.0), ATOM)
            }
            ExprKind::Op(name, args) => {
                let (a, b) = if matches!(args[0].kind, ExprKind::Int(_)) { (1, 0) } else { (0, 1) };
                let (a, b) = (self.in_size(&args[a]), self.in_size(&args[b]));
                (format!("{}.{}({})", super::expr::compared(&a.0, a.1), &name[5..], b.0), ATOM)
            }
            ExprKind::Cond { c, t, e } => {
                let test = self.cond(c, t);
                let a = self.in_size(t);
                self.leave(test.1);
                let b = self.in_size(e);
                expr::either(&test.0, a, b)
            }
            ExprKind::Binary { op, l, r } => {
                let level = expr::level(*op);
                let part = |g: &mut Self, e: &Expr| {
                    // `(n + 1) & -2` keeps what `!1` keeps.
                    if let ExprKind::Int(n @ ..0) = e.kind {
                        return (format!("!{}", !n), UNARY);
                    }
                    if *op != BinOp::And || g.indexes(e) || g.wraps(e) {
                        return g.in_size(e);
                    }
                    let v = g.prim(e);
                    (format!("{} as usize", tight(&v.0, v.1, AS)), AS)
                };
                let (a, b) = (part(self, l), part(self, r));
                // A literal does not say what kind of number a method is called on.
                let kind = if matches!(l.kind, ExprKind::Int(_)) { "_usize" } else { "" };
                if let Some(code) = self.divided(*op, &(format!("{}{kind}", a.0), a.1), &b, r) {
                    return (code, ATOM);
                }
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
        (is_plain(&e.ty) && matches!(self.leaves(e), (1.., 0)) && self.wraps(e)).then(|| self.in_size(e))
    }

    /// The value of a sum of several positions: one conversion instead of one for each.
    pub fn whole_size(&mut self, e: &Expr) -> Option<(String, u8)> {
        if self.leaves(e).0 < 2 {
            return None;
        }
        let v = self.cut_size(e)?;
        Some((format!("{} as {}", tight(&v.0, v.1, AS), prim(&e.ty)), AS))
    }

    /// The most that a number from zero on can be, where its form says so.
    pub fn most(&self, e: &Expr) -> Option<i64> {
        match &e.kind {
            ExprKind::Int(n) => Some(*n),
            ExprKind::Cast(byte) if byte.ty == Type::U8 => Some(255),
            ExprKind::Binary { op: BinOp::Rem, r, .. } => self.most(r).map(|n| n - 1),
            ExprKind::Binary { op: BinOp::And, l, r } => self.most(r).or_else(|| self.most(l)),
            ExprKind::Binary { op: BinOp::Div, l, r } if matches!(r.kind, ExprKind::Int(1..)) => self.most(l),
            ExprKind::Local(n) => {
                let limit = self.limits.iter().find(|l| l.local == *n)?;
                Some(self.most(&limit.most)? + limit.by)
            }
            _ => None,
        }
        .filter(|_| self.natural(e))
    }

    /// `c >= 'a'`, which orders characters as their numbers do.
    pub fn compare_chars(&mut self, op: BinOp, l: &Expr, r: &Expr) -> Option<(String, u8)> {
        let char_of = |e: &Expr| match &e.kind {
            ExprKind::Cast(c) if c.ty == Type::Char => Some((**c).clone()),
            ExprKind::Int(n @ 0..0xd800) => {
                Some(Expr { ty: Type::Char, kind: ExprKind::Char(*n as u32), ..e.clone() })
            }
            _ => None,
        };
        let (l, r) = (char_of(l)?, char_of(r)?);
        if matches!((&l.kind, &r.kind), (ExprKind::Char(_), ExprKind::Char(_))) {
            return None;
        }
        let (a, b) = (self.prim(&l), self.prim(&r));
        Some((compared(op, &a, &b), 50))
    }

    /// `b >= 0` for a byte, which Java makes an `int` to compare it.
    pub fn compare_small(&mut self, op: BinOp, l: &Expr, r: &Expr) -> Option<(String, u8)> {
        let small = |e: &Expr| match &e.kind {
            ExprKind::Cast(of)
                if matches!(of.ty, Type::I8 | Type::U8 | Type::I16)
                    || (&of.ty, &e.ty) == (&Type::I32, &Type::I64) =>
            {
                Some((**of).clone())
            }
            _ => None,
        };
        let ty = small(l).or_else(|| small(r))?.ty;
        let most = match ty {
            Type::I8 => i64::from(i8::MAX),
            Type::U8 => i64::from(u8::MAX),
            Type::I16 => i64::from(i16::MAX),
            _ => i64::from(i32::MAX),
        };
        let least = if ty == Type::U8 { 0 } else { -most };
        let of = |e: &Expr| match &e.kind {
            ExprKind::Int(n) if (least..=most).contains(n) => Some(Expr { ty: ty.clone(), ..e.clone() }),
            // `b == b'x'`
            ExprKind::Cast(c) if ty == Type::U8 && matches!(c.kind, ExprKind::Char(0..128)) => {
                Some(Expr { ty: Type::U8, ..e.clone() })
            }
            _ => small(e).filter(|of| of.ty == ty),
        };
        let (l, r) = (of(l)?, of(r)?);
        let (a, b) = (self.prim(&l), self.prim(&r));
        Some((compared(op, &a, &b), 50))
    }

    /// `l op r` for two numbers that are mostly positions.
    pub fn compare_sizes(&mut self, op: BinOp, l: &Expr, r: &Expr) -> Option<(String, u8)> {
        let (a, b) = (self.leaves(l), self.leaves(r));
        if !is_plain(&l.ty) || !is_plain(&r.ty) || a.0 + b.0 == 0 || a.0 + b.0 < a.1 + b.1 {
            return None;
        }
        if self.fits(l) && self.fits(r) {
            let (a, b) = (self.in_size(l), self.in_size(r));
            return Some((compared(op, &a, &b), 50));
        }
        if let Some(code) = self.compare_least(op, l, r) {
            return Some(code);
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

    /// `i <= Math.min(a.length - 1, n)` as `i < a.len().min(n + 1)`.
    fn compare_least(&mut self, op: BinOp, l: &Expr, r: &Expr) -> Option<(String, u8)> {
        let up = matches!(op, BinOp::Lt | BinOp::Le);
        if !up && !matches!(op, BinOp::Gt | BinOp::Ge) {
            return None;
        }
        let (small, least) = if up { (l, r) } else { (r, l) };
        let sums = self.least_sums(small, least)?;
        let small = self.sum(small)?;
        let more = sums.iter().map(|s| -s.by).max().unwrap_or(0).max(-small.by).max(0);
        // One more on the one side alone is a `<` for a `<=`.
        let (op, own) = match op {
            BinOp::Le if small.by + more > 0 => (BinOp::Lt, more - 1),
            BinOp::Ge if small.by + more > 0 => (BinOp::Gt, more - 1),
            op => (op, more),
        };
        let small = self.added(&small.plus, small.by + own);
        let parts = sums.iter().map(|s| self.added(&s.plus, s.by + more)).collect();
        let least = least_code(parts);
        let (a, b) = if up { (small, least) } else { (least, small) };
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

    /// Notes that `e` can end the program, unless a loop keeps its index inside of the array.
    pub fn can_fail(&mut self, e: &Expr) {
        let more = matches!(&e.kind, ExprKind::Op(name, _) if matches!(name.as_str(),
            "array.copy" | "array.copy_range" | "array.fill_range" | "str.repeat" | "sb.insert"
                | "sb.delete" | "sb.delete_at" | "sb.replace" | "sb.set_char" | "list.swap"));
        let found = if self.panics { Vec::new() } else { crate::failures::panics(self.p, self.f, e) };
        if found.is_empty() && !more {
            return;
        }
        if found.contains(&"Null") {
            self.panics = true;
            return;
        }
        let (array, index) = match &e.kind {
            ExprKind::Index { array, index } => (&**array, &**index),
            ExprKind::Op(name, args) if matches!(name.as_str(), "list.get" | "list.set" | "str.char_at") => {
                (&args[0], &args[1])
            }
            _ => {
                self.panics = true;
                return;
            }
        };
        let inside = self.sum(index).is_some_and(|s| {
            let [ExprKind::Local(n)] = s.plus.iter().map(|p| &p.kind).collect::<Vec<_>>()[..] else {
                return false;
            };
            s.minus.is_empty()
                && s.by >= 0
                && self.limits.iter().filter(|l| l.local == *n).any(|l| {
                    self.sum(&l.most).is_some_and(|m| {
                        let length = matches!(m.plus[..], [Expr { kind: ExprKind::Op(name, of), .. }]
                            if is_length(name) && expr::same_place(&of[0], array));
                        length && m.by + l.by + s.by < 0
                    })
                })
        });
        self.panics = !inside;
    }

    /// `e + by` as the end of a range: nothing where that is less than zero.
    fn end(&mut self, e: &Expr, by: i64) -> (String, u8) {
        self.end_among(e, by, false)
    }

    /// The same for one of several ends, the least of which counts: another may keep the program from
    /// where the sum has no room.
    fn end_among(&mut self, e: &Expr, by: i64, several: bool) -> (String, u8) {
        if let ExprKind::Int(n @ 0..) = e.kind {
            return ((n + by).max(0).to_string(), ATOM);
        }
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
        if self.leaves(e).0 > 0
            && !self.fits(e)
            && let Some(parts) = least_of(e)
        {
            return least_code(parts.into_iter().map(|e| self.end_among(e, by, true)).collect());
        }
        if self.natural(e) {
            let v = self.index_code(e);
            return if by == 0 { v } else { (format!("{} + {by}", tight(&v.0, v.1, 75)), 75) };
        }
        // One less than the number, and one more again.
        if let ExprKind::Binary { op: BinOp::Sub, l, r } = &e.kind
            && matches!(r.kind, ExprKind::Int(n) if n == by)
        {
            return self.end_among(l, 0, several);
        }
        let v = self.prim(e);
        if by == 0 {
            (format!("{}.max(0) as usize", super::expr::compared(&v.0, v.1)), AS)
        } else if several {
            (format!("{}.saturating_add({by}).max(0) as usize", super::expr::compared(&v.0, v.1)), AS)
        } else {
            (format!("({} + {by}).max(0) as usize", tight(&v.0, v.1, 75)), AS)
        }
    }

    /// A number that a method is called on: Rust does not guess the type of a literal there.
    pub fn operand(&mut self, e: &Expr) -> String {
        let v = self.prim(e);
        if !undecided(e) {
            return tight(&v.0, v.1, ATOM);
        }
        let ty = match &e.ty {
            Type::Boxed(t) => prim(t),
            t => prim(t),
        };
        // The first of the literals says it for all of them.
        let start = v.0.len() - v.0.trim_start_matches(['-', '(']).len();
        let rest = &v.0[start..];
        let one = rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        let n = if one { rest.len() } else { rest.find(' ').unwrap_or(0) };
        if !rest.starts_with(|c: char| c.is_ascii_digit()) {
            // `i32::MAX` says it itself.
            return if one || rest.contains("::") {
                tight(&v.0, v.1, ATOM)
            } else {
                format!("({} as {ty})", tight(&v.0, v.1, AS))
            };
        }
        tight(&format!("{}_{ty}{}", &v.0[..start + n], &rest[n..]), v.1, ATOM)
    }

    /// The numbers that a loop counts through, in `usize`.
    pub fn size_range(&mut self, c: &Counted, typed: bool) -> String {
        let kind = if typed { "_usize" } else { "" };
        if !c.up {
            let least = self.index_code(c.bound);
            let least = if c.test == BinOp::Ge {
                if matches!(c.bound.kind, ExprKind::Int(_)) {
                    (format!("{}{kind}", least.0), ATOM)
                } else {
                    least
                }
            } else if let ExprKind::Int(n) = c.bound.kind {
                (format!("{}{kind}", n + 1), ATOM)
            } else {
                (format!("{} + 1", tight(&least.0, least.1, 75)), 75)
            };
            let end = self.end(c.start, 1);
            return format!("({}..{}).rev()", tight(&least.0, least.1, 36), tight(&end.0, end.1, 36));
        }
        let from = self.index_code(c.start);
        let from = tight(&from.0, from.1, 36);
        let from = if from.ends_with(|c: char| c.is_ascii_digit()) { format!("{from}{kind}") } else { from };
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

/// The least of some numbers.
fn least_code(mut parts: Vec<(String, u8)>) -> (String, u8) {
    // A literal does not say what kind of number a method is called on.
    let said = parts.iter().position(|p| !p.0.starts_with(|c: char| c.is_ascii_digit()));
    let first = parts.remove(said.unwrap_or(0));
    let start = tight(&first.0, first.1, ATOM);
    (parts.iter().fold(start, |code, p| format!("{code}.min({})", p.0)), ATOM)
}

pub fn compared(op: BinOp, a: &(String, u8), b: &(String, u8)) -> String {
    // `a as usize < b` reads as a generic type.
    let generic = matches!(op, BinOp::Lt | BinOp::Le) && super::expr::ends_as_type(&a.0, a.1);
    let left = if generic { ATOM } else { 51 };
    format!("{} {} {}", tight(&a.0, a.1, left), sign(op), tight(&b.0, b.1, 51))
}
