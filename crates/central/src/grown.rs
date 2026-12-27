//! A list that Java code grows by hand is an array with room to spare and a count of the elements
//! in use, and a copy twice as long takes its place when it is full. Rust has a type for that: the
//! count is the length of the `Vec`, and what makes room goes.
//!
//! An array and a count become a list only where every use of both fits one. A position past the
//! count, which Java would find in the spare room, is then past the end.
//!
//! The arrays in an array can each have a count of their own, `next[a][degree[a]++] = b`: then each
//! of them becomes such a list ([`rows`]).

mod rows;

use crate::fill::same;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Field(String, String),
    Static(String, String),
    Local(MethodKey, String),
    /// Any element of it.
    Row(Box<Place>),
}

impl Place {
    fn of(e: &Expr, method: &MethodKey) -> Option<Place> {
        Some(match &e.kind {
            ExprKind::Field { class, name, .. } => Place::Field(class.clone(), name.clone()),
            ExprKind::Static { class, name } => Place::Static(class.clone(), name.clone()),
            ExprKind::Local(n) => Place::Local(method.clone(), n.clone()),
            ExprKind::Index { array, index } if pure(index) => match Place::of(array, method)? {
                Place::Row(_) => return None,
                of => Place::Row(Box::new(of)),
            },
            _ => return None,
        })
    }

    fn is(&self, e: &Expr) -> bool {
        match (self, &e.kind) {
            (Place::Field(c, n), ExprKind::Field { class, name, .. })
            | (Place::Static(c, n), ExprKind::Static { class, name }) => c == class && n == name,
            (Place::Local(_, n), ExprKind::Local(name)) => n == name,
            (Place::Row(of), ExprKind::Index { array, .. }) => of.is(array),
            _ => false,
        }
    }

    /// What holds it: itself, if it is no element of another array.
    fn holder(&self) -> &Place {
        if let Place::Row(of) = self { of } else { self }
    }

    fn is_local(&self, name: &str) -> bool {
        matches!(self, Place::Local(_, n) if n == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Pair {
    array: Place,
    count: Place,
}

pub fn grown(p: &mut Closed) {
    if crate::simplify::caught(p, "ArrayIndex") {
        return;
    }
    let mut pairs = BTreeSet::new();
    for (k, m) in &p.methods {
        appended(m.body.as_deref().unwrap_or_default(), k, &mut pairs);
    }
    for pair in &pairs {
        // Arrays side by side with one count stay as they are.
        if pairs.iter().filter(|o| o.count == pair.count || o.array == pair.array).count() == 1 {
            convert(p, pair);
        }
    }
}

/// The arrays that something appends to at a count, and their counts.
fn appended(body: &[Stmt], method: &MethodKey, out: &mut BTreeSet<Pair>) {
    let mut add = |array: &Expr, count: &Expr| {
        if array.ty.parts().len() == 1
            && matches!(array.ty, Type::Array(_))
            && count.ty == Type::I32
            && let (Some(array), Some(count)) = (Place::of(array, method), Place::of(count, method))
            && matches!(array, Place::Row(_)) == matches!(count, Place::Row(_))
            && std::mem::discriminant(array.holder()) == std::mem::discriminant(count.holder())
        {
            out.insert(Pair { array, count });
        }
    };
    let mut lists: Vec<&[Stmt]> = vec![body];
    let mut inner: Vec<&[Stmt]> = Vec::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } = &e.kind
                && let ExprKind::Index { array, index } = &target.kind
                && let Some((count, 1)) = step(index)
            {
                add(array, count);
            }
            match &e.kind {
                ExprKind::Lambda { body, .. } => inner.push(body),
                ExprKind::Match { arms, .. } => inner.extend(arms.iter().map(|a| &a.body[..])),
                _ => {}
            }
        },
        &mut |s| lists.extend(blocks(s)),
    );
    for pair in lists.iter().chain(&inner).flat_map(|l| l.windows(2)) {
        let [a, b] = pair else { unreachable!("windows of two") };
        let mut written = |s: &Stmt, count: &Expr| {
            if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &s.kind
                && let ExprKind::Index { array, index } = &target.kind
                && !matches!(index.kind, ExprKind::Int(_))
            {
                // `a[n] = x; n++;`, or `int i = n; n++; a[i] = x;`, which is tested when it is rewritten.
                if same(index, count) || matches!(index.kind, ExprKind::Local(_)) {
                    add(array, count);
                }
            }
        };
        // `a[i] = x; n = i + 1;`
        if let Some((count, _)) = rows::one_more(b) {
            written(a, count);
        }
        if let Some((count, 1)) = stepped(b) {
            written(a, count);
        }
        let before = match &a.kind {
            StmtKind::Let { init: Some(e), .. } => step(e),
            _ => stepped(a),
        };
        if let Some((count, 1)) = before {
            written(b, count);
        }
    }
}

