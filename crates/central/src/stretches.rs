//! An array that is put together from one stretch after the other: `int[] all = new int[a.length + 1];
//! System.arraycopy(a, 0, all, 0, a.length); all[a.length] = x;`. Written as an array that begins as a
//! copy of `a` and gets `x` pushed to it, it needs no zeros first, and nothing in it is ever missing.
//! What is known of the lengths says that the stretches are all of the array.

use crate::fill::{same, same_size, skips, stays};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, assigns};
use hashbrown::{HashMap, HashSet};

/// The round of a loop, in what is reckoned with the positions in it.
const ROUND: &str = "#round";

/// Whether the statements put something else in the place: a loop goes on with the old array.
fn replaces(body: &[Stmt], place: &Expr) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| found |= matches!(&e.kind, ExprKind::Assign { target, .. } if same(target, place)),
        &mut |_| {},
    );
    found
}

/// Notes what the expression only asks an array for, or gives a new one to.
fn asks(e: &Expr, fine: &mut HashSet<*const Expr>) {
    match &e.kind {
        ExprKind::Index { array, .. } => _ = fine.insert(&raw const **array),
        ExprKind::Assign { target, value } => {
            let new = match &value.kind {
                ExprKind::NewArray(_) | ExprKind::Items(_) => true,
                ExprKind::Op(op, _) => {
                    matches!(
                        op.as_str(),
                        "array.copy_of" | "array.copy_range" | "array.clone" | "stream.to_array"
                    )
                }
                _ => false,
            };
            if new {
                fine.insert(&raw const **target);
            }
        }
        ExprKind::Op(op, args) => {
            let asks = matches!(
                op.as_str(),
                "array.len"
                    | "array.copy_of"
                    | "array.copy_range"
                    | "array.clone"
                    | "array.text"
                    | "array.stream"
                    | "array.sort"
                    | "array.fill"
                    | "array.copy"
            );
            if asks {
                fine.extend(args.iter().map(std::ptr::from_ref));
            }
        }
        _ => {}
    }
}

/// `x` in `names = Arrays.copyOf(names, names.length + x)`.
fn longer<'a>(target: &Expr, value: &'a Expr) -> Option<&'a Expr> {
    let ExprKind::Op(op, args) = &value.kind else { return None };
    let ExprKind::Binary { op: BinOp::Add, l, r } = &args.get(1)?.kind else { return None };
    let ExprKind::Op(len, of) = &l.kind else { return None };
    (op == "array.copy_of" && same(&args[0], target) && len == "array.len" && same(&of[0], target))
        .then_some(&**r)
}

/// Whether somebody waits for a failure in the middle of an array.
pub fn waits(p: &Closed) -> bool {
    ["ArrayIndex", "Size"].iter().any(|f| crate::simplify::caught(p, f))
}

/// Rewrites the arrays in the body of a method that are filled stretch by stretch.
pub fn stretches(body: &mut Vec<Stmt>) {
    by_one(body);
    let mut made = false;
    walk(
        body,
        &mut |e| {
            made |= matches!(&e.kind, ExprKind::NewArray(d) if d.len() == 1)
                || matches!(&e.kind, ExprKind::Op(op, _) if op == "array.copy_of");
        },
        &mut |_| {},
    );
    if !made {
        return;
    }
    let mut set = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Local(n) = &target.kind
            {
                set.insert(n.clone());
            }
        },
        &mut |_| {},
    );
    let mut look = Look { set, sums: HashMap::new(), lens: HashMap::new(), done: HashSet::new() };
    look.stmts(body);
    for name in look.done {
        forget(body, &name);
    }
}

