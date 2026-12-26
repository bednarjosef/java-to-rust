//! What is known about whole numbers at a point of the program: the tests that led there, each as a
//! sum that is not negative. `i < n` is known as `n - i - 1 >= 0`, from which it follows that
//! `n - i` and `n - 1 - i` are positions.

use crate::ir::*;
use std::rc::Rc;

/// A part of a sum that is not one itself, and what it is called.
#[derive(Clone)]
pub struct Term<'a> {
    pub key: Rc<str>,
    pub what: What<'a>,
}

#[derive(Clone, Copy)]
pub enum What<'a> {
    Expr(&'a Expr),
    Local(&'a str),
    /// The length of a container or a text.
    Length(&'a Expr),
}

impl What<'_> {
    /// Whether the local is part of it.
    pub fn mentions(&self, local: &str) -> bool {
        match self {
            What::Local(n) => *n == local,
            What::Expr(e) | What::Length(e) => mentions(e, local),
        }
    }

    /// Whether `test` holds for something that it reads and that others than its method can change.
    pub fn reads(&self, test: &dyn Fn(Shared) -> bool) -> bool {
        match self {
            What::Local(_) => false,
            What::Expr(e) => reads(e, test),
            What::Length(e) => grows(e) && test(Shared::Elements(e)) || reads(e, test),
        }
    }
}

/// Something that running other code can change.
#[derive(Clone, Copy)]
pub enum Shared<'e> {
    /// A field or a static.
    Place(&'e str, &'e str),
    /// The elements of the container that this gives, or how many there are.
    Elements(&'e Expr),
}

/// A whole number as a sum: how many times each term, and a constant.
#[derive(Clone, Default)]
pub struct Line<'a> {
    pub terms: Vec<(Term<'a>, i64)>,
    pub by: i64,
    /// The program works out a sum in it, which can leave the range of its type.
    pub summed: bool,
}

/// What an expression reads, under one name wherever it reads the same; none if it does more.
pub fn key(e: &Expr) -> Option<String> {
    Some(match &e.kind {
        ExprKind::Local(n) => n.clone(),
        ExprKind::This => "self".into(),
        ExprKind::Int(n) => n.to_string(),
        ExprKind::Field { obj, class, name } => format!("{}.{class}::{name}", key(obj)?),
        ExprKind::Static { class, name } => format!("{class}::{name}"),
        ExprKind::Index { array, index } => format!("{}[{}]", key(array)?, key(index)?),
        ExprKind::Cast(inner) if inner.ty == e.ty || inner.ty == Type::I32 && e.ty == Type::I64 => {
            key(inner)?
        }
        ExprKind::Cast(inner) => format!("{:?}({})", e.ty, key(inner)?),
        ExprKind::Op(name, args) if is_length(name) => format!("len({})", key(&args[0])?),
        ExprKind::Op(name, args) if matches!(name.as_str(), "math.min" | "math.max" | "math.abs") => {
            let args: Vec<String> = args.iter().map(key).collect::<Option<_>>()?;
            format!("{name}({})", args.join(","))
        }
        ExprKind::Binary { op, l, r } => format!("({} {op:?} {})", key(l)?, key(r)?),
        _ => return None,
    })
}

pub fn is_length(op: &str) -> bool {
    matches!(op, "len" | "array.len" | "str.len")
}

/// Whether the length of what `e` gives can change: not that of an array or a text.
fn grows(e: &Expr) -> bool {
    !matches!(e.ty, Type::Array(_) | Type::Str)
}

fn reads(e: &Expr, test: &dyn Fn(Shared) -> bool) -> bool {
    let mut found = false;
    walk_expr(
        e,
        &mut |x| {
            found |= match &x.kind {
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    test(Shared::Place(class, name))
                }
                ExprKind::Index { array, .. } => test(Shared::Elements(array)),
                ExprKind::Op(name, args) if is_length(name) => {
                    grows(&args[0]) && test(Shared::Elements(&args[0]))
                }
                _ => false,
            }
        },
        &mut |_| {},
    );
    found
}

pub fn mentions(e: &Expr, local: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= matches!(&x.kind, ExprKind::Local(n) if n == local), &mut |_| {});
    found
}