/// The lists of statements directly in a statement.
pub fn blocks(s: &Stmt) -> Vec<&[Stmt]> {
    match &s.kind {
        StmtKind::If { t, e, .. } => vec![t, e],
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => vec![body],
        StmtKind::Try { body, catches, last, .. } => {
            let mut out: Vec<&[Stmt]> = vec![body, last];
            out.extend(catches.iter().map(|c| &c.body[..]));
            out
        }
        _ => Vec::new(),
    }
}

/// The place that `e` adds one to, or takes one from, if it does nothing else.
fn step(e: &Expr) -> Option<(&Expr, i64)> {
    let sign = |op: BinOp| match op {
        BinOp::Add => Some(1),
        BinOp::Sub => Some(-1),
        _ => None,
    };
    match &e.kind {
        ExprKind::Update { target, op, value, .. } if matches!(value.kind, ExprKind::Int(1)) => {
            Some((target, sign(*op)?))
        }
        ExprKind::Assign { target, value } => match &value.kind {
            ExprKind::Binary { op, l, r } if matches!(r.kind, ExprKind::Int(1)) && same(l, target) => {
                Some((target, sign(*op)?))
            }
            _ => None,
        },
        _ => None,
    }
}

fn stepped(s: &Stmt) -> Option<(&Expr, i64)> {
    if let StmtKind::Expr(e) = &s.kind { step(e) } else { None }
}

fn convert(p: &mut Closed, pair: &Pair) {
    let mut keys: Vec<MethodKey> = match pair.array.holder() {
        Place::Local(k, _) => vec![k.clone()],
        _ => p.methods.keys().cloned().collect(),
    };
    let ours = |body: &[Stmt]| {
        let mut found = false;
        let (array, count) = (pair.array.holder(), pair.count.holder());
        walk(body, &mut |e| found |= array.is(e) || count.is(e), &mut |_| {});
        found
    };
    keys.retain(|k| ours(p.methods[k].body.as_deref().unwrap_or_default()));
    let mut it = Grow { pair, reach: HashSet::new(), room: HashSet::new(), fits: true };
    if !matches!(pair.array.holder(), Place::Local(..)) {
        it.reach = reaching(p, &keys);
        let named =
            |name: &str| p.methods.iter().filter(|(k, _)| k.1 == name).map(|(_, m)| m).collect::<Vec<_>>();
        let makes = |m: &&Method| {
            m.kind != MethodKind::Ctor
                && m.ret == Type::Void
                && it.makes_room(m.body.as_deref().unwrap_or_default())
        };
        let room = keys.iter().filter(|k| named(&k.1).iter().all(makes)).map(|k| k.1.clone()).collect();
        it.room = room;
    }
    let mut new = Vec::new();
    for k in &keys {
        let m = &p.methods[k];
        let mut body = m.body.clone().unwrap_or_default();
        it.by_place(&mut body);
        if matches!(pair.array, Place::Row(_)) {
            it.rows(&p.statics, &mut body);
        }
        it.block(&mut body, m.kind == MethodKind::Ctor);
        it.finish(&mut body);
        if !it.fits {
            return;
        }
        new.push((k.clone(), body));
    }
    if let (Place::Static(ac, an), Place::Static(nc, nn)) = (pair.array.holder(), pair.count.holder()) {
        let at = |c: &str, n: &str| p.statics.iter().position(|s| s.class == c && s.name == n);
        let (Some(a), Some(n)) = (at(ac, an), at(nc, nn)) else { return };
        let rows = matches!(pair.array, Place::Row(_));
        let starts =
            |e: &Expr| if rows { rows::sizes(e).is_some() } else { matches!(e.kind, ExprKind::Int(0)) };
        if !p.statics[n].init.as_ref().is_none_or(starts) {
            return;
        }
        let made = if rows { rows::empty_rows } else { empty };
        let Some(init) = p.statics[a].init.as_ref().and_then(made) else { return };
        p.statics[a].init = Some(init);
        p.statics.remove(n);
    }
    if let Place::Field(class, name) = pair.count.holder() {
        let Some(c) = p.classes.get_mut(class) else { return };
        c.fields.retain(|f| f.is_static || f.name != *name);
    }
    let mut idle = HashSet::new();
    for (k, body) in new {
        let m = p.methods.get_mut(&k).expect("a key");
        if body.is_empty() && m.ret == Type::Void && m.kind != MethodKind::Ctor && k != p.entry {
            idle.insert(k.1.clone());
        }
        m.body = Some(body);
    }
    // The methods that only made room do nothing any more.
    idle.retain(|name| {
        p.methods
            .iter()
            .filter(|(k, _)| k.1 == *name)
            .all(|(_, m)| m.body.as_ref().is_some_and(|b| b.is_empty()) && m.kind != MethodKind::Ctor)
    });
    if !idle.is_empty() {
        for m in p.methods.values_mut() {
            without(m.body.get_or_insert_default(), &idle);
        }
    }
}

/// `return Arrays.copyOf(a, n);` returns the list itself.
fn leaving(body: &mut [Stmt], array: &Place) {
    for s in body {
        if let StmtKind::Return(Some(e)) = &mut s.kind
            && let ExprKind::Op(name, args) = &mut e.kind
            && name == "array.clone"
            && array.is(&args[0])
        {
            *e = args.remove(0);
        }
        inside(s, &mut |b| leaving(b, array));
    }
}