/// `names.push(name);` for `names = Arrays.copyOf(names, names.length + 1); names[names.length - 1] = name;`.
/// Where somebody else can have the old array, it is a copy that gets the name.
fn by_one(body: &mut Vec<Stmt>) {
    let mut fine = HashSet::new();
    let whole: &[Stmt] = body;
    let (mut locals, mut walked) = (HashSet::new(), Vec::new());
    walk(whole, &mut |e| asks(e, &mut fine), &mut |s| match &s.kind {
        StmtKind::Each { over, body, .. } if !replaces(body, over) => walked.push(std::ptr::from_ref(over)),
        StmtKind::Return(Some(given)) => walked.push(std::ptr::from_ref(given)),
        StmtKind::Let { name, init: Some(new), .. }
            if matches!(new.kind, ExprKind::NewArray(_) | ExprKind::Items(_)) =>
        {
            locals.insert(name.clone());
        }
        _ => {}
    });
    fine.extend(walked);
    let mut later = 0;
    walk(
        whole,
        &mut |e| {
            if let ExprKind::Local(n) = &e.kind
                && !fine.contains(&std::ptr::from_ref(e))
            {
                locals.remove(n);
            }
            later += usize::from(
                matches!(&e.kind, ExprKind::Assign { target, value } if longer(target, value).is_some()),
            );
        },
        &mut |_| {},
    );
    if later == 0 {
        return;
    }
    each_list(body, &mut |list| {
        let mut i = 0;
        while i + 1 < list.len() {
            if let Some((place, value)) = more(&list[i], &list[i + 1]) {
                let push = ExprKind::Op("array.push".into(), vec![place.clone(), value]);
                let line = list[i + 1].line;
                list[i + 1].kind = StmtKind::Expr(Expr { id: 0, ty: Type::Void, line, kind: push });
                if matches!(&place.kind, ExprKind::Local(n) if locals.contains(n)) {
                    list.remove(i);
                    continue;
                }
                let copy = ExprKind::Op("array.clone".into(), vec![place.clone()]);
                if let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &mut list[i].kind {
                    value.kind = copy;
                }
            }
            i += 1;
        }
    });
}

/// The array that the two statements make one longer, and what comes in the last place.
fn more(first: &Stmt, second: &Stmt) -> Option<(Expr, Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target: place, value: copy }, .. }) = &first.kind
    else {
        return None;
    };
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &second.kind else {
        return None;
    };
    let ExprKind::Index { array, index } = &target.kind else { return None };
    let ExprKind::Binary { op: BinOp::Sub, l, r } = &index.kind else { return None };
    let ExprKind::Op(len, of) = &l.kind else { return None };
    let one = |e: &Expr| matches!(e.kind, ExprKind::Int(1));
    let whole = one(longer(place, copy)?) && one(r) && len == "array.len";
    let mut seen = false;
    walk_expr(value, &mut |e| seen |= same(e, place) || !calm(e), &mut |_| {});
    (whole && !seen && same(array, place) && same(&of[0], place))
        .then(|| ((**place).clone(), (**value).clone()))
}

/// Whether nothing of the program runs for it.
fn calm(e: &Expr) -> bool {
    !matches!(e.kind, ExprKind::Call { .. } | ExprKind::New { .. } | ExprKind::Lambda { .. })
}

/// Calls `f` on every list of statements.
pub fn each_list(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    f(body);
    for s in body {
        own_bodies(s, &mut |b| each_list(b, f));
        inner_bodies(s, &mut |b| each_list(b, f));
    }
}

/// A number as what is added up to it.
#[derive(Clone, Default, Debug)]
struct Sum {
    parts: Vec<(Expr, i64)>,
    more: i64,
}

impl Sum {
    fn of(e: Expr) -> Sum {
        Sum { parts: vec![(e, 1)], more: 0 }
    }

    fn number(more: i64) -> Sum {
        Sum { parts: Vec::new(), more }
    }

    fn and(&self, other: &Sum, times: i64) -> Sum {
        let mut out = self.clone();
        out.more += other.more * times;
        for (e, n) in &other.parts {
            match out.parts.iter().position(|(x, _)| same_size(x, e)) {
                Some(i) => {
                    out.parts[i].1 += n * times;
                    if out.parts[i].1 == 0 {
                        out.parts.remove(i);
                    }
                }
                None => out.parts.push((e.clone(), n * times)),
            }
        }
        out
    }

    fn is(&self, other: &Sum) -> bool {
        let rest = self.and(other, -1);
        rest.parts.is_empty() && rest.more == 0
    }

    /// Whether it cannot be less than nothing.
    fn counts(&self) -> bool {
        self.more >= 0 && self.parts.iter().all(|(e, n)| *n > 0 && matches!(e.kind, ExprKind::Op(..)))
    }

    /// Without the round of the loop, if that is in it once.
    fn from_round(&self) -> Option<Sum> {
        let round = Sum::of(local(ROUND, 0));
        let rest = self.and(&round, -1);
        (!rest.parts.iter().any(|(e, _)| is_local(e, ROUND))).then_some(rest)
    }

    fn written(&self, line: u32) -> Option<Expr> {
        let number = |n: i64| Expr { id: 0, ty: Type::I32, line, kind: ExprKind::Int(n) };
        let join = |op: BinOp, l: Expr, r: Expr| Expr {
            id: 0,
            ty: Type::I32,
            line,
            kind: ExprKind::Binary { op, l: Box::new(l), r: Box::new(r) },
        };
        let mut out: Option<Expr> = None;
        for (e, n) in &self.parts {
            match n {
                1 => out = Some(out.map_or(e.clone(), |o| join(BinOp::Add, o, e.clone()))),
                -1 => {}
                _ => return None,
            }
        }
        if self.more > 0 || out.is_none() && self.more == 0 {
            out = Some(out.map_or(number(self.more), |o| join(BinOp::Add, o, number(self.more))));
        }
        for (e, _) in self.parts.iter().filter(|(_, n)| *n < 0) {
            out = Some(join(BinOp::Sub, out?, e.clone()));
        }
        if self.more < 0 { Some(join(BinOp::Sub, out?, number(-self.more))) } else { out }
    }

