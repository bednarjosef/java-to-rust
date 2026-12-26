//! Which whole numbers are positions and counts: never negative, and used where Rust wants a
//! `usize`. A program that keeps them all in one signed type leaves that open; Rust code that reads
//! `xs[i]` instead of `xs[i as usize]` needs `i` to be a `usize` wherever it goes.
//!
//! A place (a local, a parameter, a field, what a method gives) starts as a candidate and stays one
//! while everything that flows into it is known not to be negative. Of those that stay, the ones
//! are `usize` for which that leaves the fewest conversions.

mod before;
mod floors;
mod masks;
mod sizes;
mod told;

use crate::facts::{Env, Fact, Line, Needs, Shared, What, is_length, key, mentions};
use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::matchers::gives_position;
use crate::specialize::{Closed, MethodKey};
use crate::touches::{Deeds, Touches};
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem::{Discriminant, discriminant};
use std::rc::Rc;

/// What is known about whole numbers by their form, given what is known about places.
///
/// *Natural*: never negative. *Short*: natural and no more than the length of something, or a small
/// constant, so that adding two of them stays in range.
pub trait Numbers {
    /// Whether `e` reads a place that is a `usize`.
    fn is_size(&self, e: &Expr) -> bool;
    fn is_natural(&self, place: &Expr) -> bool;
    fn is_short(&self, place: &Expr) -> bool;

    /// Whether `e` is natural where it stands, and if so, whether it is short.
    fn proved(&self, e: &Expr) -> Option<bool>;

    fn natural(&self, e: &Expr) -> bool {
        self.proved(e).is_some() || self.natural_by_form(e)
    }

    fn natural_by_form(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(n) => *n >= 0,
            ExprKind::Local(_) | ExprKind::Field { .. } | ExprKind::Static { .. } | ExprKind::Call { .. } => {
                self.is_natural(e)
            }
            ExprKind::Cast(inner) => {
                let wide = matches!(plain(&e.ty), Type::I32 | Type::I64);
                let from = plain(&inner.ty);
                wide && matches!(from, Type::Char | Type::U8)
                    || (from == plain(&e.ty) || wide && *from == Type::I32) && self.natural(inner)
            }
            ExprKind::Cond { t, e, .. } => self.natural(t) && self.natural(e),
            ExprKind::Op(name, args) => match name.as_str() {
                name if is_length(name)
                    || crate::missing::searches(name)
                    || gives_position(name)
                    || counts(name)
                    || of_its_own(name) =>
                {
                    true
                }
                "math.max" => args.iter().any(|a| self.natural(a)),
                "math.min" => args.iter().all(|a| self.natural(a)),
                _ => false,
            },
            ExprKind::Binary { op: BinOp::And, l, r } => self.natural(l) || self.natural(r),
            // What is left of a division has the sign of what was divided.
            ExprKind::Binary { op: BinOp::Rem | BinOp::Shr | BinOp::UShr, l, .. } => self.natural(l),
            ExprKind::Binary { op: BinOp::Div, l, r } => self.natural(l) && self.natural(r),
            ExprKind::Binary { op: BinOp::Add, l, r } => self.sum_is_short(l, r),
            _ => false,
        }
    }

    fn short(&self, e: &Expr) -> bool {
        self.proved(e) == Some(true) || self.short_by_form(e)
    }

    fn short_by_form(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(n) => (0..=1 << 24).contains(n),
            ExprKind::Local(_) | ExprKind::Field { .. } | ExprKind::Static { .. } | ExprKind::Call { .. } => {
                self.is_short(e)
            }
            ExprKind::Cast(inner) => {
                let wide = matches!(plain(&e.ty), Type::I32 | Type::I64);
                let from = plain(&inner.ty);
                wide && matches!(from, Type::Char | Type::U8)
                    || (from == plain(&e.ty) || wide && *from == Type::I32) && self.short(inner)
            }
            ExprKind::Cond { t, e, .. } => self.short(t) && self.short(e),
            _ if let Some((l, r)) = floored(e) => self.short(l) && self.natural(r),
            ExprKind::Op(name, args) => match name.as_str() {
                name if is_length(name)
                    || crate::missing::searches(name)
                    || gives_position(name)
                    || counts(name)
                    || of_its_own(name) =>
                {
                    true
                }
                "math.max" => args.iter().all(|a| self.short(a)),
                "math.min" => self.natural(e) && args.iter().any(|a| self.short(a)),
                _ => false,
            },
            ExprKind::Binary { op: BinOp::And, l, r } => self.short(l) || self.short(r),
            ExprKind::Binary { op: BinOp::Rem, l, r } => self.natural(l) && (self.short(l) || self.short(r)),
            ExprKind::Binary { op: BinOp::Div, l, r } => self.short(l) && self.natural(r),
            ExprKind::Binary { op: BinOp::Shr | BinOp::UShr, l, .. } => self.short(l),
            ExprKind::Binary { op: BinOp::Add, l, r } => self.sum_is_short(l, r),
            _ => false,
        }
    }

    fn sum_is_short(&self, l: &Expr, r: &Expr) -> bool {
        self.short(l) && self.short(r)
    }

    /// `e` without the casts around it that leave its number as it is.
    fn bare<'e>(&self, e: &'e Expr) -> &'e Expr {
        match &e.kind {
            ExprKind::Cast(inner)
                if whole(&e.ty)
                    && whole(&inner.ty)
                    && (plain(&e.ty) == plain(&inner.ty)
                        || *plain(&e.ty) == Type::I32 && self.short(inner)) =>
            {
                self.bare(inner)
            }
            _ => e,
        }
    }

    /// Whether `e`, worked out in `usize` with what is not one made one, is the number that the
    /// program works out in 32 bits.
    fn fits(&self, e: &Expr) -> bool {
        let e = self.bare(e);
        match &e.kind {
            ExprKind::Int(n) => (0..1 << 31).contains(n),
            _ if self.is_size(e) => true,
            _ if let Some(e) = widened(e) => self.fits(e),
            // Of two numbers with 32 bits, both have room in 64.
            ExprKind::Binary { op: BinOp::Add | BinOp::Mul, l, r }
                if let (Some(l), Some(r)) = (widened(l), widened(r)) =>
            {
                self.fits(l) && self.fits(r)
            }
            ExprKind::Cond { t, e, .. } => self.fits(t) && self.fits(e),
            _ if let Some((l, r)) = floored(e) => self.fits(l) && self.fits(r),
            ExprKind::Op(name, args) if name == "math.min" || name == "math.max" => {
                args.iter().all(|a| self.fits(a))
            }
            ExprKind::Op(name, args) if name == "rand.below" => self.fits(&args[1]),
            ExprKind::Binary { op: BinOp::Rem | BinOp::Div, l, r } => self.fits(l) && self.fits(r),
            // The one keeps none of the bits that the other has only in `usize`.
            ExprKind::Binary { op: BinOp::And, l, r } => self.fits(l) || self.fits(r),
            // Of what is not negative, both shifts are the same.
            ExprKind::Binary { op: BinOp::Shr | BinOp::UShr, l, r } => {
                self.fits(l) && matches!(r.kind, ExprKind::Int(0..32))
            }
            ExprKind::Binary { op: BinOp::Add, l, r } => {
                self.fits(l) && self.fits(r) && (self.short(l) && self.short(r) || self.proved(e).is_some())
            }
            ExprKind::Binary { op: BinOp::Sub | BinOp::Mul, l, r } => {
                self.fits(l) && self.fits(r) && self.proved(e).is_some()
            }
            ExprKind::Binary { .. } => false,
            _ => self.natural(e),
        }
    }

    /// Whether `e` as an index can be worked out in `usize`: where that gives another number than 32
    /// bits do, neither is an index of anything.
    fn indexes(&self, e: &Expr) -> bool {
        let e = self.bare(e);
        match &e.kind {
            ExprKind::Binary { op: BinOp::Add | BinOp::Sub, l, r } => self.indexes(l) && self.indexes(r),
            ExprKind::Binary { op: BinOp::Mul, l, r } => {
                self.indexes(l) && self.indexes(r) && self.short(l) && self.short(r)
            }
            // Both have the bits of the 32 that they are cut from, and the sign from there on.
            ExprKind::Binary { op: BinOp::And, l, r } => self.indexes(l) || self.indexes(r),
            _ => self.fits(e),
        }
    }

    /// The parts of the bound `e` of `small`, each of which can be worked out in `usize` with one or
    /// two more on both sides: `i <= Math.min(a.length - 1, n)` is `i < a.len().min(n + 1)`.
    fn least_sums<'e>(&self, small: &Expr, e: &'e Expr) -> Option<Vec<Sum<'e>>> {
        let sums = least_of(e)?.into_iter().map(|e| self.sum(e)).collect::<Option<Vec<_>>>()?;
        let above = |s: &Sum| s.minus.is_empty();
        (self.sum(small).is_some_and(|s| above(&s)) && sums.iter().all(above)).then_some(sums)
    }

    /// `e` as `plus - minus + by`, if all of its terms are short.
    fn sum<'e>(&self, e: &'e Expr) -> Option<Sum<'e>> {
        match &e.kind {
            ExprKind::Int(n) if n.unsigned_abs() <= 1 << 24 => Some(Sum { by: *n, ..Sum::default() }),
            ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub), l, r } => {
                let mut a = self.sum(l)?;
                let b = self.sum(r)?;
                if *op == BinOp::Add {
                    a.plus.extend(b.plus);
                    a.minus.extend(b.minus);
                    a.by += b.by;
                } else {
                    a.plus.extend(b.minus);
                    a.minus.extend(b.plus);
                    a.by -= b.by;
                }
                Some(a)
            }
            _ if self.fits(e) && self.short(e) => Some(Sum { plus: vec![e], ..Sum::default() }),
            _ => None,
        }
    }
}

/// The parts of `Math.min(a, Math.min(b, c))`.
pub fn least_of(e: &Expr) -> Option<Vec<&Expr>> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    (name == "math.min").then(|| args.iter().flat_map(|a| least_of(a).unwrap_or(vec![a])).collect())
}

/// Whether the operation counts something, which gives a `usize` in Rust.
pub fn counts(op: &str) -> bool {
    matches!(op, "stream.count" | "list.frequency")
}

/// Whether the operation gives a small number of a kind of its own, which takes a conversion
/// whatever it becomes.
pub fn of_its_own(op: &str) -> bool {
    matches!(op, "enum.ordinal" | "int.bit_count" | "int.trailing_zeros" | "int.leading_zeros")
}

/// `l` and `r` of `Math.max(l - r, 0)`.
pub fn floored(e: &Expr) -> Option<(&Expr, &Expr)> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let ("math.max", [a, b]) = (name.as_str(), &args[..]) else { return None };
    let e = if matches!(a.kind, ExprKind::Int(0)) { b } else { a };
    match &e.kind {
        ExprKind::Binary { op: BinOp::Sub, l, r }
            if [a, b].iter().any(|x| matches!(x.kind, ExprKind::Int(0))) =>
        {
            Some((l, r))
        }
        _ => None,
    }
}

/// The `int` that `(long) i` makes longer.
pub fn widened(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Cast(int) if e.ty == Type::I64 && int.ty == Type::I32 => Some(int),
        _ => None,
    }
}

/// `plus - minus + by`.
#[derive(Default, Debug, Clone)]
pub struct Sum<'e> {
    pub plus: Vec<&'e Expr>,
    pub minus: Vec<&'e Expr>,
    pub by: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    Local(MethodKey, String),
    Field(String, String),
    Static(String, String),
    Return(MethodKey),
    /// The elements of a container, named by its node.
    Elements(u32),
    /// A part of a tuple, named by its node.
    Part(u32, usize),
    /// What a `match` gives.
    Value(ExprId),
}

type Method = Rc<MethodKey>;