/// Drops the calls of methods that do nothing.
fn without(body: &mut Vec<Stmt>, idle: &HashSet<String>) {
    body.retain(|s| {
        !matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Call { method, recv, args, .. }, .. })
            if idle.contains(method) && recv.iter().map(|r| &**r).chain(args).all(pure))
    });
    for s in body {
        inside(s, &mut |b| without(b, idle));
        inner_bodies(s, &mut |body| without(body, idle));
    }
}

/// Calls `f` on the lists of statements directly in `s`.
fn inside(s: &mut Stmt, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    match &mut s.kind {
        StmtKind::If { t, e, .. } => {
            f(t);
            f(e);
        }
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => f(body),
        StmtKind::Try { body, catches, last, .. } => {
            f(body);
            catches.iter_mut().for_each(|c| f(&mut c.body));
            f(last);
        }
        _ => {}
    }
}

/// The names of the methods that come to one of `keys`.
fn reaching(p: &Closed, keys: &[MethodKey]) -> HashSet<String> {
    // The names of the methods that call one of a name.
    let mut callers: HashMap<&str, Vec<&str>> = HashMap::new();
    for (k, m) in &p.methods {
        let mut called = |name| {
            let all: &mut Vec<&str> = callers.entry(name).or_default();
            if all.last() != Some(&k.1.as_str()) {
                all.push(&k.1);
            }
        };
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::Call { method: name, .. } | ExprKind::New { ctor: name, .. } => called(name),
                _ => {}
            },
            &mut |_| {},
        );
    }
    let mut names: HashSet<String> = HashSet::new();
    let mut open: Vec<&str> = keys.iter().map(|k| k.1.as_str()).collect();
    while let Some(name) = open.pop() {
        if names.insert(name.to_string()) {
            open.extend(callers.get(name).into_iter().flatten());
        }
    }
    names
}

/// The list that starts empty where the array was made; its size is what there is room for.
fn empty(new: &Expr) -> Option<Expr> {
    let ExprKind::NewArray(dims) = &new.kind else { return None };
    let [size] = &dims[..] else { return None };
    let mut room = size.clone();
    if matches!(room.kind, ExprKind::Int(0..=64)) {
        room.kind = ExprKind::Int(0);
    }
    pure(size).then(|| Expr { kind: ExprKind::Op("array.empty".into(), vec![room]), ..new.clone() })
}

struct Grow<'a> {
    pair: &'a Pair,
    /// The methods that can come to the array or the count.
    reach: HashSet<String>,
    /// Those that only make room.
    room: HashSet<String>,
    fits: bool,
}