    /// How much there is to read.
    fn length(&self) -> usize {
        let long = |e: &Expr| if matches!(e.kind, ExprKind::Local(_)) { 2 } else { 3 };
        self.parts.iter().map(|(e, _)| long(e)).sum::<usize>() + usize::from(self.more != 0)
    }
}

fn local(name: &str, line: u32) -> Expr {
    Expr { id: 0, ty: Type::I32, line, kind: ExprKind::Local(name.to_string()) }
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

fn sees(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= is_local(e, name), &mut |_| {});
    found
}

fn names(s: &Stmt, name: &str) -> bool {
    let mut found = false;
    walk_stmt(s, &mut |e| found |= is_local(e, name), &mut |_| {});
    found
}

struct Look {
    /// The locals that something gives another value.
    set: HashSet<String>,
    /// What the numbers are that have a name.
    sums: HashMap<String, Sum>,
    /// The lengths of the arrays that were made here.
    lens: HashMap<String, Sum>,
    /// The names that may be of no use any more.
    done: HashSet<String>,
}

/// What is known where the array is filled.
#[derive(Clone)]
struct Now {
    /// The locals that count, by what they stand at.
    at: HashMap<String, Sum>,
    /// The array, and how long it is.
    array: String,
    total: Sum,
}

/// One stretch of the array.
enum Piece {
    One(Expr),
    /// A part of another array, or a whole list.
    Part(Expr),
    /// All of another array.
    Whole(Expr),
    Loop(Stmt),
    /// A loop that filled it from its end.
    Back(Stmt),
}