enum Flow<'a> {
    Value(Method, &'a Expr),
    /// What a `target op= value` leaves in the target.
    Update(Method, &'a Expr),
    /// It counts down in a `for` that becomes a range, from the first to the second.
    Down(Method, &'a Expr, &'a Expr),
    From(Place),
    /// It is less than this one, or no more.
    Below(Method, &'a Expr),
    /// It ends the program right there if it is negative: it is an index first of all.
    Checked,
    Unknown,
}

#[derive(Default)]
pub struct Positions {
    natural: HashSet<Place>,
    short: HashSet<Place>,
    size: HashSet<Place>,
    /// The expressions that read or set a place that is a `usize`, apart from locals.
    pub sized: Vec<ExprId>,
    /// The positions in a language that counts from the end below zero that may be meant so.
    from_end: HashSet<ExprId>,
    /// The expressions that are natural where they stand, and whether they are short, too.
    proved: HashMap<ExprId, (Discriminant<ExprKind>, bool)>,
    /// The steps of the loops that become ranges which go down.
    ranged: HashSet<ExprId>,
}

impl Positions {
    /// Whether the local or parameter is a `usize`.
    pub fn size(&self, method: &MethodKey, local: &str) -> bool {
        self.size.contains(&Place::Local(method.clone(), local.to_string()))
    }

    /// The containers whose elements are a `usize`, and the tuples of which a part is one: each by
    /// its node, and which of the types in it that is.
    pub fn containers(&self) -> impl Iterator<Item = (u32, usize)> {
        self.size.iter().filter_map(|p| match p {
            Place::Elements(node) => Some((*node, 0)),
            Place::Part(node, i) => Some((*node, *i)),
            _ => None,
        })
    }

    pub fn field(&self, class: &str, name: &str) -> bool {
        self.size.contains(&Place::Field(class.to_string(), name.to_string()))
    }

    pub fn fixed(&self, class: &str, name: &str) -> bool {
        self.size.contains(&Place::Static(class.to_string(), name.to_string()))
    }

    pub fn result(&self, method: &MethodKey) -> bool {
        self.size.contains(&Place::Return(method.clone()))
    }

    pub fn natural(&self, method: &MethodKey, e: &Expr) -> bool {
        place(method, e).is_some_and(|p| self.natural.contains(&p))
    }

    pub fn short(&self, method: &MethodKey, e: &Expr) -> bool {
        place(method, e).is_some_and(|p| self.short.contains(&p))
    }

    /// Whether the position `e` can be one that counts from the end.
    pub fn from_end(&self, e: &Expr) -> bool {
        self.from_end.contains(&e.id)
    }

    /// Whether the loop with this step is a range that goes down.
    pub fn ranged(&self, step: ExprId) -> bool {
        self.ranged.contains(&step)
    }

    /// Whether the tests on the way to `e` say that it is natural, and if so, whether it is short.
    pub fn proved(&self, e: &Expr) -> Option<bool> {
        self.proved.get(&e.id).filter(|p| p.0 == discriminant(&e.kind)).map(|p| p.1)
    }
}

fn place(method: &MethodKey, e: &Expr) -> Option<Place> {
    Some(match &e.kind {
        ExprKind::Local(n) => Place::Local(method.clone(), n.clone()),
        ExprKind::Field { class, name, .. } => Place::Field(class.clone(), name.clone()),
        ExprKind::Static { class, name } => Place::Static(class.clone(), name.clone()),
        _ => return None,
    })
}

/// No limit is known.
const ANY: i128 = i64::MAX as i128 + 1;
/// How long something is, and how often something is counted up, as far as sums and products of
/// them go: no container is so large that twice a position in it has no place in 32 bits.
const LENGTH: i128 = 1 << 15;
const COUNT: i128 = 1 << 20;
/// What a sum of many small numbers comes to at most.
const FAR: i128 = 1 << 28;
/// How often the limit of a place is raised until it is taken to have none.
const ROUNDS: u32 = 80;
/// Two of them, and a little more, stay in range.
const SHORT: i128 = 1 << 29;

fn plain(ty: &Type) -> &Type {
    if let Type::Boxed(t) = ty { t } else { ty }
}

/// A number that is always there.
pub fn is_plain(ty: &Type) -> bool {
    matches!(ty, Type::I32 | Type::I64)
}

pub fn whole(ty: &Type) -> bool {
    matches!(plain(ty), Type::I32 | Type::I64)
}

fn limit(ty: &Type) -> i128 {
    if *plain(ty) == Type::I64 { i64::MAX.into() } else { i32::MAX.into() }
}

struct Find<'a> {
    p: &'a Closed,
    facts: &'a Facts,
    touches: &'a Touches,
    flows: BTreeMap<Place, Vec<Flow<'a>>>,
    /// Places that can be empty, which are never a `usize`.
    wide: HashSet<Place>,
    /// The parameters that some call gives a value.
    given: HashSet<Place>,
    /// Parameters that index something before anything else is done with them, and what methods
    /// give that is never used for more than that.
    indexing: HashSet<Place>,
    /// The expressions that are an index, or that a local gets which is one first of all.
    checked: HashSet<ExprId>,
    /// Those that are not negative in a program that stops when a number leaves its range.
    bounds: HashSet<ExprId>,
    /// What is one less than a size and only ever a mask.
    masks: HashSet<ExprId>,
    /// Whether the program catches failures: it can tell a negative index from a large one.
    caught: bool,
    known: Positions,
    told: told::Told,
    /// The most that each place can be.
    most: HashMap<Place, i128>,
    /// The places that were asked for since this was last emptied.
    asked: RefCell<Vec<Place>>,
    /// What holds where each expression has been worked out.
    envs: HashMap<ExprId, Env<'a>>,
    seen: Vec<(Method, &'a Expr)>,
    targets: Vec<(Method, &'a Expr)>,
    /// Places that are a `usize` only together.
    together: Vec<(Place, Place)>,
    /// Places that something needs as they are.
    fixed: HashSet<Place>,
    // Where the walk stands.
    env: Env<'a>,
    method: Method,
    /// In the body of a function value, whose `return` is not the method's.
    inner: bool,
    matches: Vec<ExprId>,
    /// The parameters of functions that a stream gives its numbers to, and the range that those
    /// are from.
    walked: HashMap<&'a str, (Place, Option<Range<'a>>)>,
}

/// What is still to be looked at while the limits of the places settle.
struct Open {
    /// How often the limit of each place has been raised.
    raised: HashMap<Place, u32>,
    /// The places that each one has a part in.
    readers: HashMap<Place, HashSet<Place>>,
    /// The places whose limits, and whose signs, may be others now.
    limits: BTreeSet<Place>,
    naturals: BTreeSet<Place>,
}

impl Open {
    /// Works something out about `p`, and notes what it depends on.
    fn reading<T>(&mut self, find: &Find, p: &Place, work: impl FnOnce() -> T) -> T {
        find.asked.borrow_mut().clear();
        let out = work();
        for asked in find.asked.borrow_mut().drain(..) {
            self.readers.entry(asked).or_default().insert(p.clone());
        }
        out
    }

    /// What is known of `p` is something else now.
    fn changed(&mut self, p: &Place) {
        if let Some(readers) = self.readers.get(p) {
            self.limits.extend(readers.iter().cloned());
            self.naturals.extend(readers.iter().cloned());
        }
    }
}

/// The view of one method once it is known what holds.
struct Scope<'f, 'a> {
    find: &'f Find<'a>,
    method: &'f MethodKey,
}

impl Numbers for Scope<'_, '_> {
    fn is_size(&self, e: &Expr) -> bool {
        self.find.holder(self.method, e).is_some_and(|p| self.find.known.size.contains(&p))
    }

    fn is_natural(&self, e: &Expr) -> bool {
        self.find.holds(self.method, e, &self.find.known.natural)
    }

    fn is_short(&self, e: &Expr) -> bool {
        self.find.holds(self.method, e, &self.find.known.short)
    }

    fn proved(&self, e: &Expr) -> Option<bool> {
        self.find.known.proved(e)
    }
}

pub fn find(p: &Closed, facts: &Facts) -> Positions {
    let touches = Touches::find(p);
    let mut f = settled(p, facts, &touches);
    f.known.size = sizes::choose(&f, &HashSet::new()).0;
    f.write_told();
    let sized = |(m, e): &(Method, &Expr)| {
        let there = !matches!(e.kind, ExprKind::Local(_))
            && f.holder(m, e).is_some_and(|p| f.known.size.contains(&p));
        there.then_some(e.id)
    };
    f.known.sized = f.seen.iter().chain(&f.targets).filter_map(sized).collect();
    f.known
}

/// The places that would be a `usize` if they held one more: positions that can be the one before the
/// first. Those that are such only together are one group.
pub struct Before {
    pub groups: Vec<BTreeSet<Place>>,
    /// The numbers that are so small that some more is none that does not fit.
    pub short: HashSet<ExprId>,
}

pub fn before_first(p: &Closed, facts: &Facts) -> Before {
    let touches = Touches::find(p);
    let mut f = settled(p, facts, &touches);
    f.known.size = sizes::choose(&f, &HashSet::new()).0;
    let groups = f.before_first();
    let mut short = HashSet::new();
    if !groups.is_empty() {
        let small = f.seen.iter().filter(|(m, e)| Scope { find: &f, method: m }.short(e));
        short.extend(small.map(|(_, e)| e.id));
    }
    Before { groups, short }
}

/// The locals that are not a `usize`, where they are read: the places where nothing negative can be
/// in them, and those where something is found by them.
#[derive(Default)]
pub struct Reads {
    pub natural: HashSet<ExprId>,
    pub finds: HashSet<ExprId>,
}

/// The differences that can end at zero, by the local that would never be negative then.
pub fn floors(p: &Closed, facts: &Facts) -> Vec<(Place, Vec<ExprId>)> {
    settled(p, facts, &Touches::find(p)).floors()
}

pub fn reads(p: &Closed, facts: &Facts) -> Reads {
    let touches = Touches::find(p);
    let mut f = settled(p, facts, &touches);
    f.known.size = sizes::choose(&f, &HashSet::new()).0;
    let mut out = Reads::default();
    f.found_by(&mut |m, e| {
        if matches!(e.kind, ExprKind::Local(_)) && is_plain(&e.ty) && !f.known.size(m, name_of(e)) {
            out.finds.insert(e.id);
        }
    });
    for (m, e) in &f.seen {
        if matches!(e.kind, ExprKind::Local(_)) && is_plain(&e.ty) && f.natural(m, e, true) {
            out.natural.insert(e.id);
        }
    }
    out
}

fn name_of(e: &Expr) -> &str {
    if let ExprKind::Local(n) = &e.kind { n } else { "" }
}

/// What stands next to a place.
#[derive(Clone, Copy, Default)]
pub struct Weight {
    pub is_size: bool,
    pub conversions: u32,
    /// `n + 1`, and `n - 1`.
    pub constants: u32,
}

/// Which of the places are a `usize`, and what stands next to each.
pub fn weighed(p: &Closed, facts: &Facts, places: &HashSet<Place>) -> HashMap<Place, Weight> {
    let touches = Touches::find(p);
    let f = settled(p, facts, &touches);
    let (sizes, costs) = sizes::choose(&f, places);
    let weight = |p: &Place| Weight {
        is_size: sizes.contains(p),
        conversions: costs.get(p).copied().unwrap_or(0),
        constants: f.constants(p),
    };
    let mut out: HashMap<Place, Weight> = places.iter().map(|p| (p.clone(), weight(p))).collect();
    for (m, method) in &p.methods {
        let mut count = |e: &Expr| {
            if let ExprKind::Binary { op: BinOp::Add | BinOp::Sub, l, r } = &e.kind
                && matches!(r.kind, ExprKind::Int(_))
            {
                let mut one = |e: &Expr| {
                    if let Some(w) = place(m, e).and_then(|p| out.get_mut(&p)) {
                        w.constants += 1;
                    }
                };
                walk_expr(l, &mut one, &mut |_| {});
            }
        };
        walk(method.body.as_deref().unwrap_or_default(), &mut count, &mut |_| {});
    }
    out
}

/// All that is known but which places are a `usize`.
fn settled<'a>(p: &'a Closed, facts: &'a Facts, touches: &'a Touches) -> Find<'a> {
    let mut f = Find {
        p,
        facts,
        touches,
        flows: BTreeMap::new(),
        wide: HashSet::new(),
        given: HashSet::new(),
        indexing: HashSet::new(),
        checked: HashSet::new(),
        bounds: HashSet::new(),
        masks: HashSet::new(),
        caught: false,
        known: Positions::default(),
        told: told::Told::asked(),
        most: HashMap::new(),
        asked: RefCell::default(),
        envs: HashMap::new(),
        seen: Vec::new(),
        targets: Vec::new(),
        together: Vec::new(),
        fixed: HashSet::new(),
        env: Env::default(),
        method: Rc::new(MethodKey::default()),
        inner: true,
        matches: Vec::new(),
        walked: HashMap::new(),
    };
    // Where failures are caught, the program can tell a negative index from one that is too large.
    let caught = crate::tidy::caught(p);
    f.caught = ["ArrayIndex", "Index", "TextIndex"].iter().any(|k| caught.contains(k));
    for (k, m) in p.methods.iter().filter(|_| !f.caught) {
        let body = m.body.as_deref().unwrap_or_default();
        let first = m.params.iter().filter(|x| {
            is_plain(&x.ty) && indexes_first(body, &|e| matches!(&e.kind, ExprKind::Local(n) if *n == x.name))
        });
        f.indexing.extend(first.map(|x| Place::Local(k.clone(), x.name.clone())));
    }
    for s in &p.statics {
        if let Some(e) = &s.init {
            f.enter((s.class.clone(), format!("static {}", s.name)), true);
            f.expr(e);
            f.flow(Place::Static(s.class.clone(), s.name.clone()), &s.ty, f.value(e));
        }
    }
    for (name, c) in &p.classes {
        for k in &c.constants {
            f.enter((name.clone(), format!("constant {}", k.name)), true);
            k.args.iter().for_each(|a| f.expr(a));
            f.arguments(&(name.clone(), k.ctor.clone()), &k.args);
        }
    }
    for (k, m) in &p.methods {
        f.enter(k.clone(), false);
        f.block(m.body.as_deref().unwrap_or_default());
    }
    // What a function value or the library calls gets anything.
    for (k, m) in &p.methods {
        for x in &m.params {
            let place = Place::Local(k.clone(), x.name.clone());
            if !f.given.contains(&place) {
                let flow = if f.indexing.contains(&place) { Flow::Checked } else { Flow::Unknown };
                f.flow(place, &x.ty, flow);
            }
        }
    }
    f.find_results();
    f.bounds = crate::bounds::find(p);
    if !f.caught {
        f.find_masks();
    }
    f.settle();
    f.known.from_end = f.from_end();
    f
}

impl<'a> Find<'a> {
    fn targets(&self, class: &str, method: &str, direct: bool) -> Vec<MethodKey> {
        if direct {
            return vec![(class.to_string(), method.to_string())];
        }
        self.p.targets(class, method).into_iter().map(|(_, owner)| (owner, method.to_string())).collect()
    }

    fn enter(&mut self, method: MethodKey, inner: bool) {
        self.method = Rc::new(method);
        self.inner = inner;
        self.env = Env::default();
    }