impl<'a> Line<'a> {
    pub fn of(e: &'a Expr) -> Option<Line<'a>> {
        match &e.kind {
            ExprKind::Int(n) => Some(Line { by: *n, ..Line::default() }),
            ExprKind::Cast(inner) if inner.ty == e.ty || inner.ty == Type::I32 && e.ty == Type::I64 => {
                Line::of(inner)
            }
            ExprKind::Binary { op, l, r } => Line::of_op(*op, l, r).or_else(|| Some(Line::term(key(e)?, e))),
            ExprKind::Op(name, args) if is_length(name) => Line::length(&args[0]),
            ExprKind::Local(n) => Some(Line::local(n)),
            // What it gave stays that, whatever the next one gives: no other has the name.
            ExprKind::Call { .. } if matches!(e.ty, Type::I32 | Type::I64) => {
                Some(Line::term(format!("#{}", e.id), e))
            }
            _ => Some(Line::term(key(e)?, e)),
        }
    }

    /// `l op r`, where that is a sum.
    pub fn of_op(op: BinOp, l: &'a Expr, r: &'a Expr) -> Option<Line<'a>> {
        let mut out = match (op, &l.kind, &r.kind) {
            (BinOp::Add | BinOp::Sub, ..) => {
                let mut out = Line::of(l)?;
                out.add(&Line::of(r)?, if op == BinOp::Add { 1 } else { -1 });
                out
            }
            (BinOp::Mul, ExprKind::Int(n), _) => {
                let mut out = Line::default();
                out.add(&Line::of(r)?, *n);
                out
            }
            (BinOp::Mul, _, ExprKind::Int(n)) => {
                let mut out = Line::default();
                out.add(&Line::of(l)?, *n);
                out
            }
            _ => return None,
        };
        out.summed = true;
        Some(out)
    }

    pub fn term(key: String, e: &'a Expr) -> Line<'a> {
        Line { terms: vec![(Term { key: key.into(), what: What::Expr(e) }, 1)], ..Line::default() }
    }

    /// The local as a sum of its own.
    pub fn local(n: &'a str) -> Line<'a> {
        Line { terms: vec![(Term { key: n.into(), what: What::Local(n) }, 1)], ..Line::default() }
    }

    /// The length of what `e` gives.
    pub fn length(e: &'a Expr) -> Option<Line<'a>> {
        let key = format!("len({})", key(e)?).into();
        Some(Line { terms: vec![(Term { key, what: What::Length(e) }, 1)], ..Line::default() })
    }

    pub fn add(&mut self, other: &Line<'a>, times: i64) {
        for (t, n) in &other.terms {
            let n = n.saturating_mul(times);
            match self.terms.iter_mut().find(|(x, _)| x.key == t.key) {
                Some(at) => at.1 = at.1.saturating_add(n),
                None => self.terms.push((t.clone(), n)),
            }
        }
        self.terms.retain(|(_, n)| *n != 0);
        self.by = self.by.saturating_add(other.by.saturating_mul(times));
        self.summed |= other.summed;
    }

    pub fn plus(mut self, other: &Line<'a>, times: i64) -> Line<'a> {
        self.add(other, times);
        self
    }

    /// How many times the term is in it.
    pub fn times(&self, key: &str) -> i64 {
        self.terms.iter().find(|(t, _)| *t.key == *key).map_or(0, |(_, n)| *n)
    }
}

/// A sum that is not negative.
#[derive(Clone)]
pub struct Fact<'a> {
    pub line: Line<'a>,
    pub needs: Needs<'a>,
}

/// What else has to hold for a fact.
#[derive(Clone, Copy)]
pub enum Needs<'a> {
    Nothing,
    /// The sum is not zero; that it is not negative has to be known already. It is at least one then.
    Natural,
    /// This number is not negative.
    Of(&'a Expr),
}

impl Fact<'_> {
    fn stale(&self, reads: &dyn Fn(&What) -> bool) -> bool {
        matches!(self.needs, Needs::Of(e) if reads(&What::Expr(e)))
    }
}

/// The facts that hold at a point.
#[derive(Clone, Default)]
pub struct Env<'a>(Rc<Vec<Rc<Fact<'a>>>>);

/// More than are of use anywhere; the oldest go first.
const MOST: usize = 48;

impl<'a> Env<'a> {
    pub fn facts(&self) -> impl Iterator<Item = &Fact<'a>> {
        self.0.iter().rev().map(|f| &**f)
    }

    fn push(&mut self, line: Line<'a>, needs: Needs<'a>) {
        if line.terms.is_empty() {
            return;
        }
        let facts = Rc::make_mut(&mut self.0);
        if facts.len() == MOST {
            facts.remove(0);
        }
        facts.push(Rc::new(Fact { line, needs }));
    }