impl Look {
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        let mut i = 0;
        while i < body.len() {
            if let Some((new, used)) = self.array(&body[..i], &body[i..]) {
                body.splice(i..i + used, new);
                // Another array can start in the middle of it.
                continue;
            }
            if let StmtKind::Let { name, init: Some(e), .. } = &body[i].kind
                && !self.set.contains(name)
            {
                if let ExprKind::NewArray(dims) = &e.kind {
                    if let Some(sum) = self.lasting(&dims[0]) {
                        self.lens.insert(name.clone(), sum);
                    }
                } else if let Some(sum) = self.lasting(e) {
                    self.sums.insert(name.clone(), sum);
                }
            }
            own_bodies(&mut body[i], &mut |inside| self.stmts(inside));
            inner_bodies(&mut body[i], &mut |inside| self.stmts(inside));
            i += 1;
        }
    }

    /// The sum, if nothing ever changes what is in it.
    fn lasting(&self, e: &Expr) -> Option<Sum> {
        let sum = self.sum(e, None, true)?;
        let lasts = |e: &Expr| match &e.kind {
            ExprKind::Local(n) => !self.set.contains(n),
            ExprKind::Op(op, of) => {
                op != "len" && matches!(&of[0].kind, ExprKind::Local(n) if !self.set.contains(n))
            }
            _ => false,
        };
        sum.parts.iter().all(|(e, _)| lasts(e)).then_some(sum)
    }

    /// `known`: with what the names in it stand for.
    fn sum(&self, e: &Expr, now: Option<&Now>, known: bool) -> Option<Sum> {
        if e.ty != Type::I32 {
            return None;
        }
        match &e.kind {
            ExprKind::Int(n) => Some(Sum::number(*n)),
            ExprKind::Local(n) => {
                if let Some(sum) = now.and_then(|now| now.at.get(n)) {
                    return Some(sum.clone());
                }
                let known = self.sums.get(n).filter(|_| known);
                Some(known.cloned().unwrap_or_else(|| Sum::of(e.clone())))
            }
            ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Sub), l, r } => {
                let (l, r) = (self.sum(l, now, known)?, self.sum(r, now, known)?);
                Some(l.and(&r, if *op == BinOp::Add { 1 } else { -1 }))
            }
            ExprKind::Op(op, of) if matches!(op.as_str(), "array.len" | "len" | "str.len") => {
                match &of[0].kind {
                    ExprKind::Local(n) if now.is_some_and(|now| now.array == *n) => Some(now?.total.clone()),
                    ExprKind::Local(n) if known && self.lens.contains_key(n) => self.lens.get(n).cloned(),
                    ExprKind::Local(_) => Some(Sum::of(e.clone())),
                    ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This) => {
                        Some(Sum::of(e.clone()))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// What the locals that count stand at before the statement after `before`.
    fn counted(&self, before: &[Stmt]) -> HashMap<String, Sum> {
        let mut at = HashMap::new();
        for s in before {
            self.count(s, &mut at);
        }
        at
    }

    fn count(&self, s: &Stmt, at: &mut HashMap<String, Sum>) {
        at.retain(|n, _| !assigns(std::slice::from_ref(s), n));
        let (name, e) = match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => (name, e),
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => match &target.kind {
                ExprKind::Local(n) => (n, &**value),
                _ => return,
            },
            _ => return,
        };
        if self.set.contains(name)
            && let Some(sum) = self.lasting(e)
        {
            at.insert(name.clone(), sum);
        }
    }

    /// The statements that put together the array that the first one makes, for so many of `all`.
    fn array(&mut self, before: &[Stmt], all: &[Stmt]) -> Option<(Vec<Stmt>, usize)> {
        let (first, after) = all.split_first()?;
        let StmtKind::Let { name, ty: ty @ Type::Array(element), init: Some(init) } = &first.kind else {
            return None;
        };
        if self.set.contains(name) {
            return None;
        }
        let (size, copied) = match &init.kind {
            ExprKind::NewArray(dims) if dims.len() == 1 => (&dims[0], None),
            ExprKind::Op(op, args) if op == "array.copy_of" && is_place(&args[0]) => {
                (&args[1], Some(&args[0]))
            }
            _ => return None,
        };
        let total = self.sum(size, None, true)?;
        let mut now = Now { at: self.counted(before), array: name.clone(), total };
        now.total = self.sum(size, Some(&now), true)?;
        let mut at = Sum::default();
        let mut used = vec![now.total.clone()];
        let mut counters = HashSet::new();
        let mut pieces: Vec<(Piece, Vec<Stmt>)> = Vec::new();
        let mut out: Vec<Stmt> = Vec::new();
        // Whether nothing is between the stretches.
        let mut close = true;
        if let Some(of) = copied {
            at = self.sum(&length_of(of), None, true)?;
            used.push(at.clone());
        }
        let mut ended = None;
        for (j, s) in after.iter().enumerate() {
            if !names(s, name) {
                self.count(s, &mut now.at);
                close &= pieces.is_empty();
                pieces.push((Piece::Loop(s.clone()), Vec::new()));
                continue;
            }
            let (piece, long, bumps) = self.piece(s, &now, &at)?;
            used.push(long.clone());
            at = at.and(&long, 1);
            for bump in &bumps {
                if let StmtKind::Expr(Expr { kind: ExprKind::Update { target, value, .. }, .. }) = &bump.kind
                    && let ExprKind::Local(n) = &target.kind
                {
                    let more = self.sum(value, Some(&now), true)?;
                    let sum = now.at.get(n)?.and(&more, 1);
                    now.at.insert(n.clone(), sum);
                    counters.insert(n.clone());
                }
            }
            if let Piece::Loop(s) = &piece {
                // The counters in it.
                for n in self.set.iter().filter(|n| assigns(std::slice::from_ref(s), n)) {
                    let sum = now.at.get(n)?.and(&long, 1);
                    now.at.insert(n.clone(), sum);
                    counters.insert(n.clone());
                }
            }
            pieces.push((piece, bumps));
            if at.is(&now.total) {
                ended = Some(j);
                break;
            }
        }
        let ended = ended?;
        let region = &after[..=ended];
        if !used.iter().flat_map(|u| &u.parts).all(|(e, _)| stays(e, region)) {
            return None;
        }
        let line = first.line;
        let place = Expr { id: 0, ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) };
        let own = |kind: ExprKind| Expr { id: 0, ty: ty.clone(), line, kind };
        let op = |name: &str, args: Vec<Expr>| own(ExprKind::Op(name.to_string(), args));
        let define = |e: Expr| Stmt {
            line,
            kind: StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(e) },
        };
        let run = |name: &str, args: Vec<Expr>| Stmt {
            line,
            kind: StmtKind::Expr(Expr {
                id: 0,
                ty: Type::Void,
                line,
                kind: ExprKind::Op(name.to_string(), args),
            }),
        };
        let filled = pieces.iter().filter(|(p, _)| !matches!(p, Piece::Loop(s) if !names(s, name))).count();
        let ones = copied.is_none() && pieces.iter().all(|(p, _)| matches!(p, Piece::One(_)));
        let mut begun = false;
        if ones {
            let mut values = Vec::new();
            let mut last = Vec::new();
            for (piece, bumps) in pieces {
                let Piece::One(value) = piece else { unreachable!("matched above") };
                // The value may count on.
                if !last.is_empty() && !pure(&value) {
                    return None;
                }
                last.extend(bumps);
                values.push(value);
            }
            out.push(define(own(ExprKind::Items(values))));
            out.extend(last);
        } else {
            if let Some(of) = copied {
                out.push(define(op("array.clone", vec![of.clone()])));
                begun = true;
            } else if filled > 1 || matches!(pieces.last(), Some((Piece::Back(_), _))) {
                let whole = pieces.first().map(|(p, _)| matches!(p, Piece::Whole(_)));
                if whole != Some(true) {
                    out.push(define(op("array.empty", vec![size.clone()])));
                    begun = true;
                }
            } else if matches!(pieces.last(), Some((Piece::Loop(_), _))) {
                // One loop for all of it is a matter of `fill`.
                return None;
            }
            for (piece, bumps) in pieces {
                match piece {
                    Piece::Loop(s) | Piece::Back(s) => out.push(s),
                    Piece::One(value) => out.push(run("array.push", vec![place.clone(), value])),
                    Piece::Whole(of) if !begun => {
                        begun = true;
                        out.push(define(op("array.clone", vec![of])));
                    }
                    Piece::Part(of) if !begun => {
                        begun = true;
                        // A list is no array yet.
                        if of.ty != *ty {
                            return None;
                        }
                        out.push(define(of));
                    }
                    Piece::Whole(of) | Piece::Part(of) => {
                        out.push(run("add_all", vec![place.clone(), of]));
                    }
                }
                out.extend(bumps);
            }
        }
        if !close && ones || matches!(**element, Type::Void) {
            return None;
        }
        self.done.extend(counters);
        self.done.extend(used_names(size));
        region.iter().for_each(|s| walk_stmt(s, &mut |e| self.done.extend(name_of(e)), &mut |_| {}));
        Some((out, ended + 2))
    }

    /// What the statement puts into the array from `at` on, how much that is, and what else it counts.
    fn piece(&self, s: &Stmt, now: &Now, at: &Sum) -> Option<(Piece, Sum, Vec<Stmt>)> {
        let array = now.array.as_str();
        match &s.kind {
            StmtKind::Expr(e) => match &e.kind {
                ExprKind::Assign { .. } => {
                    let (index, value, bumps) = put(s, array)?;
                    let there = self.sum(index, Some(now), true)?.is(at);
                    there.then(|| (Piece::One(value.clone()), Sum::number(1), bumps))
                }
                ExprKind::Op(op, args) if op == "array.copy" && is_local(&args[2], array) => {
                    let [from, _, _, to, long] = &args[..] else { return None };
                    if sees(from, array)
                        || sees(&args[1], array)
                        || !is_place(from)
                        || !self.sum(to, Some(now), true)?.is(at)
                    {
                        return None;
                    }
                    let sums = |known| {
                        Some((self.sum(&args[1], Some(now), known)?, self.sum(long, Some(now), known)?))
                    };
                    let long = sums(true)?.1;
                    Some((self.part(from, sums)?, long, Vec::new()))
                }
                _ => None,
            },
            // `if (from < n) copy(..)`: without the test, nothing is copied where there is nothing.
            StmtKind::If { c, t, e } if e.is_empty() => {
                let [only] = &t[..] else { return None };
                let (piece, long, bumps) = self.piece(only, now, at)?;
                let ExprKind::Binary { op, l, r } = &c.kind else { return None };
                let (l, r) = (self.sum(l, Some(now), true)?, self.sum(r, Some(now), true)?);
                let some = match op {
                    BinOp::Lt => r.and(&l, -1).is(&long),
                    BinOp::Gt => l.and(&r, -1).is(&long),
                    BinOp::Ne => l.and(&r, -1).is(&long) || r.and(&l, -1).is(&long),
                    _ => false,
                };
                let copied = matches!(piece, Piece::Part(_) | Piece::Whole(_)) && bumps.is_empty();
                (some && copied).then_some((piece, long, bumps))
            }
            StmtKind::Block(block) => {
                let [
                    Stmt { kind: StmtKind::Let { name: i, init: Some(from), .. }, .. },
                    Stmt {
                        kind: StmtKind::Loop { label: None, cond: Some(cond), update, body, after: false },
                        ..
                    },
                ] = &block[..]
                else {
                    return None;
                };
                let ExprKind::Binary { op, l, r: to } = &cond.kind else { return None };
                let more = match op {
                    BinOp::Lt | BinOp::Ne => 0,
                    BinOp::Le => 1,
                    _ => return None,
                };
                let steps: Option<Vec<&str>> = update.iter().map(bumped).collect();
                let steps = steps?;
                if !is_local(l, i) || !steps.contains(&i.as_str()) || assigns(body, i) {
                    return None;
                }
                let long = |known| {
                    let to = self.sum(to, Some(now), known)?.and(&Sum::number(more), 1);
                    Some(to.and(&self.sum(from, Some(now), known)?, -1))
                };
                let mut inside = now.clone();
                let round = Sum::of(local(ROUND, s.line));
                inside.at.insert(i.clone(), self.sum(from, Some(now), true)?.and(&round, 1));
                if let (Some(long), true) = (long(true), steps.len() == 1)
                    && let Some(back) = self.back(s, (i, more), &inside, at, &long)
                {
                    return Some((Piece::Back(back), long, Vec::new()));
                }
                for k in steps.iter().filter(|k| *k != i) {
                    let sum = now.at.get(*k)?.and(&round, 1);
                    inside.at.insert(k.to_string(), sum);
                }
                let (piece, bumps) = self.rounds(s, body, &inside, at, &long)?;
                let bumps = steps
                    .iter()
                    .filter(|k| *k != i && !matches!(piece, Piece::Loop(_)))
                    .map(|k| bump(k, long(false)?.written(s.line)?, s.line).into())
                    .chain(bumps.into_iter().map(Some))
                    .collect::<Option<Vec<_>>>()?;
                Some((piece, long(true)?, bumps))
            }
            StmtKind::Each { label: None, name, over, body, ty } if is_place(over) => {
                let long = |known| self.sum(&length_of(over), Some(now), known);
                let (piece, bumps) = match self.rounds(s, body, now, at, &long)? {
                    (Piece::Loop(new), bumps) => {
                        let (_, value, _) = put(body.last()?, array)?;
                        let alike = matches!(&over.ty, Type::Array(t) | Type::List(t) if **t == *ty);
                        if body.len() == 1 && is_local(value, name) && alike {
                            let (_, _, counts) = put(body.last()?, array)?;
                            let mut all = bumps;
                            for k in counts.iter().filter_map(bumped) {
                                all.push(bump(k, long(false)?.written(s.line)?, s.line));
                            }
                            (whole(over), all)
                        } else {
                            (Piece::Loop(new), bumps)
                        }
                    }
                    other => other,
                };
                Some((piece, long(true)?, bumps))
            }
            _ => None,
        }
    }

    /// `for (i = n - 1; i >= 0; i--) all.push(a[i]);` for `for (i = 0; i < n; i++) all[n - 1 - i] = a[i];`
    fn back(&self, s: &Stmt, (i, more): (&str, i64), now: &Now, at: &Sum, long: &Sum) -> Option<Stmt> {
        let mut new = s.clone();
        let StmtKind::Block(block) = &mut new.kind else { return None };
        let [
            Stmt { kind: StmtKind::Let { init: Some(from), .. }, .. },
            Stmt { kind: StmtKind::Loop { cond: Some(cond), update, body, .. }, .. },
        ] = &mut block[..]
        else {
            return None;
        };
        let [only] = &body[..] else { return None };
        let (index, value, bumps) = put(only, &now.array)?;
        let round = Sum::of(local(ROUND, s.line));
        let last = self.sum(index, Some(now), true)?.and(long, -1).and(&Sum::number(1), 1).and(&round, 1);
        let all = long.counts() || at.is(&Sum::default()) && long.is(&now.total);
        if !bumps.is_empty() || !pure_or_there(value) || !last.is(at) || !all {
            return None;
        }
        let ExprKind::Binary { op, r: to, .. } = &mut cond.kind else { return None };
        let end = self.sum(to, None, false)?.and(&Sum::number(more - 1), 1).written(s.line)?;
        *op = BinOp::Ge;
        **to = std::mem::replace(from, end);
        let kind = ExprKind::Update {
            target: Box::new(local(i, s.line)),
            op: BinOp::Sub,
            value: Box::new(Expr { id: 0, ty: Type::I32, line: s.line, kind: ExprKind::Int(1) }),
            at: Type::I32,
            post: false,
        };
        let down = StmtKind::Expr(Expr { id: 0, ty: Type::I32, line: s.line, kind });
        *update = vec![Stmt { line: s.line, kind: down }];
        *body = vec![pushed(&now.array, value, s.line)];
        Some(new)
    }

    /// The loop, which gives one place after the other its value, as a stretch.
    fn rounds(
        &self,
        s: &Stmt,
        body: &[Stmt],
        now: &Now,
        at: &Sum,
        long: &dyn Fn(bool) -> Option<Sum>,
    ) -> Option<(Piece, Vec<Stmt>)> {
        let array = now.array.as_str();
        let known = long(true)?;
        // A loop that never runs leaves the places as they are.
        if !known.counts() && !(at.is(&Sum::default()) && known.is(&now.total)) {
            return None;
        }
        let i = body.iter().position(|s| names(s, array))?;
        let (index, value, bumps) = put(&body[i], array)?;
        let round = Sum::of(local(ROUND, s.line));
        let mut inside = now.clone();
        let mut counted: Vec<&str> = Vec::new();
        for k in body.iter().filter_map(bumped).chain(bumps.iter().filter_map(bumped)) {
            if counted.contains(&k) {
                return None;
            }
            counted.push(k);
            // It is one more after its place in the body.
            let early = body[..i].iter().filter_map(bumped).any(|b| b == k);
            let sum = now.at.get(k)?.and(&round, 1).and(&Sum::number(i64::from(early)), 1);
            inside.at.insert(k.to_string(), sum);
        }
        // What else is given a value there is not what a place goes by.
        for n in self.set.iter().filter(|n| !counted.contains(&n.as_str()) && assigns(body, n)) {
            if inside.at.remove(n).is_some() {
                return None;
            }
        }
        if names_any(&body[i + 1..], array)
            || skips(body, true, false)
            || !self.sum(index, Some(&inside), true)?.from_round()?.is(at)
        {
            return None;
        }
        let from = match &value.kind {
            ExprKind::Index { array: from, index } if is_place(from) && !sees(from, array) => {
                Some((&**from, &**index))
            }
            ExprKind::Op(op, args) if op == "list.get" && is_place(&args[0]) => Some((&args[0], &args[1])),
            _ => None,
        };
        let others = body.len() - 1 - body.iter().filter_map(bumped).count();
        if let Some((from, index)) = from
            && others == 0
            && matches!(&from.ty, Type::Array(t) | Type::List(t) if **t == value.ty)
        {
            let sums = |known| Some((self.sum(index, Some(&inside), known)?.from_round()?, long(known)?));
            if let Some(piece) = sums(true).and_then(|_| self.part(from, sums)) {
                let more = long(false)?.written(s.line)?;
                let bumps = counted.iter().map(|k| bump(k, more.clone(), s.line)).collect();
                return Some((piece, bumps));
            }
        }
        let mut new = s.clone();
        let inner = match &mut new.kind {
            StmtKind::Block(block) => match &mut block[1].kind {
                StmtKind::Loop { body, .. } => body,
                _ => return None,
            },
            StmtKind::Each { body, .. } => body,
            _ => return None,
        };
        let pushed = pushed(array, value, s.line);
        inner.splice(i..=i, std::iter::once(pushed).chain(bumps));
        Some((Piece::Loop(new), Vec::new()))
    }

    /// So many elements of `of` from a position on: `sums` gives both, with what the names in them stand
    /// for, or with the names.
    fn part(&self, of: &Expr, sums: impl Fn(bool) -> Option<(Sum, Sum)>) -> Option<Piece> {
        let (from, long) = sums(true)?;
        let to = from.and(&long, 1);
        let zero = from.is(&Sum::default());
        if zero && self.sum(&length_of(of), None, true)?.is(&to) {
            return Some(whole(of));
        }
        if !matches!(of.ty, Type::Array(_)) {
            return None;
        }
        let shorter = |known: Sum, named: Sum| if known.length() <= named.length() { known } else { named };
        let (named, more) = sums(false)?;
        let to = if self.sum(&length_of(of), None, true)?.is(&to) {
            length_of(of)
        } else {
            shorter(to, named.and(&more, 1)).written(of.line)?
        };
        // The last one says that the program copies so many elements: fewer than none are a wrong index.
        let sized = Expr { id: 0, ty: Type::Bool, line: of.line, kind: ExprKind::Bool(true) };
        let args = vec![of.clone(), shorter(from, named).written(of.line)?, to, sized];
        Some(Piece::Part(Expr {
            id: 0,
            ty: of.ty.clone(),
            line: of.line,
            kind: ExprKind::Op("array.copy_range".into(), args),
        }))
    }
}