    fn flow(&mut self, to: Place, ty: &Type, flow: Flow<'a>) {
        if whole(ty) {
            if matches!(ty, Type::Boxed(_)) {
                self.wide.insert(to.clone());
            }
            self.flows.entry(to).or_default().push(flow);
        }
    }

    fn local(&self, name: &str) -> Place {
        Place::Local((*self.method).clone(), name.to_string())
    }

    fn value(&self, e: &'a Expr) -> Flow<'a> {
        Flow::Value(self.method.clone(), e)
    }

    /// A local that gets its value in a way that says nothing about it.
    fn unknown(&mut self, name: &str, ty: &Type) {
        self.flow(self.local(name), ty, Flow::Unknown);
    }

    fn pattern(&mut self, p: &Pat) {
        match p {
            Pat::Type { class, bind: Some(n) } => {
                self.unknown(n, class);
                self.unknown(n, &Type::I32);
            }
            Pat::Record { subs, .. } => subs.iter().for_each(|p| self.pattern(p)),
            _ => {}
        }
    }

    fn arguments(&mut self, to: &MethodKey, args: &'a [Expr]) {
        let Some(m) = self.p.methods.get(to) else { return };
        for (a, p) in args.iter().zip(&m.params) {
            let place = Place::Local(to.clone(), p.name.clone());
            self.given.insert(place.clone());
            let flow = if self.indexing.contains(&place) { Flow::Checked } else { self.value(a) };
            self.flow(place, &p.ty, flow);
        }
    }

    /// The place of the elements of the container `e`, and what they are, if they are whole numbers.
    fn elements(&self, e: &Expr) -> Option<(Place, Type)> {
        let mut ty = self.facts.exprs.get(e.id as usize).copied().flatten()?;
        while *self.facts.shape(ty) == Shape::Opt {
            ty = self.facts.arg(ty, 0);
        }
        if !matches!(
            self.facts.shape(ty),
            Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Stream
        ) {
            return None;
        }
        let node = self.facts.root(ty.node);
        match self.facts.shape(self.facts.arg(ty, 0)) {
            Shape::Prim(t) if whole(t) => Some((Place::Elements(self.facts.first_alike(node)), t.clone())),
            _ => None,
        }
    }

    /// The place of the part `i` of the tuple of type `ty`, if that is a whole number.
    fn part(&self, ty: Ty, i: usize) -> Option<(Place, Type)> {
        if *self.facts.shape(ty) != Shape::Entry {
            return None;
        }
        match self.facts.shape(*self.facts.node(ty).args.get(i)?) {
            Shape::Prim(t) if whole(t) => Some((Place::Part(self.facts.root(ty.node), i), t.clone())),
            _ => None,
        }
    }

    /// The place of the keys, or of the values, of a map, if they are whole numbers.
    fn of_map(&self, map: &Expr, i: usize) -> Option<(Place, Type)> {
        let ty = self.type_of(map)?;
        let node = self.facts.node(ty);
        if node.shape != Shape::Map {
            return None;
        }
        match self.facts.shape(*node.args.get(i)?) {
            Shape::Prim(t) if whole(t) => Some((Place::Part(self.facts.root(ty.node), i), t.clone())),
            _ => None,
        }
    }

    /// Two tuples are compared, or a tuple is looked for among others: they are of one type.
    fn compared(&mut self, a: Ty, b: Ty) {
        if *self.facts.shape(a) == Shape::Entry && self.facts.root(a.node) != self.facts.root(b.node) {
            self.fix_tuples(a);
            self.fix_tuples(b);
        }
    }

    fn type_of(&self, e: &Expr) -> Option<Ty> {
        self.facts.exprs.get(e.id as usize).copied().flatten()
    }

    // ---- what flows where, and what is known on the way

    /// Whether the end is reached.
    fn block(&mut self, body: &'a [Stmt]) -> bool {
        let mut goes = true;
        for (i, s) in body.iter().enumerate() {
            let rest = &body[i + 1..];
            let checked = match &s.kind {
                _ if self.caught => None,
                StmtKind::Let { name, ty: Type::I32 | Type::I64, init: Some(e) } => {
                    indexes_first(rest, &|x| matches!(&x.kind, ExprKind::Local(n) if n == name))
                        .then_some(e.id)
                }
                // `top--; return cells[top];`
                StmtKind::Expr(e) => match &e.kind {
                    ExprKind::Update { target, .. } if own_place(target) => {
                        indexes_first(rest, &|x| same_own(x, target)).then_some(e.id)
                    }
                    _ => None,
                },
                _ => None,
            };
            self.checked.extend(checked);
            goes = self.stmt(s) && goes;
        }
        goes
    }

    fn stmt(&mut self, s: &'a Stmt) -> bool {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                if let Some(e) = init {
                    self.expr(e);
                    let flow = if self.checked.contains(&e.id) { Flow::Checked } else { self.value(e) };
                    self.flow(self.local(name), ty, flow);
                    self.gets(name, e);
                    if let ExprKind::Op(op, _) = &e.kind
                        && (op.starts_with("deque.") || op == "list.remove_last")
                        && let Some(from) = self.place(e)
                    {
                        self.together.push((self.local(name), from));
                    }
                }
            }
            StmtKind::Expr(e) => {
                self.expr(e);
                return !matches!(&e.kind, ExprKind::Op(name, _) if name == "sys.exit");
            }
            StmtKind::If { c, t, e } => {
                self.expr(c);
                let no = self.learnt(self.env.clone(), c, false);
                self.learn(c, true);
                let first = self.block(t);
                let then = std::mem::replace(&mut self.env, no);
                let second = self.block(e);
                if first && second {
                    self.env.meet(&then);
                } else if first {
                    self.env = then;
                }
                return first || second;
            }
            StmtKind::Loop { .. } => return self.repeated(s, None),
            StmtKind::Each { name, ty, over, body, .. } => {
                self.expr(over);
                self.forget(&self.changes(body));
                let after = self.env.clone();
                match (&over.kind, self.elements(over)) {
                    (ExprKind::Items(items), _) => {
                        items.iter().for_each(|i| self.flow(self.local(name), ty, self.value(i)));
                    }
                    (_, Some((place, _))) => {
                        self.together.push((self.local(name), place.clone()));
                        self.flow(self.local(name), ty, Flow::From(place));
                    }
                    _ => self.unknown(name, ty),
                }
                self.env.forget(&|t| t.what.mentions(name));
                self.block(body);
                self.env = after;
            }
            StmtKind::Block(b) => return self.counts(b),
            StmtKind::Labeled { label, body } => {
                self.forget(&self.changes(body));
                let after = self.env.clone();
                let goes = self.block(body);
                if leaves(body, Some(label), false) {
                    self.env = after;
                    return true;
                }
                return goes;
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.expr(e);
                    if !self.inner {
                        let ty = self.p.methods[&*self.method].ret.clone();
                        self.flow(Place::Return((*self.method).clone()), &ty, self.value(e));
                    }
                }
                return false;
            }
            StmtKind::Yield(e) => {
                self.expr(e);
                if let Some(id) = self.matches.last() {
                    self.flow(Place::Value(*id), &e.ty, self.value(e));
                }
                return false;
            }
            StmtKind::Throw(e) => {
                self.expr(e);
                return false;
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => return false,
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    self.expr(&r.init);
                }
                let mut all = self.changes(body);
                self.forget(&all);
                let after = self.env.clone();
                self.block(body);
                resources.iter().for_each(|r| self.expr(&r.close));
                for c in catches {
                    self.env = after.clone();
                    self.block(&c.body);
                    self.gather(&c.body, &mut all);
                }
                self.env = after;
                self.forget(&all);
                self.block(last);
            }
            StmtKind::Construct { on, ctor, args } => {
                args.iter().for_each(|a| self.expr(a));
                if let Type::Class(c, _) = on {
                    self.arguments(&(c.clone(), ctor.clone()), args);
                }
                self.env = Env::default();
            }
            StmtKind::Fields => {}
        }
        true
    }

    fn learn(&mut self, test: &'a Expr, truth: bool) {
        let env = std::mem::take(&mut self.env);
        self.env = self.learnt(env, test, truth);
    }

    /// What holds once `test` came out as `truth`.
    fn learnt(&self, mut env: Env<'a>, test: &'a Expr, truth: bool) -> Env<'a> {
        match &test.kind {
            ExprKind::Logic { and, l, r } if *and == truth => {
                env = self.learnt(env, l, truth);
                // What the second part changes is not what the first has looked at.
                let mut changes = self.nothing();
                self.look(r, &mut changes);
                if !changes.none() {
                    env.forget(&|t| changes.touch(&t.what));
                }
                self.learnt(env, r, truth)
            }
            ExprKind::Unary { op: UnOp::Not, e } => self.learnt(env, e, !truth),
            // `isEmpty()`, which is `size == 0`.
            ExprKind::Call { class, method, recv: Some(on), args, direct, .. }
                if args.is_empty() && matches!(on.kind, ExprKind::This) =>
            {
                let says = match &self.targets(class, method, *direct)[..] {
                    [one] => self.p.methods.get(one).and_then(|m| m.body.as_deref()),
                    _ => None,
                };
                match says {
                    Some([Stmt { kind: StmtKind::Return(Some(e)), .. }])
                        if !matches!(e.kind, ExprKind::Call { .. }) && crate::infer::pure(e) =>
                    {
                        self.learnt(env, e, truth)
                    }
                    _ => env,
                }
            }
            _ => {
                env.learn(test, truth);
                env
            }
        }
    }

    /// Notes that the local now has the value `e`.
    fn gets(&mut self, name: &'a str, e: &'a Expr) {
        self.env.forget(&|t| t.what.mentions(name));
        if !whole(&e.ty) || mentions(e, name) {
            return;
        }
        let local = Line::local(name);
        if let Some(line) = Line::of(e) {
            self.env.least(&local, &line, 0);
            self.env.least(&line, &local, 0);
        }
        if let ExprKind::Op(op, args) = &e.kind
            && let Some(least) = match op.as_str() {
                "math.min" => Some(true),
                "math.max" => Some(false),
                _ => None,
            }
        {
            for line in args.iter().filter_map(Line::of) {
                if least {
                    self.env.least(&line, &local, 0);
                } else {
                    self.env.least(&local, &line, 0);
                }
            }
        }
    }

    fn counts(&mut self, b: &'a [Stmt]) -> bool {
        let Some(c) = counted(b) else { return self.block(b) };
        // `for (int i = a; i >= 0; i--)`, which becomes a range: all that is seen of `i` is in it.
        if !c.up && self.steady(&c) {
            self.known.ranged.insert(c.step);
            self.expr(c.start);
            self.flow(self.local(c.name), &c.start.ty, Flow::Down(self.method.clone(), c.start, c.bound));
            self.gets(c.name, c.start);
        } else {
            self.stmt(&b[0]);
        }
        self.repeated(&b[1], Some((c.name, c.start, c.up)))
    }

    /// Whether the bound of the loop is the same each time that it is asked for.
    fn steady(&self, c: &Counted) -> bool {
        fn calm(e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Int(_) | ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
                ExprKind::Field { obj: e, .. } | ExprKind::Cast(e) => calm(e),
                ExprKind::Index { array, index } => calm(array) && calm(index),
                ExprKind::Op(name, args) if is_length(name) => calm(&args[0]),
                ExprKind::Binary { op: BinOp::Add | BinOp::Sub, l, r } => calm(l) && calm(r),
                _ => false,
            }
        }
        let start = [Stmt { line: c.start.line, kind: StmtKind::Expr(c.start.clone()) }];
        let mut assigned = false;
        walk_expr(
            c.bound,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind {
                    let assigns = |body: &[Stmt]| crate::specialize::assigns(body, n);
                    assigned |= assigns(c.body) || assigns(&start);
                }
            },
            &mut |_| {},
        );
        let changes = |body: &[Stmt]| self.touches.changes(self.p, body, c.bound);
        calm(c.bound) && !assigned && !changes(c.body) && !changes(&start)
    }

    /// `counter`: a local that a loop counts with, where it starts, and whether it goes up.
    fn repeated(&mut self, s: &'a Stmt, counter: Option<(&'a str, &'a Expr, bool)>) -> bool {
        let StmtKind::Loop { label, cond, update, body, after } = &s.kind else { unreachable!("a loop") };
        let label = label.as_deref();
        let cond = cond.as_ref().filter(|c| !matches!(c.kind, ExprKind::Bool(true)));
        let mut inside = self.changes(body);
        let mut again = self.changes(update);
        cond.into_iter().for_each(|c| self.look(c, &mut again));
        let first = counter.and_then(|(name, start, up)| {
            let start = Line::of(start)?;
            let steady = |c: &Changes| !start.terms.iter().any(|(t, _)| c.touch(&t.what));
            (steady(&inside) && steady(&again)).then_some((name, start, up))
        });
        self.forget(&inside);
        self.forget(&again);
        if let Some((name, start, up)) = first {
            let counter = Line::local(name);
            if up {
                self.env.least(&counter, &start, 0);
            } else {
                self.env.least(&start, &counter, 0);
            }
        }
        let before = self.env.clone();
        let mut out = before.clone();
        if !after {
            if let Some(c) = cond {
                self.expr(c);
                out = self.learnt(self.env.clone(), c, false);
                self.learn(c, true);
            }
            let head = self.env.clone();
            self.block(body);
            if leaves(body, label, true) {
                self.env = head;
                self.forget(&inside);
            }
            self.block(update);
        } else {
            self.block(body);
            if leaves(body, label, true) {
                self.env = before.clone();
            }
            if let Some(c) = cond {
                self.expr(c);
                out = self.learnt(self.env.clone(), c, false);
            }
        }
        let stops = leaves(body, label, false);
        inside.locals.clear();
        self.env = if stops { before } else { out };
        stops || cond.is_some()
    }

    fn forget(&mut self, changes: &Changes) {
        if !changes.none() {
            self.env.forget(&|t| changes.touch(&t.what));
        }
    }

    fn nothing(&self) -> Changes<'a> {
        Changes {
            facts: self.facts,
            locals: HashSet::new(),
            places: HashSet::new(),
            calls: Vec::new(),
            containers: HashSet::new(),
            elements: false,
            any: false,
        }
    }

    fn changes(&self, body: &'a [Stmt]) -> Changes<'a> {
        let mut out = self.nothing();
        self.gather(body, &mut out);
        out
    }

    fn gather(&self, body: &'a [Stmt], out: &mut Changes<'a>) {
        walk(body, &mut |e| self.one(e, out), &mut |_| {});
    }

    fn look(&self, e: &'a Expr, out: &mut Changes<'a>) {
        walk_expr(e, &mut |e| self.one(e, out), &mut |_| {});
    }

    /// Adds what `e` itself changes, its parts aside.
    fn one(&self, e: &'a Expr, out: &mut Changes<'a>) {
        match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Local(n) => {
                    out.locals.insert(n);
                }
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    out.places.insert((class, name));
                }
                ExprKind::Index { array, .. } => match container(self.facts, array) {
                    Some(node) => drop(out.containers.insert(node)),
                    None => out.elements = true,
                },
                _ => out.elements = true,
            },
            ExprKind::Call { class, method, direct, args, .. } => {
                for to in self.targets(class, method, *direct) {
                    out.calls.extend(self.touches.of(&to));
                }
                out.calls.extend(self.touches.handed(args));
            }
            ExprKind::New { ctor, args } => {
                out.calls.extend(self.touches.handed(args));
                if let Type::Class(c, _) = &e.ty {
                    out.calls.extend(self.touches.of(&(c.clone(), ctor.clone())));
                }
            }
            ExprKind::Op(name, args) => {
                const APART: [&str; 5] = ["out.", "err.", "input.", "rand.", "sys."];
                let changed = match name.as_str() {
                    "array.copy" => args.get(2),
                    _ if crate::touches::reads(name) || APART.iter().any(|a| name.starts_with(a)) => None,
                    _ => args.first().filter(|a| !a.ty.is_prim()),
                };
                match changed.map(|a| container(self.facts, a)) {
                    Some(Some(node)) => drop(out.containers.insert(node)),
                    Some(None) => out.elements = true,
                    None => {}
                }
                out.any |= name == "call" || args.iter().any(|a| matches!(a.ty, Type::Fn(..)));
            }
            _ => {}
        }
    }

    /// Notes what holds where `e` has been worked out.
    fn note(&mut self, e: &'a Expr) {
        if whole(&e.ty) && !matches!(e.kind, ExprKind::Int(_)) {
            self.envs.insert(e.id, self.env.clone());
            self.seen.push((self.method.clone(), e));
        }
    }

    /// Forgets what `e` itself changes.
    fn after(&mut self, e: &'a Expr) {
        let mut changes = self.nothing();
        self.one(e, &mut changes);
        self.forget(&changes);
    }

    fn expr(&mut self, e: &'a Expr) {
        self.check_index(e);
        match &e.kind {
            ExprKind::Logic { and, l, r } => {
                self.expr(l);
                let after = self.env.clone();
                self.learn(l, *and);
                self.expr(r);
                self.env.meet(&after);
                return;
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let no = self.learnt(self.env.clone(), c, false);
                self.learn(c, true);
                self.expr(t);
                let yes = std::mem::replace(&mut self.env, no);
                self.expr(other);
                self.env.meet(&yes);
                return self.note(e);
            }
            ExprKind::Lambda { params, body, .. } => {
                let env = self.env.clone();
                let inner = std::mem::replace(&mut self.inner, true);
                let matches = std::mem::take(&mut self.matches);
                // What a stream calls runs right there, and again; other functions run any time.
                if params.first().is_some_and(|p| self.walked.contains_key(&*p.name)) {
                    self.forget(&self.changes(body));
                } else {
                    self.env = Env::default();
                }
                for p in params {
                    match self.walked.remove(&*p.name) {
                        Some((from, range)) => self.walk_through(p, from, range, body),
                        None => self.unknown(&p.name, &p.ty),
                    }
                }
                self.block(body);
                (self.env, self.inner, self.matches) = (env, inner, matches);
                return self.forget(&self.changes(body));
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject);
                let before = self.env.clone();
                let mut all = self.nothing();
                self.matches.push(e.id);
                for a in arms {
                    self.env = before.clone();
                    a.pats.iter().for_each(|p| self.pattern(p));
                    if let Some(g) = &a.guard {
                        self.expr(g);
                        self.learn(g, true);
                        self.look(g, &mut all);
                    }
                    self.block(&a.body);
                    self.gather(&a.body, &mut all);
                }
                self.matches.pop();
                self.env = before;
                self.forget(&all);
                return self.note(e);
            }
            ExprKind::Assign { target, value } => {
                self.parts(target);
                self.targets.push((self.method.clone(), target));
                self.expr(value);
                if let Some(to) = self.place(target) {
                    // What a constructor only hands on is given to the field itself.
                    if let (ExprKind::Field { obj, .. }, ExprKind::Local(n)) = (&target.kind, &value.kind)
                        && matches!(obj.kind, ExprKind::This)
                        && self.p.methods.get(&*self.method).is_some_and(|m| m.kind == MethodKind::Ctor)
                    {
                        self.together.push((to.clone(), self.local(n)));
                    }
                    self.flow(to, &target.ty, self.value(value));
                }
                self.after(e);
                match &target.kind {
                    ExprKind::Local(n) => self.gets(n, value),
                    ExprKind::Index { array, index } => self.inside(array, index),
                    _ => {}
                }
                return self.note(e);
            }
            ExprKind::Update { target, op, value, .. } => {
                self.parts(target);
                self.note(target);
                self.expr(value);
                self.note(e);
                if let Some(to) = self.place(target)
                    && !self.known.ranged.contains(&e.id)
                {
                    self.flow(to, &target.ty, Flow::Update(self.method.clone(), e));
                }
                let by = match (op, &value.kind) {
                    (BinOp::Add, ExprKind::Int(n)) => Some(*n),
                    (BinOp::Sub, ExprKind::Int(n)) => n.checked_neg(),
                    _ => None,
                };
                return match by.and_then(|by| Some((by, key(target)?))) {
                    Some((by, key)) => {
                        let mut changes = self.nothing();
                        self.one(e, &mut changes);
                        self.env.moved(&key, by, &|what| changes.touch(what));
                        self.env.stepped(target, by);
                    }
                    None => self.after(e),
                };
            }
            ExprKind::Op(name, args) if name.starts_with("stream.") => self.walks(name, args),
            _ => {}
        }
        self.parts(e);
        match &e.kind {
            ExprKind::Index { array, index } => self.inside(array, index),
            ExprKind::Call { class, method, args, direct, .. } => {
                for to in self.targets(class, method, *direct) {
                    self.arguments(&to, args);
                }
            }
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    self.arguments(&(c.clone(), ctor.clone()), args);
                }
            }
            ExprKind::Items(items) => {
                if let Some((place, ty)) = self.elements(e) {
                    items.iter().for_each(|i| self.flow(place.clone(), &ty, self.value(i)));
                }
            }
            ExprKind::Op(name, args) => {
                for (i, a) in args.iter().enumerate() {
                    if !takes_sizes(name, i) {
                        self.fix(a);
                    }
                }
                self.operation(e, name, args)
            }
            ExprKind::Cast(inner) | ExprKind::Is { e: inner, .. } => {
                self.fix(inner);
                self.fix_maps(inner);
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                if let (Some(a), Some(b)) = (self.type_of(l), self.type_of(r)) {
                    self.compared(a, b);
                }
            }
            ExprKind::Binary { op: BinOp::Div, l, r } if whole(&e.ty) => {
                if let ExprKind::Int(by @ 2..=1024) = r.kind {
                    self.env.divided(e, l, by);
                }
            }
            ExprKind::Binary { op: BinOp::Shr | BinOp::UShr, l, r } if whole(&e.ty) => {
                if let ExprKind::Int(by @ 1..=10) = r.kind {
                    self.env.divided(e, l, 1 << by);
                }
            }
            _ => {}
        }
        self.after(e);
        self.note(e);
    }

    /// Notes which functions the numbers of a stream are given to.
    fn walks(&mut self, name: &str, args: &'a [Expr]) {
        let [items, f, ..] = args else { return };
        if !hands_on(name) {
            return;
        }
        let Some((place, _)) = self.elements(items) else { return };
        let f = match &f.kind {
            ExprKind::Op(by, args) if by == "cmp.by" => &args[0],
            _ => f,
        };
        if let ExprKind::Lambda { params, .. } = &f.kind {
            for p in params {
                self.walked.insert(&p.name, (place.clone(), range(items)));
            }
        }
    }

    /// Each number of a stream becomes the parameter.
    fn walk_through(&mut self, p: &'a Param, from: Place, range: Option<Range<'a>>, body: &'a [Stmt]) {
        self.together.push((self.local(&p.name), from.clone()));
        self.flow(self.local(&p.name), &p.ty, Flow::From(from));
        self.env.forget(&|t| t.what.mentions(&p.name));
        let Some(range) = range else { return };
        let changes = self.changes(body);
        let line = |e| Line::of(e).filter(|l| !l.terms.iter().any(|(t, _)| changes.touch(&t.what)));
        let (first, last, one) = (line(range.first), line(range.last), Line::local(&p.name));
        if let Some(first) = first {
            self.env.least(&one, &first, 0);
        }
        if let Some(last) = last {
            self.env.least(&last, &one, -i64::from(!range.closed));
        }
    }

    fn parts(&mut self, e: &'a Expr) {
        self.check_index(e);
        let mut parts = Vec::new();
        children(e, &mut |x| parts.push(x), &mut |_| {});
        parts.into_iter().for_each(|x| self.expr(x));
    }

    /// Notes the index that `e` reads or sets an element at.
    fn check_index(&mut self, e: &Expr) {
        if let Some((_, index)) = index_in(e)
            && !self.caught
        {
            self.checked.insert(index.id);
        }
    }

    /// The program goes on only if `index` is one of the container.
    fn inside(&mut self, container: &'a Expr, index: &'a Expr) {
        if let Some(at) = Line::of(index) {
            self.env.least(&at, &Line::default(), 0);
            if let Some(length) = Line::length(container) {
                self.env.least(&length, &at, -1);
            }
        }
    }

    /// What an operation of the library puts into containers.
    fn operation(&mut self, e: &'a Expr, name: &str, args: &'a [Expr]) {
        if name == "stream.counted" {
            let of = self.type_of(e).map(|ty| self.facts.arg(ty, 0));
            if let Some((place, ty)) = of.and_then(|of| self.part(of, 0)) {
                let short = matches!(args[1].kind, ExprKind::Int(n) if (0..1024).contains(&n));
                self.flow(place, &ty, if short { Flow::Checked } else { Flow::Unknown });
            }
            if let Some((place, ty)) = of.and_then(|of| self.part(of, 1)) {
                self.flow(place, &ty, Flow::Unknown);
            }
            return;
        }
        if name == "tuple.new" {
            for (i, a) in args.iter().enumerate() {
                if let Some((place, ty)) = self.type_of(e).and_then(|of| self.part(of, i)) {
                    self.flow(place, &ty, self.value(a));
                }
            }
            return;
        }
        if !carries(name) {
            for x in args.iter().chain([e]) {
                if let Some(ty) = self.type_of(x) {
                    self.fix_tuples(ty);
                }
            }
        }
        if !keeps_maps(name) {
            args.iter().chain([e]).for_each(|x| self.fix_maps(x));
        }
        if let Some((key, value)) = in_map(name) {
            for (i, at) in [(0, Some(key)), (1, value)] {
                if let Some((place, ty)) = self.of_map(&args[0], i)
                    && let Some(at) = at
                {
                    self.flow(place, &ty, self.value(&args[at]));
                }
            }
        }
        // What a map shows of itself is what is in it.
        let shown = match name {
            "map.keys" => vec![(0, self.elements(e))],
            "map.values" => vec![(1, self.elements(e))],
            "map.entries" => {
                let of = |i| self.part(self.facts.arg(self.type_of(e)?, 0), i);
                vec![(0, of(0)), (1, of(1))]
            }
            _ => Vec::new(),
        };
        let is_view = !shown.is_empty();
        for (i, view) in shown {
            if let (Some((map, ty)), Some((view, _))) = (self.of_map(&args[0], i), view) {
                self.flow(map.clone(), &ty, Flow::From(view.clone()));
                self.flow(view.clone(), &ty, Flow::From(map.clone()));
                self.together.push((map, view));
            }
        }
        if name == "entry.set"
            && let Some((place, ty)) = self.type_of(&args[0]).and_then(|of| self.part(of, 1))
        {
            self.flow(place, &ty, self.value(&args[1]));
        }
        if is_view {
            return;
        }
        if carries(name)
            && let [of, one, ..] = args
            && let (Some(of), Some(one)) = (self.type_of(of), self.type_of(one))
        {
            let within = if name == "equals" { Some(of) } else { self.facts.node(of).args.first().copied() };
            if let Some(within) = within
                && *self.facts.shape(within) == Shape::Entry
            {
                self.compared(one, within);
            }
        }
        if matches!(name, "list.get" | "list.set" | "str.char_at") {
            self.inside(&args[0], &args[1]);
        }
        if let Some(added) = added(name) {
            if let Some((place, ty)) = self.elements(&args[0]) {
                self.flow(place, &ty, self.value(&args[added]));
            }
            return;
        }
        let from = |n: usize| self.elements(&args[n]).map_or(Flow::Unknown, |(p, _)| Flow::From(p));
        let (to, flows) = match name {
            _ if let Some(r) = range(e) => {
                (e, vec![self.value(r.first), Flow::Below(self.method.clone(), r.last)])
            }
            // The same stream still.
            _ if same_stream(name) => return,
            "array.copy" => (&args[2], vec![from(0)]),
            "add_all" => (&args[0], vec![from(1)]),
            "array.copy_of" | "array.copy_range" | "array.clone" | "list.copy" | "list.frozen_copy"
            | "stream.to_array" => (e, vec![from(0)]),
            "list.of" | "set.of" | "array.to_list" => (e, args.iter().map(|a| self.value(a)).collect()),
            _ if name.contains(".new") || matches!(name, "array.empty" | "list.sized") => return,
            _ => {
                // What was in a container is still what it was there.
                let there = takes_element(name) || gives_value(name) || name.starts_with("entry.");
                if let Some((to, ty)) = self.elements(e).filter(|_| !there) {
                    self.flow(to, &ty, Flow::Unknown);
                }
                match args.first() {
                    Some(a) if !keeps_elements(name) => (a, vec![Flow::Unknown]),
                    _ => return,
                }
            }
        };
        if let Some((to, ty)) = self.elements(to) {
            // What is copied as a whole has the type that it had.
            let whole = ["array.copy", "array.copy_of", "array.copy_range", "array.clone", "stream.to_array"];
            let from = whole.contains(&name).then(|| self.elements(&args[0])).flatten();
            self.together.extend(from.map(|(from, _)| (to.clone(), from)));
            flows.into_iter().for_each(|f| self.flow(to.clone(), &ty, f));
        }
    }

    /// The place whose value `e` is.
    fn place(&self, e: &Expr) -> Option<Place> {
        self.place_in(&self.method, e)
    }

    fn place_in(&self, m: &MethodKey, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Index { array, .. } => self.elements(array).map(|(p, _)| p),
            ExprKind::Op(name, args) if takes_element(name) => self.elements(&args[0]).map(|(p, _)| p),
            ExprKind::Op(name, args) if name == "tuple.get" => {
                let ExprKind::Int(i) = args[1].kind else { return None };
                self.part(self.type_of(&args[0])?, usize::try_from(i).ok()?).map(|(p, _)| p)
            }
            ExprKind::Op(name, args) if gives_value(name) => self.of_map(&args[0], 1).map(|(p, _)| p),
            ExprKind::Op(name, args) if name.starts_with("entry.") => {
                self.part(self.type_of(args.first()?)?, usize::from(name != "entry.key")).map(|(p, _)| p)
            }
            ExprKind::Match { .. } => Some(Place::Value(e.id)),
            _ => place(m, e),
        }
    }

    /// Notes that the library knows what is in the containers that `e` is and holds.
    fn fix(&mut self, e: &Expr) {
        if let Some(ty) = self.type_of(e) {
            let nodes = self.within(ty);
            let first = |node| Place::Elements(self.facts.first_alike(node));
            self.fixed.extend(nodes.into_iter().map(|(node, _)| first(node)));
        }
    }

    /// The same for the tuples that a value of the type is and holds.
    fn fix_tuples(&mut self, ty: Ty) {
        for (node, ty) in self.within(ty) {
            if *self.facts.shape(ty) == Shape::Entry {
                let parts = 0..self.facts.node(ty).args.len();
                self.fixed.extend(parts.map(|i| Place::Part(node, i)));
            }
        }
    }

    /// The same for the maps that `e` is and holds.
    fn fix_maps(&mut self, e: &Expr) {
        let nodes = self.type_of(e).map_or(Vec::new(), |ty| self.within(ty));
        let maps = nodes.into_iter().filter(|(_, ty)| *self.facts.shape(*ty) == Shape::Map);
        self.fixed.extend(maps.flat_map(|(node, _)| [Place::Part(node, 0), Place::Part(node, 1)]));
    }

    /// The containers and tuples that a value of the type is and holds, with their nodes.
    fn within(&self, ty: Ty) -> Vec<(u32, Ty)> {
        let mut next = vec![ty];
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        while let Some(ty) = next.pop() {
            let node = self.facts.root(ty.node);
            if seen.insert(node) && !matches!(self.facts.shape(ty), Shape::Class(_) | Shape::Fn) {
                out.push((node, ty));
                next.extend(&self.facts.node(ty).args);
            }
        }
        out
    }

    /// The place that `e` reads: that of what a call gives, too.
    fn holder(&self, m: &MethodKey, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Op(name, args) if name == "or_empty" => self.holder(m, &args[0]),
            ExprKind::Call { class, method, direct, .. } => {
                self.targets(class, method, *direct).into_iter().next().map(Place::Return)
            }
            _ => self.place_in(m, e),
        }
    }

    // ---- what holds

    fn holds(&self, m: &MethodKey, e: &Expr, set: &HashSet<Place>) -> bool {
        if let ExprKind::Call { class, method, direct, .. } = &e.kind {
            let targets = self.targets(class, method, *direct);
            return !targets.is_empty() && targets.into_iter().all(|k| self.is_among(Place::Return(k), set));
        }
        self.place_in(m, e).is_some_and(|p| self.is_among(p, set))
    }

    fn is_among(&self, p: Place, set: &HashSet<Place>) -> bool {
        let is = set.contains(&p);
        self.asked.borrow_mut().push(p);
        is
    }

    fn limit_of(&self, p: Place) -> Option<i128> {
        let limit = self.most.get(&p).copied();
        self.asked.borrow_mut().push(p);
        limit
    }

    /// The most that a place can be.
    fn most_of(&self, m: &MethodKey, e: &Expr) -> i128 {
        let of = |p: Place| self.limit_of(p).unwrap_or(ANY);
        if let ExprKind::Call { class, method, direct, .. } = &e.kind {
            let targets = self.targets(class, method, *direct);
            return targets.into_iter().map(|k| of(Place::Return(k))).max().unwrap_or(ANY);
        }
        self.place_in(m, e).map_or(ANY, of)
    }

    /// Whether `e` is not negative, and the number that the program would get without a limit to
    /// its numbers. With `env`, where it stands.
    fn natural(&self, m: &MethodKey, e: &Expr, env: bool) -> bool {
        if matches!(e.kind, ExprKind::Null) {
            return true;
        }
        if !whole(&e.ty) {
            return false;
        }
        let of = |e: &Expr| self.natural(m, e, env);
        let by_form = match &e.kind {
            ExprKind::Int(n) => return *n >= 0,
            ExprKind::Cast(inner) => {
                // Whether it is in a box or not, it is the same number.
                let same = plain(&inner.ty) == plain(&e.ty);
                matches!(inner.ty, Type::Char | Type::U8)
                    || of(inner) && (same || self.most(m, inner, env) <= limit(&e.ty))
            }
            ExprKind::Cond { t, e, .. } => of(t) && of(e),
            ExprKind::Assign { value, .. } => return of(value),
            ExprKind::Update { target, op, value, post, .. } => {
                return match post {
                    true => of(target),
                    _ => self.checked.contains(&e.id) || self.natural_op(m, e, (*op, target, value), env),
                };
            }
            ExprKind::Binary { op, l, r } => self.natural_op(m, e, (*op, l, r), env),
            ExprKind::Op(name, args) => match name.as_str() {
                "len" | "array.len" | "str.len" | "int.bit_count" | "enum.ordinal" | "stream.count"
                | "rand.below" | "int.trailing_zeros" | "int.leading_zeros" | "list.frequency"
                | "opt.past" => true,
                _ if crate::missing::searches(name) || gives_position(name) => true,
                "math.max" => args.iter().any(of),
                "math.min" => args.iter().all(of),
                // Of the least number it is negative, and that is no index of anything.
                "math.abs" => true,
                "math.floor_mod" => of(&args[1]),
                "same_value" | "non_null" | "or_empty" | "num.to_i32" | "num.to_i64" => {
                    of(&args[0]) && self.most(m, &args[0], env) <= limit(&e.ty)
                }
                _ => self.holds(m, e, &self.known.natural),
            },
            _ => self.holds(m, e, &self.known.natural),
        };
        by_form || self.bounds.contains(&e.id) || env && self.proved_natural(m, e)
    }

    /// Whether the tests on the way to `e` say so.
    fn proved_natural(&self, m: &MethodKey, e: &Expr) -> bool {
        let Some(env) = self.envs.get(&e.id) else { return false };
        // Of what has been compared, the difference is meant to be a number like any other.
        let differs = matches!(&e.kind, ExprKind::Binary { op: BinOp::Sub, l, r }
            if [l, r].into_iter().all(|x| Line::of(x).is_some_and(|line| !line.summed)));
        Line::of(e).is_some_and(|line| {
            (!line.summed || differs || self.tame(m, &line)) && self.proves(m, line, env, 2)
        })
    }

    fn natural_op(&self, m: &MethodKey, e: &Expr, (op, l, r): (BinOp, &Expr, &Expr), env: bool) -> bool {
        let of = |e: &Expr| self.natural(m, e, env);
        let bits = if *plain(&e.ty) == Type::I64 { 64 } else { 32 };
        match op {
            BinOp::And => of(l) || of(r) || self.is_mask(m, l, env) || self.is_mask(m, r, env),
            BinOp::Rem | BinOp::Shr => of(l),
            BinOp::UShr => of(l) || matches!(r.kind, ExprKind::Int(n) if n % bits != 0),
            BinOp::Div | BinOp::Or | BinOp::Xor => of(l) && of(r),
            BinOp::Add | BinOp::Mul | BinOp::Shl => {
                of(l) && of(r) && self.most_op(m, (op, l, r), env) <= limit(&e.ty)
            }
            BinOp::Sub if self.masks.contains(&e.id) => of(l),
            BinOp::Sub => {
                env && of(l)
                    && of(r)
                    && self.envs.get(&e.id).is_some_and(|env| {
                        Line::of_op(op, l, r).is_some_and(|line| self.proves(m, line, env, 2))
                    })
            }
            _ => false,
        }
    }

    /// Whether `e` is `size - 1`, which cuts numbers down to positions where `size` is a power of
    /// two: nothing has the size 0 there.
    fn is_mask(&self, m: &MethodKey, e: &Expr, env: bool) -> bool {
        matches!(&e.kind, ExprKind::Binary { op: BinOp::Sub, l, r }
            if matches!(r.kind, ExprKind::Int(1)) && self.natural(m, l, env))
    }

    /// Whether the sum is what the program works out: nothing in it is so large that it wraps.
    fn tame(&self, m: &MethodKey, line: &Line) -> bool {
        let mut sum = i128::from(line.by.unsigned_abs());
        for (t, n) in &line.terms {
            if !self.natural_term(m, &t.what) {
                return false;
            }
            sum += self.most_term(m, &t.what) * i128::from(n.unsigned_abs());
        }
        sum <= i32::MAX.into()
    }

    fn natural_term(&self, m: &MethodKey, t: &What) -> bool {
        match t {
            What::Expr(e) => self.natural(m, e, false),
            What::Local(n) => self.is_among(Place::Local(m.clone(), n.to_string()), &self.known.natural),
            What::Length(_) => true,
        }
    }

    fn most_term(&self, m: &MethodKey, t: &What) -> i128 {
        match t {
            What::Expr(e) => self.most(m, e, false),
            What::Local(n) => self.limit_of(Place::Local(m.clone(), n.to_string())).unwrap_or(ANY),
            What::Length(_) => LENGTH,
        }
    }

    /// Whether the fact holds, and by how much more than its sum says.
    fn stands(&self, m: &MethodKey, f: &Fact) -> Option<i64> {
        if f.line.summed && !self.tame(m, &f.line) {
            return None;
        }
        match f.needs {
            Needs::Nothing => Some(0),
            Needs::Natural => self.plainly(m, &f.line).then_some(1),
            Needs::Of(e) => self.natural(m, e, true).then_some(0),
        }
    }

    /// Whether nothing in the sum can make it negative.
    fn plainly(&self, m: &MethodKey, line: &Line) -> bool {
        line.by >= 0 && line.terms.iter().all(|(t, n)| *n > 0 && self.natural_term(m, &t.what))
    }

    /// Whether `line` is not negative, by the facts of `env`.
    fn proves(&self, m: &MethodKey, line: Line, env: &Env, depth: u32) -> bool {
        if self.plainly(m, &line) {
            return true;
        }
        depth > 0
            && env.facts().any(|f| {
                let helps = f.line.terms.iter().any(|(t, n)| line.times(&t.key).signum() == n.signum());
                helps
                    && self.stands(m, f).is_some_and(|more| {
                        let mut rest = line.clone().plus(&f.line, -1);
                        rest.by += more;
                        self.proves(m, rest, env, depth - 1)
                    })
            })
    }

    /// The most that `e` can be; for one that can be negative, too.
    fn most(&self, m: &MethodKey, e: &Expr, env: bool) -> i128 {
        let of = |e: &Expr| self.most(m, e, env);
        let by_form = match &e.kind {
            ExprKind::Null => return 0,
            ExprKind::Int(n) => return i128::from(*n).max(0),
            ExprKind::Cast(inner) => match plain(&inner.ty) {
                Type::Char => 0xffff,
                Type::U8 => 0xff,
                Type::I32 | Type::I64 => of(inner),
                _ => ANY,
            },
            ExprKind::Cond { t, e, .. } => of(t).max(of(e)),
            ExprKind::Assign { value, .. } => of(value),
            ExprKind::Update { target, op, value, post, .. } => {
                if *post {
                    of(target)
                } else {
                    self.most_op(m, (*op, target, value), env)
                }
            }
            ExprKind::Binary { op, l, r } => self.most_op(m, (*op, l, r), env),
            ExprKind::Op(name, args) => match name.as_str() {
                "len" | "array.len" | "str.len" | "list.frequency" => LENGTH,
                "str.index_of"
                | "str.last_index_of"
                | "str.index_of_from"
                | "str.last_index_of_from"
                | "list.index_of"
                | "list.last_index_of" => LENGTH,
                "opt.past" => LENGTH + of(&args[1]),
                _ if crate::missing::searches(name) || gives_position(name) => LENGTH,
                "enum.ordinal" | "int.bit_count" | "int.trailing_zeros" | "int.leading_zeros" => 1 << 10,
                "stream.count" => COUNT,
                "math.max" => args.iter().map(of).max().unwrap_or(ANY),
                "math.min" => args.iter().map(of).min().unwrap_or(ANY),
                "math.floor_mod" => of(&args[1]) - 1,
                "rand.below" => args.get(1).map_or(ANY, |n| of(n) - 1),
                "math.abs" => limit(&e.ty),
                "same_value" | "non_null" | "or_empty" | "num.to_i32" | "num.to_i64" => of(&args[0]),
                _ => self.most_of(m, e),
            },
            _ => self.most_of(m, e),
        };
        let most = by_form.min(limit(&e.ty) + 1);
        let bound = if env { self.bound(m, e) } else { ANY };
        most.min(bound).max(0)
    }

    /// The most that `e` can be by the tests on the way to it.
    fn bound(&self, m: &MethodKey, e: &Expr) -> i128 {
        let Some(env) = self.envs.get(&e.id) else { return ANY };
        let Some(line) = Line::of(e) else { return ANY };
        if line.terms.is_empty() || line.summed && !self.tame(m, &line) {
            return ANY;
        }
        let mut most = ANY;
        if let [(t, 1)] = &line.terms[..] {
            for f in env.facts() {
                most = most.min(self.root(m, &t.key, f).saturating_add(line.by.into()));
            }
        }
        most.min(self.bounded(m, line, env, 2))
    }

    fn bounded(&self, m: &MethodKey, line: Line, env: &Env, depth: u32) -> i128 {
        let mut most = ANY;
        for f in env.facts() {
            let helps = f.line.terms.iter().any(|(t, n)| *n < 0 && line.times(&t.key) >= -n);
            let Some(more) = (helps).then(|| self.stands(m, f)).flatten() else { continue };
            let mut sum = line.clone().plus(&f.line, 1);
            sum.by -= more;
            most = most.min(self.most_line(m, &sum));
            if depth > 1 {
                most = most.min(self.bounded(m, sum, env, depth - 1));
            }
        }
        most
    }

    /// The most that `key` is by a fact about its square: `i * i <= n`.
    fn root(&self, m: &MethodKey, key: &str, f: &Fact) -> i128 {
        let square = |t: &What| {
            let What::Expr(Expr { kind: ExprKind::Binary { op: BinOp::Mul, l, r }, .. }) = t else {
                return false;
            };
            let is_it = |e: &Expr| crate::facts::key(e).is_some_and(|k| k == key);
            is_it(l) && is_it(r)
        };
        let squared = f.line.terms.iter().any(|(t, n)| *n == -1 && square(&t.what));
        if !squared || self.stands(m, f).is_none() {
            return ANY;
        }
        let mut rest = f.line.clone();
        rest.terms.retain(|(t, _)| !square(&t.what));
        match self.most_line(m, &rest) {
            ANY.. => ANY,
            most => (most.max(0) as u64).isqrt().into(),
        }
    }

    fn most_line(&self, m: &MethodKey, line: &Line) -> i128 {
        let mut sum = i128::from(line.by);
        for (t, n) in &line.terms {
            if *n > 0 {
                let most = self.most_term(m, &t.what);
                if most >= limit(&Type::I32) {
                    return ANY;
                }
                sum += most * i128::from(*n);
            } else if !self.natural_term(m, &t.what) {
                return ANY;
            }
        }
        sum.min(ANY)
    }

    fn most_op(&self, m: &MethodKey, (op, l, r): (BinOp, &Expr, &Expr), env: bool) -> i128 {
        let natural = |e: &Expr| self.natural(m, e, env);
        let (a, b) = (self.most(m, l, env), self.most(m, r, env));
        match op {
            BinOp::Add | BinOp::Or | BinOp::Xor => a.saturating_add(b),
            BinOp::Sub if natural(r) => a,
            BinOp::Mul if natural(l) && natural(r) => a.saturating_mul(b),
            BinOp::Div => match r.kind {
                ExprKind::Int(n) if n > 0 => a / i128::from(n),
                _ if natural(r) => a,
                _ => ANY,
            },
            BinOp::Rem => match r.kind {
                ExprKind::Int(n) if n != 0 => a.min(i128::from(n).abs() - 1),
                _ if natural(r) => a.min(b - 1),
                _ => a,
            },
            BinOp::And => match (natural(l), natural(r)) {
                (true, true) => a.min(b),
                (true, _) => a,
                (_, true) => b,
                _ => ANY,
            },
            BinOp::Shl => match r.kind {
                ExprKind::Int(n @ 0..=31) => a.saturating_mul(1 << n),
                _ => ANY,
            },
            BinOp::Shr | BinOp::UShr => match r.kind {
                ExprKind::Int(n @ 1..=31) if op == BinOp::Shr || natural(l) => a >> n,
                ExprKind::Int(n @ 1..=31) if *plain(&l.ty) == Type::I32 => i128::from(u32::MAX) >> n,
                _ => a,
            },
            _ => ANY,
        }
        .min(ANY)
    }

    /// Finds the methods that only give indices.
    fn find_results(&mut self) {
        let mut asked = HashSet::new();
        for (_, e) in &self.seen {
            if let ExprKind::Call { class, method, direct, .. } = &e.kind {
                let given = self.targets(class, method, *direct).into_iter().map(Place::Return);
                if self.checked.contains(&e.id) {
                    self.indexing.extend(given);
                } else {
                    asked.extend(given);
                }
            }
        }
        self.indexing.retain(|p| !asked.contains(p));
        // Parameters are asked where they are given.
        self.indexing.retain(|p| matches!(p, Place::Return(_)));
    }

    fn settle(&mut self) {
        let known = |p: &Place| {
            self.indexing.contains(p) || !self.flows[p].iter().any(|f| matches!(f, Flow::Unknown))
        };
        self.known.natural = self.flows.keys().filter(|p| known(p)).cloned().collect();
        self.most = self.flows.keys().map(|p| (p.clone(), 0)).collect();
        let mut open = Open {
            raised: HashMap::new(),
            readers: HashMap::new(),
            limits: self.flows.keys().cloned().collect(),
            naturals: self.known.natural.iter().cloned().collect(),
        };
        loop {
            self.limits(&mut open);
            let mut gone = Vec::new();
            for p in std::mem::take(&mut open.naturals) {
                if self.known.natural.contains(&p) && !open.reading(self, &p, || self.stays(&p)) {
                    gone.push(p);
                }
            }
            if gone.is_empty() {
                break;
            }
            let mut told = std::mem::take(&mut self.told);
            gone.iter().for_each(|p| told.lost(p, || self.reason(p)));
            self.told = told;
            for p in &gone {
                self.known.natural.remove(p);
            }
            gone.iter().for_each(|p| open.changed(p));
        }
        self.known.short = self.known.natural.iter().filter(|p| self.most[*p] <= SHORT).cloned().collect();
        for (m, e) in &self.seen {
            if self.natural(m, e, true) {
                let short = self.most(m, e, true) <= SHORT;
                self.known.proved.insert(e.id, (discriminant(&e.kind), short));
            }
        }
    }

    fn stays(&self, p: &Place) -> bool {
        self.indexing.contains(p) || self.flows[p].iter().all(|f| self.stays_flow(f))
    }

    fn stays_flow(&self, f: &Flow) -> bool {
        match f {
            Flow::Unknown => false,
            Flow::Checked | Flow::Below(..) => true,
            Flow::Value(m, e) => self.natural(m, e, true),
            // The program goes on only if it is a position then.
            Flow::Update(_, e) if self.checked.contains(&e.id) => true,
            Flow::Update(m, e) => match &e.kind {
                ExprKind::Update { target, op, value, .. } => {
                    step(*op, value).is_some() || self.natural_op(m, e, (*op, target, value), true)
                }
                _ => false,
            },
            // Each round has passed the test.
            Flow::Down(m, _, to) => self.natural(m, to, true),
            Flow::From(p) => self.is_among(p.clone(), &self.known.natural) || !self.flows.contains_key(p),
        }
    }

    /// The positions that something puts below zero on purpose: a literal, or a step down from where
    /// a count begins. What is merely not known to stay above zero is none of them.
    fn from_end(&self) -> HashSet<ExprId> {
        let grown = |test: &dyn Fn(&HashSet<Place>, &Flow) -> bool| {
            let mut found = HashSet::new();
            loop {
                let more: Vec<Place> = self
                    .flows
                    .iter()
                    .filter(|(p, flows)| !found.contains(*p) && flows.iter().any(|f| test(&found, f)))
                    .map(|(p, _)| p.clone())
                    .collect();
                if more.is_empty() {
                    return found;
                }
                found.extend(more);
            }
        };
        let zero = grown(&|found, f| match f {
            Flow::Value(m, e) => self.from_zero(m, e, found),
            Flow::From(p) => found.contains(p),
            _ => false,
        });
        let below = grown(&|found, f| match f {
            Flow::Value(m, e) => self.below(m, e, &zero, found),
            Flow::Update(m, e) => match &e.kind {
                ExprKind::Update { target, op, value, .. } => match op {
                    BinOp::Sub => self.holder(m, target).is_some_and(|p| zero.contains(&p)),
                    _ => self.below(m, value, &zero, found),
                },
                _ => false,
            },
            Flow::From(p) => found.contains(p),
            _ => false,
        });
        let at = |e: &Expr| match &e.kind {
            ExprKind::Op(name, args) if matches!(name.as_str(), "list.at" | "list.put" | "str.at") => {
                Some(args[1].id)
            }
            _ => None,
        };
        let indexes: HashSet<ExprId> =
            self.seen.iter().chain(&self.targets).filter_map(|(_, e)| at(e)).collect();
        let is_below = |(m, e): &&(Method, &Expr)| indexes.contains(&e.id) && self.below(m, e, &zero, &below);
        self.seen.iter().filter(is_below).map(|(_, e)| e.id).collect()
    }

    /// Whether `e` begins at zero.
    fn from_zero(&self, m: &MethodKey, e: &Expr, places: &HashSet<Place>) -> bool {
        match &e.kind {
            ExprKind::Int(n) => *n == 0,
            ExprKind::Cast(e) => self.from_zero(m, e, places),
            ExprKind::Cond { t, e, .. } => self.from_zero(m, t, places) || self.from_zero(m, e, places),
            ExprKind::Binary { op: BinOp::Sub, l, .. } => self.from_zero(m, l, places),
            _ => self.holder(m, e).is_some_and(|p| places.contains(&p)),
        }
    }

    /// Whether `e` can be put below zero where it stands.
    fn below(&self, m: &MethodKey, e: &Expr, zero: &HashSet<Place>, places: &HashSet<Place>) -> bool {
        if self.natural(m, e, true) {
            return false;
        }
        let of = |e: &Expr| self.below(m, e, zero, places);
        match &e.kind {
            ExprKind::Int(n) => *n < 0,
            ExprKind::Unary { op: UnOp::Neg, .. } => true,
            ExprKind::Cast(e) => of(e),
            ExprKind::Cond { t, e, .. } => of(t) || of(e),
            ExprKind::Binary { op: BinOp::Sub, l, .. } => of(l) || self.from_zero(m, l, zero),
            ExprKind::Binary { op: BinOp::Add | BinOp::Mul, l, r } => of(l) || of(r),
            ExprKind::Op(name, args) if name == "math.min" || name == "math.max" => args.iter().any(of),
            _ => self.holder(m, e).is_some_and(|p| places.contains(&p)),
        }
    }

    /// The most that each place can be, given what is natural: the least numbers that hold together.
    fn limits(&mut self, open: &mut Open) {
        loop {
            let mut next = Vec::new();
            for p in std::mem::take(&mut open.limits) {
                let old = self.most[&p];
                if old >= ANY {
                    continue;
                }
                let new = match self.indexing.contains(&p) {
                    true => LENGTH,
                    false => open.reading(self, &p, || self.most_in(&p, &self.flows[&p])),
                };
                if new > old && !(old == FAR && new - old <= LENGTH) {
                    next.push((p, new));
                }
            }
            if next.is_empty() {
                return;
            }
            for (p, new) in next {
                open.changed(&p);
                open.limits.insert(p.clone());
                // What still grows does so with each round of a loop: by a little, it never gets far.
                let times = open.raised.entry(p.clone()).or_insert(0);
                *times += 1;
                let old = self.most[&p];
                let new = match *times > ROUNDS {
                    // `at = (at + 1) % all.length` ends there.
                    true if new < LENGTH => LENGTH,
                    true if new - old <= LENGTH && old < FAR => FAR,
                    true => ANY,
                    false => new,
                };
                self.most.insert(p, new);
            }
        }
    }

    /// Whether `e` is what is in the place already, or less.
    fn no_more(&self, m: &MethodKey, e: &Expr, than: &Place) -> bool {
        match &e.kind {
            ExprKind::Cast(inner) => plain(&inner.ty) == plain(&e.ty) && self.no_more(m, inner, than),
            ExprKind::Binary { op, l, r } => self.takes_off(m, (*op, l, r)) && self.no_more(m, l, than),
            ExprKind::Op(name, args) if name == "math.min" => args.iter().any(|a| self.no_more(m, a, than)),
            ExprKind::Cond { t, e, .. } => self.no_more(m, t, than) && self.no_more(m, e, than),
            ExprKind::Int(n) => *n <= 0,
            _ => self.place_in(m, e).is_some_and(|p| p == *than),
        }
    }

    /// Whether the operation leaves no more than there was on its left.
    fn takes_off(&self, m: &MethodKey, (op, l, r): (BinOp, &Expr, &Expr)) -> bool {
        match op {
            BinOp::Sub => self.natural(m, r, true),
            BinOp::Div | BinOp::Rem | BinOp::Shr => {
                self.natural(m, l, true) && (op != BinOp::Div || self.natural(m, r, true))
            }
            BinOp::And => self.natural(m, l, true),
            _ => false,
        }
    }

    fn most_in(&self, p: &Place, flows: &[Flow]) -> i128 {
        let mut most = 0;
        // How far steps go that no test ends.
        let mut open = 0;
        for f in flows {
            most = most.max(match f {
                Flow::Unknown => ANY,
                Flow::Checked => LENGTH,
                Flow::Value(m, e) if self.no_more(m, e, p) => 0,
                Flow::Value(m, e) => self.most(m, e, true),
                Flow::Update(m, e) => {
                    let ExprKind::Update { target, op, value, .. } = &e.kind else { return ANY };
                    match step(*op, value) {
                        _ if self.takes_off(m, (*op, target, value)) => 0,
                        Some(by) => match self.bound(m, target) {
                            ANY.. => {
                                open += COUNT * i128::from(by);
                                0
                            }
                            most => most + i128::from(by),
                        },
                        None => self.most_op(m, (*op, target, value), true),
                    }
                }
                Flow::Down(m, from, _) | Flow::Below(m, from) => self.most(m, from, true),
                Flow::From(p) => self.limit_of(p.clone()).unwrap_or(0),
            });
        }
        (most + open).min(ANY)
    }

    // ---- which are `usize`

    /// The places that are alike only together, each under one name: a parameter, and what is
    /// given back, of every implementation of a method; a loop's local and what it goes through.
    fn alike(&self) -> HashMap<Place, Place> {
        fn top<T: Clone + Eq + std::hash::Hash>(up: &HashMap<T, T>, of: &T) -> T {
            let mut at = of;
            while let Some(next) = up.get(at) {
                at = next;
            }
            at.clone()
        }
        fn join<T: Clone + Eq + std::hash::Hash>(up: &mut HashMap<T, T>, a: &T, b: &T) {
            let (a, b) = (top(up, a), top(up, b));
            if a != b {
                up.insert(a, b);
            }
        }
        let mut classes: HashMap<String, String> = HashMap::new();
        for n in self.p.classes.keys() {
            for s in self.p.supers(n) {
                join(&mut classes, n, &s.to_string());
            }
        }
        let mut up: HashMap<Place, Place> = HashMap::new();
        let mut places: Vec<Place> = self.flows.keys().cloned().collect();
        for ((class, name), m) in &self.p.methods {
            let own = (class.clone(), name.clone());
            let class = if m.kind == MethodKind::Instance { top(&classes, class) } else { class.clone() };
            let all = (class, name.clone());
            let result = Place::Return(own.clone());
            join(&mut up, &result, &Place::Local(all.clone(), "what it gives".into()));
            places.push(result);
            for (i, p) in m.params.iter().enumerate() {
                let param = Place::Local(own.clone(), p.name.clone());
                join(&mut up, &param, &Place::Local(all.clone(), format!("parameter {i}")));
                places.push(param);
            }
        }
        for (a, b) in &self.together {
            join(&mut up, a, b);
            places.extend([a.clone(), b.clone()]);
        }
        places.into_iter().map(|p| (p.clone(), top(&up, &p))).collect()
    }

    /// Whether the program has the place: a method that has no body gives nothing.
    fn is_there(&self, p: &Place) -> bool {
        !matches!(p, Place::Return(m) if self.p.methods.get(m).is_none_or(|m| m.body.is_none()))
    }

    /// Whether the place can be a `usize` at all.
    fn free(&self, p: &Place) -> bool {
        // What the library calls, it knows the type of.
        const KNOWN: [&str; 3] = ["compareTo/1", "compare/2", "hashCode/0"];
        let plain = |class: &str| {
            let kind = self.p.classes.get(class).map(|c| c.kind);
            !matches!(kind, Some(ClassKind::Exception | ClassKind::Enum))
        };
        // What counts up from a number that may be missing asks for it each time.
        let counts = |f: &Flow| matches!(f, Flow::Update(..) | Flow::Down(..));
        !self.fixed.contains(p)
            && !(self.wide.contains(p) && self.flows.get(p).is_some_and(|f| f.iter().any(counts)))
            && match p {
                Place::Local(m, n) => {
                    let made = self.p.methods.get(m).is_some_and(|x| {
                        x.kind == MethodKind::Ctor && x.params.iter().any(|p| p.name == *n) && !plain(&m.0)
                    });
                    !made && !KNOWN.contains(&m.1.as_str())
                }
                Place::Return(m) => *m != self.p.entry && plain(&m.0) && !KNOWN.contains(&m.1.as_str()),
                Place::Field(class, _) => plain(class),
                Place::Static(..) | Place::Elements(_) | Place::Part(..) => true,
                Place::Value(_) => false,
            }
    }
}