    /// `l - r + by` is not negative.
    pub fn least(&mut self, l: &Line<'a>, r: &Line<'a>, by: i64) {
        let mut line = l.clone().plus(r, -1);
        line.by = line.by.saturating_add(by);
        self.push(line, Needs::Nothing);
    }

    /// `e` is `l / by`: no more than that, unless `l` is negative.
    pub fn divided(&mut self, e: &'a Expr, l: &'a Expr, by: i64) {
        if let (Some(whole), Some(part)) = (Line::of(l), key(e)) {
            self.push(whole.plus(&Line::term(part, e), -by), Needs::Of(l));
        }
    }

    /// Notes that the comparison `test` came out as `truth`.
    pub fn learn(&mut self, test: &'a Expr, truth: bool) {
        match &test.kind {
            ExprKind::Op(name, args) if matches!(name.as_str(), "is_empty" | "str.is_empty") => {
                if let Some(length) = Line::length(&args[0]) {
                    if truth {
                        self.push(Line::default().plus(&length, -1), Needs::Nothing);
                    } else {
                        self.push(Line { by: -1, ..length }, Needs::Nothing);
                    }
                }
            }
            ExprKind::Binary { op, l, r }
                if matches!(l.ty, Type::I32 | Type::I64) && matches!(r.ty, Type::I32 | Type::I64) =>
            {
                let (Some(a), Some(b)) = (Line::of(l), Line::of(r)) else { return };
                match (op, truth) {
                    (BinOp::Lt, true) | (BinOp::Ge, false) => self.least(&b, &a, -1),
                    (BinOp::Le, true) | (BinOp::Gt, false) => self.least(&b, &a, 0),
                    (BinOp::Gt, true) | (BinOp::Le, false) => self.least(&a, &b, -1),
                    (BinOp::Ge, true) | (BinOp::Lt, false) => self.least(&a, &b, 0),
                    (BinOp::Eq, true) | (BinOp::Ne, false) => {
                        self.least(&a, &b, 0);
                        self.least(&b, &a, 0);
                    }
                    (BinOp::Ne, true) | (BinOp::Eq, false) => self.push(a.plus(&b, -1), Needs::Natural),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Drops the facts with a term that `gone` picks.
    pub fn forget(&mut self, gone: &dyn Fn(&Term) -> bool) {
        let known = |f: &Rc<Fact>| {
            let of = match f.needs {
                Needs::Of(e) => gone(&Term { key: "".into(), what: What::Expr(e) }),
                _ => false,
            };
            !of && !f.line.terms.iter().any(|(t, _)| gone(t))
        };
        if !self.0.iter().all(known) {
            Rc::make_mut(&mut self.0).retain(known);
        }
    }

    /// The place `key`, which `reads` finds in other terms, is now `by` more than it was.
    pub fn moved(&mut self, key: &str, by: i64, reads: &dyn Fn(&What) -> bool) {
        self.forget(&|t| *t.key != *key && reads(&t.what));
        // What a fact needs is said of the number before.
        if self.0.iter().any(|f| f.stale(reads)) {
            Rc::make_mut(&mut self.0).retain(|f| !f.stale(reads));
        }
        if self.0.iter().all(|f| f.line.times(key) == 0) {
            return;
        }
        for f in Rc::make_mut(&mut self.0) {
            let times = f.line.times(key);
            if times != 0 {
                let mut line = f.line.clone();
                line.by = line.by.saturating_sub(times.saturating_mul(by));
                *f = Rc::new(Fact { line, needs: f.needs });
            }
        }
    }

    /// The place `e` is `by` more than it was, and so at least that, unless it was negative.
    pub fn stepped(&mut self, e: &'a Expr, by: i64) {
        if by > 0
            && let Some(line) = Line::of(e)
        {
            self.push(Line { by: -by, ..line }, Needs::Of(e));
        }
    }

    /// What holds on both of two ways to a point.
    pub fn meet(&mut self, other: &Env<'a>) {
        if Rc::ptr_eq(&self.0, &other.0) {
            return;
        }
        let there = |f: &Rc<Fact<'a>>| {
            other.0.iter().any(|g| {
                Rc::ptr_eq(f, g)
                    || matches!((f.needs, g.needs), (Needs::Nothing, Needs::Nothing))
                        && f.line.by == g.line.by
                        && f.line.terms.len() == g.line.terms.len()
                        && f.line.terms.iter().all(|(t, n)| g.line.times(&t.key) == *n)
            })
        };
        if !self.0.iter().all(there) {
            Rc::make_mut(&mut self.0).retain(there);
        }
    }
}