/// `array.push(value);`
fn pushed(array: &str, value: &Expr, line: u32) -> Stmt {
    let place = Expr {
        id: 0,
        ty: Type::Array(Box::new(value.ty.clone())),
        line,
        kind: ExprKind::Local(array.to_string()),
    };
    let push = ExprKind::Op("array.push".into(), vec![place, value.clone()]);
    Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: Type::Void, line, kind: push }) }
}

/// Whether nothing can tell when it is worked out: it reads a place, or reckons with what it reads.
fn pure_or_there(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Index { array, index } => is_place(array) && pure(index),
        ExprKind::Op(op, args) if op == "list.get" || op == "str.char_at" => {
            is_place(&args[0]) && pure(&args[1])
        }
        ExprKind::Cast(e) | ExprKind::Unary { e, .. } => e.ty.is_prim() && pure_or_there(e),
        ExprKind::Binary { op, l, r } if !matches!(op, BinOp::Div | BinOp::Rem) => {
            pure_or_there(l) && pure_or_there(r)
        }
        _ => pure(e),
    }
}

/// All of a list or an array.
fn whole(of: &Expr) -> Piece {
    if matches!(of.ty, Type::Array(_)) { Piece::Whole(of.clone()) } else { Piece::Part(of.clone()) }
}

/// What has a name and stays the same while the array is filled.
fn is_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) => true,
        ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::This),
        _ => false,
    }
}