/// What a piece of the program can change.
struct Changes<'a> {
    facts: &'a Facts,
    locals: HashSet<&'a str>,
    places: HashSet<(&'a str, &'a str)>,
    /// What the methods that it calls do.
    calls: Vec<&'a Deeds>,
    /// The elements of these containers, by their nodes, or how many there are.
    containers: HashSet<u32>,
    /// The elements of any container.
    elements: bool,
    /// Anything but locals.
    any: bool,
}

impl Changes<'_> {
    fn none(&self) -> bool {
        self.locals.is_empty()
            && self.places.is_empty()
            && self.calls.is_empty()
            && self.containers.is_empty()
            && !self.elements
            && !self.any
    }

    fn touch(&self, what: &What) -> bool {
        self.locals.iter().any(|n| what.mentions(n))
            || what.reads(&|s| match s {
                Shared::Place(class, name) => {
                    self.any
                        || self.places.contains(&(class, name))
                        || self.calls.iter().any(|d| d.gives(class, name))
                }
                Shared::Elements(of) => {
                    self.any
                        || self.elements
                        || container(self.facts, of).is_none_or(|n| self.containers.contains(&n))
                        || self.calls.iter().any(|d| d.changes_elements())
                }
            })
    }
}

/// The node of the container that `e` gives, if it is one.
fn container(facts: &Facts, e: &Expr) -> Option<u32> {
    let mut ty = facts.exprs.get(e.id as usize).copied().flatten()?;
    while *facts.shape(ty) == Shape::Opt {
        ty = facts.arg(ty, 0);
    }
    let is_one = matches!(
        facts.shape(ty),
        Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map | Shape::Builder
    );
    is_one.then(|| facts.root(ty.node))
}