impl Grow<'_> {
    /// The array and the position that `e` reads or changes.
    fn at<'e>(&self, e: &'e Expr) -> Option<(&'e Expr, &'e Expr)> {
        match &e.kind {
            ExprKind::Index { array, index } if self.pair.array.is(array) => Some((array, index)),
            _ => None,
        }
    }

    /// Whether the array and the count are those of one object.
    fn together(&self, array: &Expr, count: &Expr) -> bool {
        fn of_one(array: &Expr, count: &Expr) -> bool {
            match (&array.kind, &count.kind) {
                (ExprKind::Field { obj: a, .. }, ExprKind::Field { obj: b, .. }) => same(a, b),
                (ExprKind::Index { array: a, index: i }, ExprKind::Index { array: b, index: j }) => {
                    same(i, j) && of_one(a, b)
                }
                _ => true,
            }
        }
        self.pair.array.is(array) && self.pair.count.is(count) && of_one(array, count)
    }

    /// The array that belongs to a count.
    fn array_of(&self, count: &Expr, like: &Expr) -> Expr {
        let mut array = like.clone();
        if let (ExprKind::Field { obj, .. }, ExprKind::Field { obj: of, .. }) = (&mut array.kind, &count.kind)
        {
            *obj = of.clone();
        }
        array
    }

    /// Whether running `e` can come to the array or the count.
    fn touches(&self, e: &Expr) -> bool {
        let mut found = false;
        let (array, count) = (self.pair.array.holder(), self.pair.count.holder());
        walk_expr(
            e,
            &mut |e| {
                found |= count.is(e)
                    || array.is(e)
                    || match &e.kind {
                        ExprKind::Call { method, .. } => self.reach.contains(method),
                        ExprKind::New { ctor, .. } => self.reach.contains(ctor),
                        ExprKind::Op(name, _) => !self.reach.is_empty() && name.starts_with("fn."),
                        _ => false,
                    }
            },
            &mut |_| {},
        );
        found
    }

    /// `a[index] = value;`, by its parts.
    fn put<'e>(&self, s: &'e Stmt) -> Option<(&'e Expr, &'e Expr, &'e Expr)> {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
            return None;
        };
        let (array, index) = self.at(target)?;
        Some((array, index, value))
    }

    /// `count - 1`
    fn below(&self, e: &Expr, array: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Binary { op: BinOp::Sub, l, r }
            if self.together(array, l) && matches!(r.kind, ExprKind::Int(1)))
    }

    /// Whether the statements only put a longer copy in the place of the array.
    fn makes_room(&self, body: &[Stmt]) -> bool {
        let mut locals = Vec::new();
        let mut copies = Vec::new();
        self.room(body, &mut locals, &mut copies) == Some(true)
    }

    /// Whether working it out does nothing. That there is such a list, and such a count, is known.
    fn is_pure(&self, e: &Expr) -> bool {
        let mut e = e.clone();
        rewrite(&mut e, &mut |e| {
            let place = self.pair.array.is(e) || self.pair.count.is(e);
            if place && matches!(e.kind, ExprKind::Index { .. }) {
                *e = Expr { kind: ExprKind::Int(0), ..e.clone() };
            }
        });
        pure(&e)
    }

    /// The same, step by step: whether the copy is in its place, or `None` if anything else happens.
    fn room(&self, body: &[Stmt], locals: &mut Vec<String>, copies: &mut Vec<String>) -> Option<bool> {
        let (array, count) = (&self.pair.array, &self.pair.count);
        let copy = |e: &Expr| {
            matches!(&e.kind, ExprKind::Op(name, args)
                if name == "array.copy_of" && array.is(&args[0]) && self.is_pure(&args[1]))
        };
        let whole = |e: &Expr| {
            count.is(e)
                || matches!(&e.kind, ExprKind::Op(n, a) if matches!(n.as_str(), "len" | "array.len") && array.is(&a[0]))
        };
        let zero = |e: &Expr| matches!(e.kind, ExprKind::Int(0));
        let mut done = false;
        for s in body {
            match &s.kind {
                StmtKind::Let { name, init: Some(e), .. } => {
                    if copy(e) {
                        copies.push(name.clone());
                    } else if !matches!(&e.kind, ExprKind::NewArray(d) if d.iter().all(|e| self.is_pure(e)))
                        && !self.is_pure(e)
                    {
                        return None;
                    }
                    locals.push(name.clone());
                }
                StmtKind::Block(b) => {
                    // `for (int i = 0; i < n; i++) b[i] = a[i];`
                    if let [
                        Stmt { kind: StmtKind::Let { name: i, init: Some(from), .. }, .. },
                        Stmt {
                            kind: StmtKind::Loop { cond: Some(cond), update, body, after: false, .. },
                            ..
                        },
                    ] = &b[..]
                        && zero(from)
                        && let ExprKind::Binary { op: BinOp::Lt, l, r } = &cond.kind
                        && matches!(&l.kind, ExprKind::Local(n) if n == i)
                        && whole(r)
                        && let [next] = &update[..]
                        && matches!(stepped(next), Some((e, 1)) if same(e, l))
                        && let [
                            Stmt {
                                kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }),
                                ..
                            },
                        ] = &body[..]
                        && let ExprKind::Index { array: to, index } = &target.kind
                        && let ExprKind::Local(to) = &to.kind
                        && locals.contains(to)
                        && matches!(self.at(value), Some((_, at)) if same(at, l) && same(index, l))
                    {
                        copies.push(to.clone());
                    } else {
                        done |= self.room(b, locals, copies)?;
                    }
                }
                StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. })
                    if name == "array.copy"
                        && array.is(&args[0])
                        && zero(&args[1])
                        && zero(&args[3])
                        && whole(&args[4]) =>
                {
                    let ExprKind::Local(to) = &args[2].kind else { return None };
                    if !locals.contains(to) {
                        return None;
                    }
                    copies.push(to.clone());
                }
                StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if array.is(target) => {
                    if !copy(value) && !matches!(&value.kind, ExprKind::Local(n) if copies.contains(n)) {
                        return None;
                    }
                    done = true;
                }
                StmtKind::Expr(Expr {
                    kind: ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. },
                    ..
                }) if matches!(&target.kind, ExprKind::Local(n) if locals.contains(n))
                    && self.is_pure(value) => {}
                StmtKind::Expr(Expr { kind: ExprKind::Call { method, recv, args, .. }, .. })
                    if self.room.contains(method) && recv.iter().map(|r| &**r).chain(args).all(pure) =>
                {
                    done = true;
                }
                StmtKind::If { c, t, e } if self.is_pure(c) => {
                    done |= self.room(t, locals, copies)?;
                    done |= self.room(e, locals, copies)?;
                }
                StmtKind::Loop { cond: Some(c), body, update, .. } if self.is_pure(c) => {
                    if self.room(body, locals, copies)? || self.room(update, locals, copies)? {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        Some(done)
    }

    fn op(name: &str, args: Vec<Expr>, ty: Type, line: u32) -> Expr {
        Expr { id: 0, ty, line, kind: ExprKind::Op(name.into(), args) }
    }

    fn run(name: &str, args: Vec<Expr>, line: u32) -> Stmt {
        Stmt { line, kind: StmtKind::Expr(Self::op(name, args, Type::Void, line)) }
    }

    fn block(&mut self, body: &mut Vec<Stmt>, constructor: bool) {
        if self.makes_room(body) {
            body.clear();
            return;
        }
        body.retain(|s| {
            !matches!(s.kind, StmtKind::If { .. } | StmtKind::Block(_))
                || !self.makes_room(std::slice::from_ref(s))
        });
        self.starts(body, constructor);
        let mut out = Vec::with_capacity(body.len());
        let mut rest = std::mem::take(body);
        rest.reverse();
        while !rest.is_empty() {
            if !self.whole(&mut rest, &mut out) {
                out.push(rest.pop().expect("not empty"));
            }
        }
        for s in &mut out {
            inside(s, &mut |b| self.block(b, false));
            inner_bodies(s, &mut |body| self.block(body, false));
        }
        *body = out;
    }

    /// Where the list starts: the array is made, and the count set to zero.
    fn starts(&mut self, body: &mut Vec<Stmt>, constructor: bool) {
        let (array, count) = (&self.pair.array, &self.pair.count);
        let zero = |s: &Stmt| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } if count.is_local(name) => {
                matches!(e.kind, ExprKind::Int(0))
            }
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if count.is(target) => {
                matches!(value.kind, ExprKind::Int(0))
            }
            _ => false,
        };
        let made = |s: &Stmt| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } if array.is_local(name) => empty(e),
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if array.is(target) => {
                empty(value)
            }
            _ => None,
        };
        let new = body.iter().position(|s| made(s).is_some());
        let start = body.iter().position(zero);
        let apart = |body: &[Stmt], a: usize, b: usize| {
            let mut found = false;
            walk(&body[a.min(b) + 1..a.max(b)], &mut |e| found |= self.touches(e), &mut |_| {});
            found
        };
        if let Some(at) = new
            && (constructor
                || matches!(body[at].kind, StmtKind::Let { .. })
                || start.is_some_and(|z| !apart(body, at, z)))
        {
            let list = made(&body[at]).expect("just found");
            match &mut body[at].kind {
                StmtKind::Let { init, .. } => *init = Some(list),
                StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => **value = list,
                _ => unreachable!("matched above"),
            }
        }
        let Some(z) = start else { return };
        if new.is_some_and(|at| !apart(body, at, z)) {
            body.remove(z);
        } else if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &body[z].kind {
            let like = self.example(target);
            body[z] = Self::run("clear", vec![like], body[z].line);
        } else if let Place::Local(_, n) = array {
            let line = body[z].line;
            let list = Expr { id: 0, ty: self.type_of_array(), line, kind: ExprKind::Local(n.clone()) };
            body[z] = Self::run("clear", vec![list], line);
        }
    }

    /// The type of the array is only known where the program names it.
    fn type_of_array(&self) -> Type {
        Type::Array(Box::new(Type::Any))
    }

    /// The array that belongs to a count, where nothing around names it.
    fn example(&self, count: &Expr) -> Expr {
        self.beside(&self.pair.array, count)
    }

    fn beside(&self, array: &Place, count: &Expr) -> Expr {
        let mut ty = self.type_of_array();
        let kind = match (array, &count.kind) {
            (Place::Field(class, name), ExprKind::Field { obj, .. }) => {
                ExprKind::Field { obj: obj.clone(), class: class.clone(), name: name.clone() }
            }
            (Place::Static(class, name), _) => ExprKind::Static { class: class.clone(), name: name.clone() },
            (Place::Local(_, n), _) => ExprKind::Local(n.clone()),
            (Place::Row(of), ExprKind::Index { array, index }) => {
                let mut of = self.beside(of, array);
                of.ty = Type::Array(Box::new(ty.clone()));
                ExprKind::Index { array: Box::new(of), index: index.clone() }
            }
            _ => unreachable!("both are of one kind"),
        };
        if let ExprKind::Index { array, .. } = &kind
            && let Type::Array(row) = &array.ty
        {
            ty = (**row).clone();
        }
        Expr { id: 0, ty, line: count.line, kind }
    }

    /// Takes the next statements off `rest`, which is in reverse, if together they are one step of a
    /// list.
    fn whole(&mut self, rest: &mut Vec<Stmt>, out: &mut Vec<Stmt>) -> bool {
        let n = rest.len();
        let s = |i: usize| n.checked_sub(i + 1).map(|i| &rest[i]);
        let line = rest[n - 1].line;
        let null = |e: &Expr| {
            matches!(e.kind, ExprKind::Null | ExprKind::Int(0) | ExprKind::Float(_) | ExprKind::Bool(false))
        };
        // `a[n++] = x;` and `a[--n] = null;`
        if let Some((array, index, value)) = s(0).and_then(|s| self.put(s))
            && let Some((count, by)) = step(index)
            && self.together(array, count)
        {
            let post = matches!(index.kind, ExprKind::Update { post: true, .. });
            if by == 1 && post && !self.touches(value) {
                out.push(Self::run("array.push", vec![array.clone(), value.clone()], line));
                rest.pop();
                return true;
            }
            if by == -1 && !post && null(value) {
                out.push(Self::run("list.remove_last", vec![array.clone()], line));
                rest.pop();
                return true;
            }
        }
        // `a[i] = a[--n];`
        if let Some((array, at, value)) = s(0).and_then(|s| self.put(s))
            && let Some((from, last)) = self.at(value)
            && let Some((count, -1)) = step(last)
            && !matches!(last.kind, ExprKind::Update { post: true, .. })
            && self.together(array, count)
            && same(array, from)
            && pure(at)
            && !self.touches(at)
        {
            let (array, at) = (array.clone(), at.clone());
            rest.pop();
            self.last_to(array, at, out, line);
            return true;
        }
        // `a[n] = x; n++;`
        if let Some((array, index, value)) = s(0).and_then(|s| self.put(s))
            && self.together(array, index)
            && matches!(s(1).and_then(stepped), Some((c, 1)) if same(c, index))
            && !self.touches(value)
        {
            out.push(Self::run("array.push", vec![array.clone(), value.clone()], line));
            rest.truncate(n - 2);
            return true;
        }
        // `n++; a[n - 1] = x;`
        if let Some((count, 1)) = s(0).and_then(stepped)
            && let Some((array, index, value)) = s(1).and_then(|s| self.put(s))
            && self.together(array, count)
            && self.below(index, array)
            && !self.touches(value)
        {
            out.push(Self::run("array.push", vec![array.clone(), value.clone()], line));
            rest.truncate(n - 2);
            return true;
        }
        // `int i = n; n++; a[i] = x;`, in one of the two orders.
        if let Some(Stmt { kind: StmtKind::Let { name, init: Some(count), .. }, .. }) = s(0)
            && let Some(found) = [(1, 2), (2, 1)].into_iter().find_map(|(inc, put)| {
                let (array, index, value) = s(put).and_then(|s| self.put(s))?;
                (matches!(s(inc).and_then(stepped), Some((c, 1)) if same(c, count))
                    && self.together(array, count)
                    && matches!(&index.kind, ExprKind::Local(i) if i == name)
                    && !self.touches(value))
                .then(|| Self::run("array.push", vec![array.clone(), value.clone()], line))
            })
        {
            out.push(rest.pop().expect("not empty"));
            out.push(found);
            rest.truncate(n - 3);
            return true;
        }
        // `int i = n++; a[i] = x;`
        if let Some(Stmt { kind: StmtKind::Let { name, init: Some(init), .. }, .. }) = s(0)
            && matches!(init.kind, ExprKind::Update { post: true, .. })
            && let Some((count, 1)) = step(init)
            && let Some((array, index, value)) = s(1).and_then(|s| self.put(s))
            && self.together(array, count)
            && matches!(&index.kind, ExprKind::Local(i) if i == name)
            && !self.touches(value)
        {
            let push = Self::run("array.push", vec![array.clone(), value.clone()], line);
            let count = Expr { ty: init.ty.clone(), ..count.clone() };
            let mut first = rest.pop().expect("not empty");
            if let StmtKind::Let { init, .. } = &mut first.kind {
                *init = Some(count);
            }
            rest.pop();
            out.extend([first, push]);
            return true;
        }
        // The elements after a position move up or down by one.
        if let Some(Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }), .. }) = s(0)
            && name == "array.copy"
            && self.pair.array.is(&args[0])
            && self.pair.array.is(&args[2])
            && same(&args[0], &args[2])
        {
            let after = |a: &Expr, b: &Expr| {
                matches!(&a.kind, ExprKind::Binary { op: BinOp::Add, l, r } if same(l, b) && matches!(r.kind, ExprKind::Int(1)))
                    || matches!((&a.kind, &b.kind), (ExprKind::Int(a), ExprKind::Int(b)) if *a == b + 1)
            };
            let array = args[0].clone();
            if after(&args[1], &args[3]) {
                let gone = match s(1).map(|s| (stepped(s), self.put(s))) {
                    Some((Some((c, -1)), _)) if self.together(&array, c) => 2,
                    Some((_, Some((_, index, value)))) if null(value) => match step(index) {
                        Some((c, -1)) if self.together(&array, c) => 2,
                        _ => 0,
                    },
                    _ => 0,
                };
                if gone > 0 {
                    let mut gone = gone;
                    // `a[n] = null;` after it.
                    if matches!(s(2).and_then(|s| self.put(s)), Some((a, i, v)) if self.together(a, i) && null(v))
                    {
                        gone += 1;
                    }
                    let at = args[3].clone();
                    rest.truncate(n - gone);
                    // `T old = a[i];` before it.
                    if let Some(Stmt { kind: StmtKind::Let { init: Some(e), .. }, .. }) = out.last_mut()
                        && matches!(self.at(e), Some((a, i)) if same(a, &array) && same(i, &at))
                        && pure(&at)
                    {
                        *e = Self::op("list.remove_at", vec![array, at], e.ty.clone(), line);
                    } else {
                        out.push(Self::run("list.remove_at", vec![array, at], line));
                    }
                    return true;
                }
            }
            if after(&args[3], &args[1]) {
                let found = [(1, 2), (2, 1)].into_iter().find_map(|(put, inc)| {
                    let (_, index, value) = s(put).and_then(|s| self.put(s))?;
                    (matches!(s(inc).and_then(stepped), Some((c, 1)) if self.together(&array, c))
                        && same(index, &args[1])
                        && !self.touches(value))
                    .then(|| {
                        Self::run("list.insert", vec![array.clone(), args[1].clone(), value.clone()], line)
                    })
                });
                if let Some(insert) = found {
                    out.push(insert);
                    rest.truncate(n - 3);
                    return true;
                }
            }
        }
        // `n--;`, and what reads the element that it leaves out.
        if let Some((count, -1)) = s(0).and_then(stepped)
            && self.pair.count.is(count)
        {
            let count = count.clone();
            return self.shorter(rest, out, &count);
        }
        false
    }

    /// The last element goes where the one at `at` was, unless it is that one.
    fn last_to(&self, array: Expr, at: Expr, out: &mut Vec<Stmt>, line: u32) {
        // `T x = a[i];` before it.
        if let Some(Stmt { kind: StmtKind::Let { init: Some(e), .. }, .. }) = out.last_mut()
            && matches!(self.at(e), Some((b, i)) if same(&array, b) && same(&at, i))
        {
            *e = Self::op("list.swap_remove", vec![array, at], e.ty.clone(), e.line);
        } else {
            out.push(Self::run("list.swap_remove", vec![array, at], line));
        }
    }

    /// `n--;`: the statements that read `a[n]` come first, and then the last element goes.
    fn shorter(&mut self, rest: &mut Vec<Stmt>, out: &mut Vec<Stmt>, count: &Expr) -> bool {
        let n = rest.len();
        let line = rest[n - 1].line;
        let array = self.array_of(count, &self.example(count));
        let left = |g: &Self, e: &Expr| matches!(g.at(e), Some((a, i)) if g.together(a, i) && same(i, count));
        let (mut last, mut all, mut perhaps) = (0, 0, false);
        for i in 1..n {
            let s = &rest[n - 1 - i];
            let (mut reads, mut others) = (0, 0);
            let mut changes =
                !matches!(s.kind, StmtKind::Let { .. } | StmtKind::Expr(_) | StmtKind::Return(_));
            walk_stmt(
                s,
                &mut |e| {
                    reads += usize::from(left(self, e));
                    others += usize::from(self.pair.count.is(e));
                    changes |= match &e.kind {
                        ExprKind::Assign { target, .. } => left(self, target),
                        ExprKind::Update { .. } => true,
                        ExprKind::Call { method, .. } => self.reach.contains(method),
                        ExprKind::New { ctor, .. } => self.reach.contains(ctor),
                        ExprKind::Op(name, _) => name.starts_with("fn."),
                        _ => false,
                    };
                    perhaps |= matches!(
                        e.kind,
                        ExprKind::Cond { .. } | ExprKind::Logic { .. } | ExprKind::Lambda { .. }
                    );
                },
                &mut |_| {},
            );
            // `a[n] = null;` forgets what is gone.
            if let Some((a, index, value)) = self.put(s)
                && self.together(a, index)
                && matches!(value.kind, ExprKind::Null | ExprKind::Int(0) | ExprKind::Float(_))
            {
                rest.remove(n - 1 - i);
                break;
            }
            if changes || others != reads {
                break;
            }
            if reads > 0 {
                last = i;
                all += reads;
            }
            if matches!(s.kind, StmtKind::Return(_)) {
                // Nothing runs after it.
                perhaps |= reads > 1;
                if perhaps && reads > 0 {
                    self.fits = false;
                }
                break;
            }
        }
        let n = rest.len();
        let element = |e: &Expr| e.ty.clone();
        // `T x = a[n - 1]; n--;`
        if last == 0
            && let Some(Stmt { kind: StmtKind::Let { init: Some(e), .. }, .. }) = out.last_mut()
            && let Some((a, index)) = self.at(e)
            && self.together(a, count)
            && self.below(index, a)
        {
            *e = Self::op("list.remove_last", vec![a.clone()], element(e), e.line);
            rest.pop();
            return true;
        }
        // `n--; a[i] = a[n];`
        if last == 1
            && let Some((a, at, value)) = self.put(&rest[n - 2])
            && left(self, value)
            && pure(at)
            && !self.touches(at)
        {
            let (a, at) = (a.clone(), at.clone());
            rest.truncate(n - 2);
            self.last_to(a, at, out, line);
            return true;
        }
        rest.pop();
        // What is read once is taken there.
        let once = all == 1 && !perhaps;
        for _ in 0..last {
            let mut s = rest.pop().expect("counted");
            let list = array.clone();
            let pair = self.pair;
            rewrite_stmt(&mut s, &mut |e| {
                if matches!(&e.kind, ExprKind::Index { array, index } if pair.array.is(array) && same(index, count))
                {
                    let name = if once { "list.remove_last" } else { "list.last" };
                    e.kind = ExprKind::Op(name.into(), vec![list.clone()]);
                }
            });
            out.push(s);
        }
        if !once {
            out.push(Self::run("list.remove_last", vec![array], line));
        }
        true
    }

    /// Rewrites the single uses that are left, and finds those that no list has.
    fn finish(&mut self, body: &mut Vec<Stmt>) {
        let pair = self.pair;
        let (array, count) = (&pair.array, &pair.count);
        let grow = &*self;
        // The type of the array, wherever the program says it.
        let mut ty = None;
        walk(
            body,
            &mut |e| {
                if array.is(e) && !e.ty.vague() {
                    ty = Some(e.ty.clone());
                }
            },
            &mut |_| {},
        );
        // What looks at the spare room as well.
        let mut fits = true;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind
                    && matches!(
                        name.as_str(),
                        "array.clone" | "array.sort" | "array.fill" | "array.len" | "len"
                    )
                {
                    fits &= !array.is(&args[0]);
                }
            },
            &mut |_| {},
        );
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Index { array: a, index } = &e.kind
                && let Some((c, -1)) = step(index)
                && matches!(index.kind, ExprKind::Update { post: false, .. })
                && grow.together(a, c)
            {
                e.kind = ExprKind::Op("list.remove_last".into(), vec![(**a).clone()]);
            }
            let ExprKind::Op(name, args) = &mut e.kind else { return };
            let zero = |e: &Expr| matches!(e.kind, ExprKind::Int(0));
            let part = |args: &[Expr]| zero(&args[1]) && grow.together(&args[0], &args[2]);
            if args.first().is_none_or(|a| !array.is(a)) {
                return;
            }
            match name.as_str() {
                "array.copy_of" if grow.together(&args[0], &args[1]) => {
                    *name = "array.clone".into();
                    args.truncate(1);
                }
                "array.copy_range" if part(args) => {
                    *name = "array.clone".into();
                    args.truncate(1);
                }
                "array.sort_range" if part(args) => {
                    *name = "array.sort".into();
                    args.truncate(1);
                }
                "array.sort_range_by" if part(args) => {
                    *name = "array.sort_by".into();
                    args.drain(1..3);
                }
                "array.fill_range" if part(args) => {
                    *name = "array.fill".into();
                    args.drain(1..3);
                }
                _ => {}
            }
        });
        // Every use of the array has to be one that a list has too.
        let (mut named, mut known, mut lets) = (0, 0, true);
        walk(
            body,
            &mut |e| {
                named += usize::from(array.is(e));
                match &e.kind {
                    ExprKind::Index { array: a, index } if array.is(a) => {
                        known += 1;
                        // What is at the count, or at a place that the program knows without it, is
                        // in the spare room.
                        fits &= !count.is(index) && !matches!(index.kind, ExprKind::Int(1..));
                    }
                    ExprKind::Assign { target, value } if array.is(target) => {
                        known += usize::from(matches!(&value.kind, ExprKind::Op(n, _) if n == "array.empty"));
                    }
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        fits &= !count.is(target);
                    }
                    ExprKind::Op(name, args)
                        if matches!(
                            name.as_str(),
                            "array.push"
                                | "list.remove_last"
                                | "list.last"
                                | "list.swap_remove"
                                | "clear"
                                | "list.insert"
                                | "list.remove_at"
                                | "array.clone"
                                | "array.sort"
                                | "array.fill"
                        ) =>
                    {
                        known += args.first().map_or(0, |a| usize::from(array.is(a)));
                    }
                    // The other array gets a part of this one.
                    ExprKind::Op(name, args) if name == "array.copy" => {
                        known += usize::from(array.is(&args[0]) && !array.is(&args[2]));
                    }
                    _ => {}
                }
            },
            &mut |s| {
                if let StmtKind::Let { name, init, .. } = &s.kind {
                    lets &= !count.is_local(name);
                    lets &= !array.is_local(name)
                        || matches!(init.as_ref().map(|e| &e.kind), Some(ExprKind::Op(n, _)) if n == "array.empty");
                }
            },
        );
        let ty = ty.unwrap_or(Type::Array(Box::new(Type::Any)));
        rewrite_stmts(body, &mut |e| {
            if array.is(e) {
                rows::set_type(e, &ty);
            }
            if count.is(e) {
                let mut list = grow.example(e);
                rows::set_type(&mut list, &ty);
                *e = Self::op("array.len", vec![list], Type::I32, e.line);
            }
            // `n > 0` and its like.
            if let ExprKind::Binary { op, l, r } = &e.kind
                && let (ExprKind::Op(name, args), ExprKind::Int(than)) = (&l.kind, &r.kind)
                && name == "array.len"
                && array.is(&args[0])
                && let Some(empty) = match (op, than) {
                    (BinOp::Eq | BinOp::Le, 0) | (BinOp::Lt, 1) => Some(true),
                    (BinOp::Ne | BinOp::Gt, 0) | (BinOp::Ge, 1) => Some(false),
                    _ => None,
                }
            {
                let test = Self::op("is_empty", args.clone(), Type::Bool, e.line);
                *e = if empty {
                    test
                } else {
                    Expr { kind: ExprKind::Unary { op: UnOp::Not, e: Box::new(test) }, ..e.clone() }
                };
            }
        });
        self.fits &= fits && lets && named == known;
        // Nobody needs a copy of what ends here.
        if let Place::Local(..) = array {
            leaving(body, array);
        }
    }
}