fn length_of(of: &Expr) -> Expr {
    let op = if matches!(of.ty, Type::Array(_)) { "array.len" } else { "len" };
    Expr { id: 0, ty: Type::I32, line: of.line, kind: ExprKind::Op(op.into(), vec![of.clone()]) }
}

/// `array[index] = value;`, with the local that `index` counts on: `array[k++] = value;`.
fn put<'a>(s: &'a Stmt, array: &str) -> Option<(&'a Expr, &'a Expr, Vec<Stmt>)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    let ExprKind::Index { array: to, index } = &target.kind else { return None };
    if !is_local(to, array) || sees(value, array) {
        return None;
    }
    match &index.kind {
        ExprKind::Update { target, op: BinOp::Add, value: by, post: true, .. }
            if matches!(by.kind, ExprKind::Int(1)) =>
        {
            let ExprKind::Local(k) = &target.kind else { return None };
            // The value would be worked out after that.
            (!sees(value, k)).then(|| (&**target, &**value, vec![bump(k, (**by).clone(), s.line)]))
        }
        _ => Some((index, value, Vec::new())),
    }
}

/// `k += more;`
fn bump(k: &str, more: Expr, line: u32) -> Stmt {
    let kind = ExprKind::Update {
        target: Box::new(local(k, line)),
        op: BinOp::Add,
        value: Box::new(more),
        at: Type::I32,
        post: false,
    };
    Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: Type::I32, line, kind }) }
}