/// By how much `target op= value` counts up, where it does no more than that. Nothing is counted up
/// so often that it leaves its range.
fn step(op: BinOp, value: &Expr) -> Option<i64> {
    match value.kind {
        ExprKind::Int(by @ 0..=64) if op == BinOp::Add => Some(by),
        _ => None,
    }
}

/// Whether a `break` (or with `again`, a `continue`) in `body` is one of the loop around it.
fn leaves(body: &[Stmt], label: Option<&str>, again: bool) -> bool {
    fn stmt(s: &Stmt, label: Option<&str>, again: bool, inner: bool) -> bool {
        let ours = |to: &Option<String>| match to {
            Some(to) => label == Some(to),
            None => !inner,
        };
        match &s.kind {
            StmtKind::Break(to) => return !again && ours(to),
            StmtKind::Continue(to) => return again && ours(to),
            _ => {}
        }
        let inner = inner || matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().any(|e| expr(e, label, again, inner))
            || stmts.into_iter().any(|s| stmt(s, label, again, inner))
    }
    fn expr(e: &Expr, label: Option<&str>, again: bool, inner: bool) -> bool {
        if matches!(e.kind, ExprKind::Lambda { .. }) {
            return false;
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().any(|e| expr(e, label, again, inner))
            || stmts.into_iter().any(|s| stmt(s, label, again, inner))
    }
    body.iter().any(|s| stmt(s, label, again, false))
}

/// Whether it is a local, or a field of the object that the method is of.
fn own_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) => is_plain(&e.ty),
        ExprKind::Field { obj, .. } => is_plain(&e.ty) && matches!(obj.kind, ExprKind::This),
        _ => false,
    }
}