/// `k` in `k += 1;`
fn bumped(s: &Stmt) -> Option<&str> {
    let StmtKind::Expr(Expr { kind: ExprKind::Update { target, op: BinOp::Add, value, .. }, .. }) = &s.kind
    else {
        return None;
    };
    match (&target.kind, &value.kind) {
        (ExprKind::Local(k), ExprKind::Int(1)) => Some(k),
        _ => None,
    }
}

fn names_any(all: &[Stmt], name: &str) -> bool {
    all.iter().any(|s| names(s, name))
}

fn name_of(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Local(n) if e.ty == Type::I32 => Some(n.clone()),
        _ => None,
    }
}

fn used_names(e: &Expr) -> Vec<String> {
    let mut out = Vec::new();
    walk_expr(e, &mut |e| out.extend(name_of(e)), &mut |_| {});
    out
}

/// Takes a number away that nothing asks for any more.
fn forget(body: &mut Vec<Stmt>, name: &str) {
    let only_sets = |s: &Stmt| match &s.kind {
        StmtKind::Let { name: n, init, .. } => n == name && init.as_ref().is_none_or(pure),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            is_local(target, name) && pure(value) && !sees(value, name)
        }
        StmtKind::Expr(Expr { kind: ExprKind::Update { target, value, .. }, .. }) => {
            is_local(target, name) && pure(value) && !sees(value, name)
        }
        _ => false,
    };
    let (mut all, mut set) = (0, 0);
    let mut defined = false;
    walk(body, &mut |e| all += usize::from(is_local(e, name)), &mut |s| {
        let sets = only_sets(s);
        set += usize::from(sets && !matches!(s.kind, StmtKind::Let { .. }));
        defined |= sets && matches!(s.kind, StmtKind::Let { .. });
    });
    if !defined || all != set {
        return;
    }
    fn without(body: &mut Vec<Stmt>, sets: &dyn Fn(&Stmt) -> bool) {
        body.retain(|s| !sets(s));
        for s in body {
            own_bodies(s, &mut |b| without(b, sets));
            inner_bodies(s, &mut |b| without(b, sets));
        }
    }
    without(body, &only_sets);
}