/// Whether both are the same of those.
fn same_own(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Local(m), ExprKind::Local(n)) => m == n,
        (ExprKind::Field { class: c, name: m, .. }, ExprKind::Field { class: d, name: n, .. }) => {
            c == d && m == n && own_place(a)
        }
        _ => false,
    }
}

/// Whether what `is_it` finds indexes something before anything is done that others can tell, or that
/// depends on it: whatever it is, the program goes on only if it is a position.
fn indexes_first(body: &[Stmt], is_it: &dyn Fn(&Expr) -> bool) -> bool {
    /// Whether it does so in `e`; none if it is still to come.
    fn expr(e: &Expr, is_it: &dyn Fn(&Expr) -> bool) -> Option<bool> {
        let index = index_in(e);
        if let Some((container, index)) = index
            && is_it(index)
        {
            return expr(container, is_it).or(Some(true));
        }
        if matches!(e.kind, ExprKind::Logic { .. } | ExprKind::Cond { .. } | ExprKind::Match { .. }) {
            return Some(false);
        }
        let mut parts = Vec::new();
        children(e, &mut |x| parts.push(x), &mut |_| {});
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
            && let ExprKind::Local(_) = target.kind
        {
            parts.remove(0);
        }
        if let Some(found) = parts.into_iter().find_map(|x| expr(x, is_it)) {
            return Some(found);
        }
        // What the program keeps is lost with it.
        let keeps =
            matches!(e.kind, ExprKind::Assign { .. } | ExprKind::Update { .. } | ExprKind::Index { .. });
        let own = matches!(&e.kind, ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } if is_it(target));
        (own || !keeps && !crate::infer::pure(e)).then_some(false)
    }
    for s in body {
        let found = match &s.kind {
            StmtKind::Let { init, .. } => init.as_ref().and_then(|e| expr(e, is_it)),
            StmtKind::Expr(e) => expr(e, is_it),
            StmtKind::Return(Some(e)) => expr(e, is_it).or(Some(false)),
            StmtKind::If { c, .. } => expr(c, is_it).or(Some(false)),
            _ => Some(false),
        };
        if let Some(found) = found {
            return found;
        }
    }
    false
}

/// The container that `e` reads an element of, and the index.
fn index_in(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.kind {
        ExprKind::Index { array, index } => Some((array, index)),
        ExprKind::Op(name, args) if matches!(name.as_str(), "list.get" | "str.char_at") => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

/// The whole numbers from `first` to `last`, which is one of them if it is `closed`.
struct Range<'a> {
    first: &'a Expr,
    last: &'a Expr,
    closed: bool,
}

/// The range that a stream walks, or some numbers of.
fn range(e: &Expr) -> Option<Range<'_>> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    match (name.as_str(), &args[..]) {
        ("stream.range" | "stream.range_closed", [first, last]) => {
            Some(Range { first, last, closed: name.ends_with("closed") })
        }
        ("stream.range_by", [first, last, by]) if matches!(by.kind, ExprKind::Int(1..)) => {
            Some(Range { first, last, closed: false })
        }
        (name, [of, ..]) if same_stream(name) => range(of),
        _ => None,
    }
}

/// Whether the operation gives elements of the stream that is its first operand.
fn same_stream(op: &str) -> bool {
    matches!(
        op,
        "stream.filter"
            | "stream.there"
            | "stream.take_while"
            | "stream.drop_while"
            | "stream.peek"
            | "stream.limit"
            | "stream.skip"
            | "stream.reversed"
            | "needed"
    )
}

/// Whether the operation gives the elements of the stream that is its first operand only to
/// functions, or as one that it gives itself.
fn hands_on(op: &str) -> bool {
    same_stream(op)
        || matches!(
            op,
            "stream.map"
                | "stream.flat_map"
                | "stream.any"
                | "stream.all"
                | "stream.none"
                | "stream.for_each"
                | "stream.count"
                | "stream.max_by"
                | "stream.min_by"
        )
}

/// Whether the operation leaves the tuples that it is given, and those in its containers, as they
/// are, and gives no others.
fn carries(op: &str) -> bool {
    added(op).is_some()
        || takes_element(op)
        || op != "stream.max_by" && op != "stream.min_by" && hands_on(op)
        || op.starts_with("set.new")
        || op.starts_with("list.new")
        || op.starts_with("deque.p")
        || matches!(
            op,
            "tuple.get"
                | "equals"
                | "text"
                | "len"
                | "is_empty"
                | "clear"
                | "has"
                | "stream"
                | "stream.collect"
                | "stream.sorted"
                | "stream.sorted_by"
                | "into.list"
                | "into.set"
                | "cmp.by"
                | "cmp.then"
                | "cmp.reversed"
                | "list.with"
                | "list.at"
                | "list.put"
                | "list.slice"
                | "list.sort_by"
                | "list.heap_make"
                | "list.heap_pop"
                | "list.heap_push"
                | "list.take_last"
                | "list.take_at"
                | "set.with"
                | "set.union"
                | "set.remove"
                | "deque.copy"
                | "deque.new"
        )
        || op.starts_with("out.print")
        || matches!(op, "map.entries" | "entry.key" | "entry.value" | "entry.set")
}

/// Whether the operation leaves the maps that it is given, and those in its containers, as they are, and
/// can do so whatever numbers are in them.
fn keeps_maps(op: &str) -> bool {
    let own = matches!(
        op,
        "map.keys" | "map.values" | "map.known" | "map.has" | "map.remove" | "map.get" | "is_null"
    );
    own || in_map(op).is_some()
        || op.starts_with("map.new_") && op != "map.new_tree_by"
        || carries(op) && !matches!(op, "equals" | "has")
}

/// Which operands of the operation are a key and a value of the map that is its first one.
pub fn in_map(op: &str) -> Option<(usize, Option<usize>)> {
    match op {
        "map.get" | "map.known" | "map.has" | "map.remove" => Some((1, None)),
        "map.get_or" | "map.put" | "map.put_if_absent" => Some((1, Some(2))),
        _ => None,
    }
}

/// Whether the operation gives a value of the map that is its first operand.
fn gives_value(op: &str) -> bool {
    in_map(op).is_some() && op != "map.has"
}

/// Which operand the operation makes an element of its first one.
fn added(op: &str) -> Option<usize> {
    match op {
        "list.push" | "array.push" | "list.push_first" | "deque.push_front" | "deque.push_back"
        | "deque.offer" | "deque.offer_front" | "list.push_value" | "set.add" | "array.fill" => Some(1),
        "list.insert" | "list.set" => Some(2),
        "array.fill_range" => Some(3),
        _ => None,
    }
}

/// Which operands of the operation Rust takes as a `usize`: positions and lengths.
pub fn indexes_of(op: &str) -> &'static [usize] {
    match op {
        "list.get" | "list.set" | "str.char_at" | "list.remove_at" | "list.swap_remove" | "str.sub_from"
        | "sb.set_char" | "sb.delete_at" | "list.insert" | "list.insert_all" | "str.repeat" | "sb.insert"
        | "sb.set_len" | "array.copy_of" | "list.repeated" | "str.zero_filled" | "stream.limit"
        | "stream.skip" => &[1],
        "list.copies" | "array.empty" => &[0],
        "str.starts_with_from" => &[2],
        "sb.push_range" => &[2, 3],
        "str.sub"
        | "list.swap"
        | "sb.delete"
        | "sb.replace"
        | "list.sub"
        | "array.fill_range"
        | "array.copy_range"
        | "array.sort_range"
        | "array.sort_range_by"
        | "list.binary_search_range"
        | "str.from_range" => &[1, 2],
        "array.copy" => &[1, 3, 4],
        _ => &[],
    }
}

/// Whether the operation is the same for a container of `usize` as its operand `i`.
fn takes_sizes(op: &str, i: usize) -> bool {
    // As an element, or as the value of an entry; written, they are the same.
    i > 0 && (added(op).is_some() || op.starts_with("map.put"))
        || op == "text"
        || op.starts_with("out.print")
        || op.starts_with("err.print")
        || i == 0 && (hands_on(op) || op == "tuple.get" || op.starts_with("entry.") || keeps_maps(op))
        || i == 0
            && matches!(
                op,
                "len"
                    | "array.len"
                    | "is_empty"
                    | "clear"
                    | "same_value"
                    | "non_null"
                    | "is_null"
                    | "list.get"
                    | "list.set"
                    | "list.push"
                    | "array.push"
                    | "list.insert"
                    | "list.first"
                    | "list.last"
                    | "list.remove_at"
                    | "list.swap_remove"
                    | "list.remove_first"
                    | "list.remove_last"
                    | "list.swap"
                    | "list.reverse"
                    | "array.fill"
                    | "array.fill_range"
                    | "array.copy_of"
                    | "array.copy_range"
                    | "array.clone"
                    | "stream.to_array"
                    | "deque.push_front"
                    | "deque.push_back"
                    | "list.push_value"
                    | "deque.offer"
                    | "deque.offer_front"
                    | "deque.poll_front"
                    | "deque.poll_back"
                    | "deque.pop_front"
                    | "deque.pop_back"
                    | "deque.first"
                    | "deque.last"
            )
}

/// Whether the operation gives an element of its first operand.
fn takes_element(op: &str) -> bool {
    matches!(
        op,
        "list.get"
            | "list.set"
            | "list.first"
            | "list.last"
            | "list.remove_at"
            | "list.swap_remove"
            | "list.remove_first"
            | "list.remove_last"
            | "list.max"
            | "list.min"
            | "deque.poll_front"
            | "deque.poll_back"
            | "deque.pop_front"
            | "deque.pop_back"
            | "deque.peek_front"
            | "deque.peek_back"
            | "deque.first"
            | "deque.last"
            | "set.first"
            | "set.last"
            | "set.poll_first"
            | "set.poll_last"
            | "stream.max_by"
            | "stream.min_by"
    )
}

/// Whether the operation puts nothing else into its first operand, and nothing that it gives can.
fn keeps_elements(op: &str) -> bool {
    takes_element(op)
        || hands_on(op)
        || op.starts_with("into.")
        || op.starts_with("deque.pe")
        || matches!(
            op,
            "len"
                | "is_empty"
                | "clear"
                | "has"
                | "has_all"
                | "text"
                | "equals"
                | "hash"
                | "stream"
                | "for_each"
                | "remove_if"
                | "remove_all"
                | "retain_all"
                | "to_array"
                | "same_value"
                | "non_null"
                | "is_null"
                | "array.len"
                | "array.text"
                | "array.sort"
                | "array.sort_by"
                | "array.sort_range"
                | "array.sort_range_by"
                | "array.equals"
                | "array.stream"
                | "array.copy"
                | "array.copy_of"
                | "array.copy_range"
                | "list.sort"
                | "list.sort_natural"
                | "list.reverse"
                | "list.reversed"
                | "list.swap"
                | "list.shuffle"
                | "list.remove"
                | "list.index_of"
                | "list.last_index_of"
                | "list.position"
                | "list.rposition"
                | "list.binary_search"
                | "list.binary_search_range"
                | "list.reserve"
                | "list.trim"
                | "list.frequency"
                | "list.max_by"
                | "list.min_by"
                | "deque.remove"
                | "set.remove"
                | "set.floor"
                | "set.ceiling"
                | "set.higher"
                | "set.lower"
        )
}

/// A `for` over one counter.
pub struct Counted<'a> {
    pub name: &'a str,
    pub start: &'a Expr,
    pub bound: &'a Expr,
    pub test: BinOp,
    pub by: i64,
    pub up: bool,
    pub step: ExprId,
    pub label: Option<&'a str>,
    pub body: &'a [Stmt],
}

/// `{ let i = a; loop while i < b { .. } then i += n }`, where nothing else changes `i`.
pub fn counted(body: &[Stmt]) -> Option<Counted<'_>> {
    let [
        Stmt { kind: StmtKind::Let { name, init: Some(start), .. }, .. },
        Stmt { kind: StmtKind::Loop { label, cond: Some(cond), update, body, after: false }, .. },
    ] = body
    else {
        return None;
    };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op, value, .. } = &step.kind else { return None };
    let ExprKind::Binary { op: test, l, r } = &cond.kind else { return None };
    let is_i = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let ExprKind::Int(by) = value.kind else { return None };
    if !is_i(target) || !is_i(l) || by <= 0 || !start.ty.is_int() || crate::specialize::assigns(body, name) {
        return None;
    }
    let up = match (op, test) {
        (BinOp::Add, BinOp::Lt | BinOp::Le) => true,
        (BinOp::Add, BinOp::Ne) if by == 1 => true,
        (BinOp::Sub, BinOp::Gt | BinOp::Ge) => false,
        _ => return None,
    };
    // `i < n - i` moves with the counter.
    let mut own = false;
    walk_expr(r, &mut |e| own |= is_i(e), &mut |_| {});
    // The step from the last round has to stay in the type: past its end the count begins again.
    let past = match r.kind {
        ExprKind::Int(n) => {
            let last = i128::from(n) - i128::from(matches!(test, BinOp::Lt | BinOp::Ne));
            let last = last + i128::from(*test == BinOp::Gt);
            let next = if up { last + i128::from(by) } else { last - i128::from(by) };
            let (least, most) = match start.ty {
                Type::I64 => (i128::from(i64::MIN), i128::from(i64::MAX)),
                _ => (i128::from(i32::MIN), i128::from(i32::MAX)),
            };
            next < least || next > most
        }
        _ => false,
    };
    if own || past {
        return None;
    }
    Some(Counted { name, start, bound: r, test: *test, by, up, step: step.id, label: label.as_deref(), body })
}

/// `{ let i = a; loop { .. } then i += n }`: a loop that counts, and that only its body ends.
pub struct Endless<'a> {
    pub name: &'a str,
    pub start: &'a Expr,
    pub by: i64,
    pub label: Option<&'a str>,
    pub body: &'a [Stmt],
}

pub fn endless(body: &[Stmt]) -> Option<Endless<'_>> {
    let [
        Stmt { kind: StmtKind::Let { name, init: Some(start), .. }, .. },
        Stmt { kind: StmtKind::Loop { label, cond: None, update, body, after: false }, .. },
    ] = body
    else {
        return None;
    };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op: BinOp::Add, value, .. } = &step.kind else { return None };
    let ExprKind::Int(by @ 1..) = value.kind else { return None };
    let is_i = matches!(&target.kind, ExprKind::Local(n) if n == name);
    let fits = is_i && start.ty.is_int() && !crate::specialize::assigns(body, name);
    // What is behind the loop runs only where something leaves it. If nothing does but a `return`, the
    // loop can be the last of a function that gives a value, and then it stays a `loop`.
    let left = crate::infer::breaks(body) && crate::counts::breaks(body, label.as_deref(), false);
    (fits && left).then(|| Endless { name, start, by, label: label.as_deref(), body })
}

/// Whether nothing in the loop can change the character: it has a name, or is one of a text, `to.charAt(0)`.
fn stays(e: &Expr, body: &[Stmt]) -> bool {
    if let ExprKind::Local(n) = &e.kind {
        return !crate::specialize::assigns(body, n);
    }
    let ExprKind::Op(name, args) = &e.kind else { return false };
    let [text, Expr { kind: ExprKind::Int(_), .. }] = &args[..] else { return false };
    if name != "str.char_at" {
        return false;
    }
    match &text.kind {
        ExprKind::Local(n) => !crate::specialize::assigns(body, n),
        ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
            let mut changes = false;
            walk(
                body,
                &mut |e| {
                    changes |= match &e.kind {
                        ExprKind::Call { .. } | ExprKind::New { .. } | ExprKind::Lambda { .. } => true,
                        ExprKind::Op(op, _) => op == "call",
                        ExprKind::Assign { target, .. } => {
                            matches!(&target.kind, ExprKind::Field { class: c, name: n, .. } if c == class && n == name)
                        }
                        _ => false,
                    }
                },
                &mut |_| {},
            );
            !changes
        }
        _ => false,
    }
}

/// `for (char c = 'a'; c <= 'z'; c++)`: a loop over the characters from one to another.
pub struct Letters<'a> {
    pub name: &'a str,
    pub first: &'a Expr,
    /// Up to this one, and whether with it.
    pub last: &'a Expr,
    pub whole: bool,
    pub up: bool,
    pub by: i64,
    pub step: ExprId,
    pub label: Option<&'a str>,
    pub body: &'a [Stmt],
}

/// The loop, where it ends at a letter that is given and nothing else changes the character.
pub fn letters(body: &[Stmt]) -> Option<Letters<'_>> {
    let [
        Stmt { kind: StmtKind::Let { name, ty: Type::Char, init: Some(first) }, .. },
        Stmt { kind: StmtKind::Loop { label, cond: Some(cond), update, body, after: false }, .. },
    ] = body
    else {
        return None;
    };
    let [Stmt { kind: StmtKind::Expr(step), .. }] = &update[..] else { return None };
    let ExprKind::Update { target, op, value, .. } = &step.kind else { return None };
    let ExprKind::Binary { op: test, l, r } = &cond.kind else { return None };
    let up = match (op, test) {
        (BinOp::Add, BinOp::Lt | BinOp::Le) => true,
        (BinOp::Sub, BinOp::Ge) => false,
        _ => return None,
    };
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    fn char_of(e: &Expr) -> Option<&Expr> {
        match &e.kind {
            ExprKind::Cast(c) if c.ty == Type::Char => Some(c),
            _ if e.ty == Type::Char => Some(e),
            _ => None,
        }
    }
    let (it, last) = (char_of(l)?, char_of(r)?);
    let given = (matches!(last.kind, ExprKind::Char(0..128)) || stays(last, body))
        && !crate::specialize::assigns(body, name);
    let ExprKind::Int(by @ 1..) = value.kind else { return None };
    if !given || !is_it(it) || !is_it(target) {
        return None;
    }
    Some(Letters {
        name,
        first,
        last,
        whole: *test != BinOp::Lt,
        up,
        by,
        step: step.id,
        label: label.as_deref(),
        body,
    })
}
