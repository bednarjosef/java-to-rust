//! A queue whose order looks at something beside its elements, as that of the nodes of a graph by
//! `dist[node]`. An order in Rust sees nothing but the elements, so what it looks at comes along with
//! each of them: `open.push(Reverse((dist[node], node)))`. That is the same as long as nothing changes
//! for an element that waits, and Java promises no order at all where something does.

use crate::dissolve::Numbers;
use crate::generate::{THEN, same_value, steps_of, unwrapped};
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// What names a queue, or something that its order looks at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    Local(MethodKey, String),
    /// Of the object that a method runs on.
    Field(String, String),
    Static(String, String),
}

type MethodKey = (String, String);

/// One of the things that a queue is in the order of.
struct Key {
    /// What it is for the element with this name.
    of: Expr,
    param: String,
    down: bool,
}

struct Queue {
    place: Place,
    /// The type of its elements, and what they become.
    elem: Type,
    pair: Type,
    keys: Vec<Key>,
    /// Where the element itself is in the pair.
    at: usize,
    /// The parameters that are in the fields that the order looks at.
    given: Vec<Place>,
}

/// The program with such queues, or `None` where it has none.
pub fn improve(p: &Closed, _: &Facts) -> Option<Closed> {
    let mut queues: Vec<Queue> = Vec::new();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        let mut given = Vec::new();
        walk(body, &mut |_| {}, &mut |s| given.extend(given_to(s)));
        walk(body, &mut |_| {}, &mut |s| queues.extend(queue(k, s, &given)));
    }
    queues.retain(|q| q.keeps(p));
    if queues.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    for q in &queues {
        for (k, m) in &mut out.methods {
            let Some(body) = &mut m.body else { continue };
            rewrite_stmts(body, &mut |e| q.expr(k, e, &mut numbers));
            crate::dissolve::each_stmt(body, &mut |s| {
                if let StmtKind::Let { name, ty, init: Some(made) } = &mut s.kind
                    && q.place == Place::Local(k.clone(), name.clone())
                {
                    q.make(made, &mut numbers);
                    *ty = Type::Deque(Box::new(q.pair.clone()));
                }
            });
        }
        let ty = Type::Deque(Box::new(q.pair.clone()));
        match &q.place {
            Place::Field(class, name) => {
                let fields = out.classes.get_mut(class).into_iter().flat_map(|c| &mut c.fields);
                fields.filter(|f| f.name == *name).for_each(|f| f.ty = ty.clone());
            }
            Place::Static(class, name) => {
                let statics = out.statics.iter_mut().filter(|s| s.class == *class && s.name == *name);
                statics.for_each(|s| s.ty = ty.clone());
            }
            Place::Local(..) => {}
        }
    }
    numbers.give_back(&mut out);
    out.settle();
    Some(out)
}

/// The place, whichever object it is a field of.
fn place_of(k: &MethodKey, e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Local(n) => Some(Place::Local(k.clone(), n.clone())),
        ExprKind::Field { class, name, .. } => Some(Place::Field(class.clone(), name.clone())),
        ExprKind::Static { class, name } => Some(Place::Static(class.clone(), name.clone())),
        _ => None,
    }
}

/// The local of `this.field = local;`, and the field.
fn given_to(s: &Stmt) -> Option<(&String, &Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    let own = matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This));
    match &value.kind {
        ExprKind::Local(n) if own => Some((n, target)),
        _ => None,
    }
}

/// The queue that the statement makes, if its order looks at more than its elements.
fn queue(k: &MethodKey, s: &Stmt, given: &[(&String, &Expr)]) -> Option<Queue> {
    let (place, made) = match &s.kind {
        StmtKind::Let { name, init: Some(e), .. } => (Place::Local(k.clone(), name.clone()), e),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            (place_of(k, target).filter(|p| !matches!(p, Place::Local(..)))?, &**value)
        }
        _ => return None,
    };
    let ExprKind::Op(op, args) = &unwrapped(made).kind else { return None };
    let Type::Deque(elem) = &unwrapped(made).ty else { return None };
    if op != "heap.new_by" {
        return None;
    }
    let mut keys = Vec::new();
    order(args.last()?, false, &mut keys)?;
    let mut names = Vec::new();
    if !matches!(place, Place::Local(..)) {
        // A parameter that the object keeps is there wherever the queue is.
        for key in &mut keys {
            for (n, field) in given.iter().filter(|(n, _)| **n != key.param) {
                if uses(&key.of, n) {
                    key.of = put(&key.of, n, field);
                    names.push(Place::Local(k.clone(), (*n).clone()));
                }
            }
        }
    }
    // Whether the queue sees what the order looks at, wherever the queue is seen.
    let mut beside = false;
    for key in &keys {
        let mut known = true;
        walk_expr(
            &key.of,
            &mut |e| match &e.kind {
                ExprKind::Local(n) if *n == key.param => {}
                ExprKind::Local(_) => {
                    beside = true;
                    known &= matches!(place, Place::Local(..));
                }
                ExprKind::This => beside = true,
                ExprKind::Static { .. } => beside |= !(e.ty.is_prim() || e.ty == Type::Str),
                _ => {}
            },
            &mut |_| {},
        );
        if !known || !reads(&key.of) {
            return None;
        }
    }
    if !beside {
        return None;
    }
    let is_element = |key: &Key| matches!(&unwrapped(&key.of).kind, ExprKind::Local(n) if *n == key.param);
    let at = keys.iter().position(is_element);
    // After the element itself there is nothing left to compare by.
    keys.truncate(at.map_or(keys.len(), |at| at + 1));
    let mut parts: Vec<Type> = keys.iter().map(|key| plain(&key.of.ty).clone()).collect();
    match at {
        Some(at) => parts[at] = (**elem).clone(),
        None => parts.push((**elem).clone()),
    }
    let at = at.unwrap_or(keys.len());
    Some(Queue { place, elem: (**elem).clone(), pair: Type::Tuple(parts), keys, at, given: names })
}

fn plain(t: &Type) -> &Type {
    if let Type::Boxed(t) = t { t } else { t }
}

fn unboxed(e: Expr) -> Expr {
    match &e.ty {
        Type::Boxed(t) => Expr { id: 0, ty: (**t).clone(), line: e.line, kind: ExprKind::Cast(Box::new(e)) },
        _ => e,
    }
}

/// Whether the expression only looks at things, and does so without a method of the program.
fn reads(e: &Expr) -> bool {
    let mut only = true;
    walk_expr(
        e,
        &mut |e| {
            only &= match &e.kind {
                ExprKind::Op(op, _) => {
                    pure(e)
                        || matches!(
                            op.as_str(),
                            "map.get" | "map.get_or" | "list.get" | "same_value" | "num.add" | "non_null"
                        )
                }
                ExprKind::Binary { .. }
                | ExprKind::Unary { .. }
                | ExprKind::Cast(_)
                | ExprKind::Index { .. }
                | ExprKind::Field { .. }
                | ExprKind::Static { .. }
                | ExprKind::Local(_)
                | ExprKind::This
                | ExprKind::Int(_)
                | ExprKind::Float(_)
                | ExprKind::Char(_)
                | ExprKind::Str(_)
                | ExprKind::Bool(_) => true,
                _ => false,
            };
        },
        &mut |_| {},
    );
    only
}

/// What the order goes by, one thing after the other.
fn order(by: &Expr, down: bool, keys: &mut Vec<Key>) -> Option<()> {
    match &by.kind {
        ExprKind::Op(op, args) => match op.as_str() {
            "cmp.reversed" => order(&args[0], !down, keys),
            "cmp.by" => key(&args[0], down, keys),
            "cmp.by_with" => key(&args[0], down ^ natural(&args[1])?, keys),
            "cmp.then" => {
                order(&args[0], down, keys)?;
                match &args[1].ty {
                    Type::Fn(p, _) if p.len() == 2 => order(&args[1], down, keys),
                    _ => key(&args[1], down, keys),
                }
            }
            "cmp.then_with" => {
                order(&args[0], down, keys)?;
                key(&args[1], down ^ natural(&args[2])?, keys)
            }
            _ => None,
        },
        ExprKind::Lambda { params, body, .. } => {
            let [a, b] = &params[..] else { return None };
            pair(&steps_of(body)?, [&a.name, &b.name], down, keys)
        }
        _ => None,
    }
}

/// Whether the order is the natural one turned around, if it is one of the two.
fn natural(by: &Expr) -> Option<bool> {
    match &by.kind {
        ExprKind::Op(op, _) if op == "cmp.natural" => Some(false),
        ExprKind::Op(op, _) if op == "cmp.reverse" => Some(true),
        ExprKind::Op(op, args) if op == "cmp.reversed" => natural(&args[0]).map(|r| !r),
        _ => None,
    }
}

fn key(f: &Expr, down: bool, keys: &mut Vec<Key>) -> Option<()> {
    let ExprKind::Lambda { params, body, .. } = &f.kind else { return None };
    let ([param], [Stmt { kind: StmtKind::Return(Some(of)), .. }]) = (&params[..], &body[..]) else {
        return None;
    };
    comparable(of).then(|| keys.push(Key { of: of.clone(), param: param.name.clone(), down }))
}

/// Whether values like this have an order that a tuple of them has, too.
fn comparable(of: &Expr) -> bool {
    matches!(plain(&of.ty), Type::Str) || plain(&of.ty).is_prim()
}

/// What a comparison of the elements `a` and `b` goes by.
fn pair(e: &Expr, names: [&String; 2], down: bool, keys: &mut Vec<Key>) -> Option<()> {
    let (l, r) = match &e.kind {
        ExprKind::Op(op, args) if op == THEN => {
            pair(&args[0], names, down, keys)?;
            return pair(&args[1], names, down, keys);
        }
        ExprKind::Unary { op: UnOp::Neg, e } => return pair(e, names, !down, keys),
        ExprKind::Op(op, args) if op == "compare" => (&args[0], &args[1]),
        ExprKind::Binary { op: BinOp::Sub, l, r } if e.ty.is_int() => (&**l, &**r),
        _ => return None,
    };
    for (one, other, down) in [(names[0], names[1], down), (names[1], names[0], !down)] {
        let turned = put(l, one, &local(other, l));
        if uses(l, one) && !uses(l, other) && alike(&turned, r) && comparable(l) {
            keys.push(Key { of: l.clone(), param: one.clone(), down });
            return Some(());
        }
    }
    None
}

fn local(name: &str, like: &Expr) -> Expr {
    Expr { id: 0, ty: like.ty.clone(), line: like.line, kind: ExprKind::Local(name.into()) }
}

/// Whether both are written the same.
fn alike(a: &Expr, b: &Expr) -> bool {
    let bare = |e: &Expr| {
        let mut e = e.clone();
        rewrite(&mut e, &mut |e| (e.id, e.line) = (0, 0));
        format!("{e:?}")
    };
    bare(a) == bare(b)
}

fn uses(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// The expression with `value` for the local of this name, which keeps its own type.
fn put(e: &Expr, name: &str, value: &Expr) -> Expr {
    let mut e = e.clone();
    rewrite(&mut e, &mut |e| {
        if matches!(&e.kind, ExprKind::Local(n) if n == name) {
            let ty = e.ty.clone();
            *e = if plain(&value.ty) != plain(&ty) || matches!(value.kind, ExprKind::Local(_)) {
                Expr { ty, ..value.clone() }
            } else {
                value.clone()
            };
        }
    });
    e
}

impl Queue {
    /// Whether nothing is asked of the queue that it cannot do then, and what its order looks at is
    /// what it was for the elements that wait.
    fn keeps(&self, p: &Closed) -> bool {
        let mut looked: HashSet<Place> = HashSet::new();
        let mut fields: HashSet<&String> = HashSet::new();
        let nowhere = (String::new(), String::new());
        let of = if let Place::Local(k, _) = &self.place { k } else { &nowhere };
        for key in &self.keys {
            walk_expr(
                &key.of,
                &mut |e| match &e.kind {
                    ExprKind::Local(n) if *n == key.param => {}
                    ExprKind::Field { name, .. } => {
                        fields.insert(name);
                        looked.extend(place_of(of, e));
                    }
                    _ => looked.extend(place_of(of, e)),
                },
                &mut |_| {},
            );
        }
        looked.extend(self.given.iter().cloned());
        p.methods.iter().all(|(k, m)| {
            let body = m.body.as_deref().unwrap_or_default();
            self.fits(k, body) && self.kept(k, body, &looked, &fields)
        }) && {
            let mut there = false;
            p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| {
                walk_expr(
                    e,
                    &mut |e| there |= place_of(&nowhere, e).as_ref() == Some(&self.place),
                    &mut |_| {},
                );
            });
            !there
        }
    }

    fn is(&self, k: &MethodKey, e: &Expr) -> bool {
        place_of(k, unwrapped(e)).is_some_and(|p| p == self.place)
    }

    /// Whether every use of the queue is one that is known here.
    fn fits(&self, k: &MethodKey, body: &[Stmt]) -> bool {
        let (mut all, mut fitting) = (0, 0);
        let mut nothing: HashSet<&String> = HashSet::new();
        let mut taken: HashSet<&String> = HashSet::new();
        let is_taken = |e: &Expr| {
            matches!(&unwrapped(e).kind, ExprKind::Op(op, args)
                if matches!(op.as_str(), "deque.poll_front" | "deque.peek_front") && self.is(k, &args[0]))
        };
        let mut fine = true;
        walk(
            body,
            &mut |e| {
                all += usize::from(place_of(k, e).is_some_and(|p| p == self.place));
                match &e.kind {
                    ExprKind::Op(op, args) if args.first().is_some_and(|q| self.is(k, q)) => {
                        let fits = match op.as_str() {
                            "len" | "is_empty" | "clear" | "deque.poll_front" | "deque.pop_front"
                            | "deque.peek_front" | "deque.first" => true,
                            "deque.offer" | "deque.push_back" | "list.push" => {
                                pure(&args[1]) || same_value(&args[1], &args[1])
                            }
                            "add_all" | "deque.remove" => args.len() == 2,
                            _ => false,
                        };
                        // What the order looks at for a new element is what the same object has.
                        let named = |e: &Expr| matches!(e.kind, ExprKind::This | ExprKind::Local(_));
                        fine &= !matches!(
                            op.as_str(),
                            "deque.offer" | "deque.push_back" | "list.push" | "add_all"
                        ) || !matches!(&unwrapped(&args[0]).kind, ExprKind::Field { obj, .. } if !named(obj));
                        fitting += usize::from(fits);
                    }
                    // Whether one is there is asked of the queue.
                    ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                        for (x, y) in [(l, r), (r, l)] {
                            if matches!(y.kind, ExprKind::Null) {
                                fine &= !is_taken(x) && !matches!(x.kind, ExprKind::Assign { .. });
                                if let ExprKind::Local(n) = &x.kind {
                                    nothing.insert(n);
                                }
                            }
                        }
                    }
                    ExprKind::Assign { target, value } if is_taken(value) => {
                        if let ExprKind::Local(n) = &target.kind {
                            taken.insert(n);
                        }
                    }
                    _ => {}
                }
            },
            &mut |_| {},
        );
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } if is_taken(e) => _ = taken.insert(name),
            // What makes the queue.
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if self.is(k, target)
                    && matches!(&unwrapped(value).kind, ExprKind::Op(op, _) if op == "heap.new_by") =>
            {
                fitting += 1;
                let mut given = Vec::new();
                walk(body, &mut |_| {}, &mut |s| given.extend(given_to(s)));
                fine &= queue(k, s, &given)
                    .is_some_and(|q| q.pair == self.pair && q.keys.len() == self.keys.len());
            }
            _ => {}
        });
        fine && all == fitting && taken.is_disjoint(&nothing)
    }

    /// Whether what the order looks at changes for an element only before that gets into the queue: in
    /// a list of statements, what changes `dist[node]` comes before the one that has `node` wait.
    fn kept(&self, k: &MethodKey, body: &[Stmt], looked: &HashSet<Place>, fields: &HashSet<&String>) -> bool {
        // All that comes before the queue is made is over then.
        let begins = |s: &Stmt| match (&s.kind, &self.place) {
            (StmtKind::Let { name, .. }, Place::Local(of, n)) => of == k && name == n,
            (StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }), _) => self.is(k, target),
            _ => false,
        };
        let made = std::cell::Cell::new(false);
        let mut before = HashSet::new();
        let mut there = |e: &Expr| {
            if !made.get() {
                before.insert(e.id);
            }
        };
        walk(body, &mut there, &mut |s| made.set(made.get() || begins(s)));
        let is_looked = |e: &Expr| place_of(k, e).is_some_and(|p| looked.contains(&p));
        // The statements that are in order.
        let mut allowed: HashSet<ExprId> = if made.get() { before } else { HashSet::new() };
        crate::nexts::lists(body, &mut |list| {
            for (at, s) in list.iter().enumerate() {
                let StmtKind::Expr(e) = &s.kind else { continue };
                let index = match &e.kind {
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                        ExprKind::Index { array, index } if is_looked(array) => &**index,
                        _ => continue,
                    },
                    ExprKind::Op(op, args)
                        if matches!(op.as_str(), "map.put" | "list.set") && is_looked(&args[0]) =>
                    {
                        &args[1]
                    }
                    _ => continue,
                };
                let next = |s: &Stmt| {
                    let StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }) = &s.kind else {
                        return false;
                    };
                    matches!(op.as_str(), "deque.offer" | "deque.push_back" | "list.push")
                        && self.is(k, &args[0])
                        && same_value(unwrapped(&args[1]), unwrapped(index))
                };
                if list[at + 1..].iter().any(next) {
                    walk_stmt(s, &mut |e| _ = allowed.insert(e.id), &mut |_| {});
                }
            }
        });
        // What only looks at it, or is the end of it.
        let mut asked: HashSet<ExprId> = HashSet::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Return(Some(e)) | StmtKind::Each { over: e, .. } = &s.kind {
                asked.insert(e.id);
            }
        });
        let mut fine = true;
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    let field = matches!(&target.kind, ExprKind::Field { name, .. } if fields.contains(name));
                    fine &= allowed.contains(&e.id) || !field && !within(target, &is_looked);
                }
                ExprKind::Op(op, args) if crate::touches::reads(op) => {
                    asked.extend(args.iter().filter(|a| is_looked(a)).map(|a| a.id));
                }
                ExprKind::Index { array, .. } if is_looked(array) => _ = asked.insert(array.id),
                ExprKind::Lambda { .. } => {}
                _ if is_looked(e) => {
                    let whole = matches!(e.ty, Type::Str) || e.ty.is_prim();
                    fine &= whole || asked.contains(&e.id) || allowed.contains(&e.id);
                }
                _ => {}
            },
            &mut |_| {},
        );
        fine
    }

    /// The pair for an element that `queue` gets.
    fn pair(&self, queue: &Expr, x: &Expr, numbers: &mut Numbers) -> Expr {
        let line = x.line;
        let mut parts: Vec<Expr> = self.keys.iter().map(|key| unboxed(put(&key.of, &key.param, x))).collect();
        if let ExprKind::Field { obj, .. } = &unwrapped(queue).kind
            && !matches!(obj.kind, ExprKind::This)
        {
            // Another object's queue goes by what that has.
            for part in &mut parts {
                rewrite(part, &mut |e| {
                    if matches!(e.kind, ExprKind::This) {
                        *e = (**obj).clone();
                    }
                });
            }
        }
        match parts.get_mut(self.at) {
            Some(part) => *part = x.clone(),
            None => parts.push(x.clone()),
        }
        parts.iter_mut().for_each(|e| numbers.renew(e));
        Expr { id: numbers.id(), ty: self.pair.clone(), line, kind: ExprKind::Op("tuple.new".into(), parts) }
    }

    fn part(&self, of: Expr, at: usize, ty: Type, numbers: &mut Numbers) -> Expr {
        let line = of.line;
        let at = Expr { id: numbers.id(), ty: Type::I32, line, kind: ExprKind::Int(at as i64) };
        Expr { id: numbers.id(), ty, line, kind: ExprKind::Op("tuple.get".into(), vec![of, at]) }
    }

    /// The order of the pairs, or `None` if they have it by themselves.
    fn order(&self, line: u32, numbers: &mut Numbers) -> Option<Expr> {
        let Type::Tuple(types) = &self.pair else { unreachable!("a pair") };
        let natural = types.iter().all(|t| !plain(t).is_float() && (plain(t).is_prim() || *t == Type::Str));
        if natural && self.keys.iter().all(|key| !key.down) {
            return None;
        }
        let both = Type::Fn(vec![self.pair.clone(), self.pair.clone()], Box::new(Type::I32));
        if natural && self.keys.iter().all(|key| key.down) {
            let kind = ExprKind::Op("cmp.reverse".into(), Vec::new());
            return Some(Expr { id: numbers.id(), ty: both, line, kind });
        }
        let names = ["a", "b"].map(|n| numbers.name(n));
        let mut compare = |at: usize, down: bool| {
            let mut sides = names.each_ref().map(|n| {
                let whole = ExprKind::Local(n.clone());
                let whole = Expr { id: numbers.id(), ty: self.pair.clone(), line, kind: whole };
                self.part(whole, at, types[at].clone(), numbers)
            });
            if down {
                sides.reverse();
            }
            let kind = ExprKind::Op("compare".into(), sides.into());
            Expr { id: numbers.id(), ty: Type::I32, line, kind }
        };
        let steps: Vec<Expr> = self.keys.iter().enumerate().map(|(i, key)| compare(i, key.down)).collect();
        // `int c = ..; if (c != 0) return c;` for each but the last.
        let mut body = Vec::new();
        let last = steps.len() - 1;
        for (i, step) in steps.into_iter().enumerate() {
            if i == last {
                body.push(Stmt { line, kind: StmtKind::Return(Some(step)) });
                break;
            }
            let name = numbers.name("c");
            let mut make = |ty: Type, kind: ExprKind| Expr { id: numbers.id(), ty, line, kind };
            let c = make(Type::I32, ExprKind::Local(name.clone()));
            let zero = make(Type::I32, ExprKind::Int(0));
            let differs = ExprKind::Binary { op: BinOp::Ne, l: Box::new(c), r: Box::new(zero) };
            let differs = make(Type::Bool, differs);
            let found = make(Type::I32, ExprKind::Local(name.clone()));
            body.push(Stmt { line, kind: StmtKind::Let { name, ty: Type::I32, init: Some(step) } });
            let found = vec![Stmt { line, kind: StmtKind::Return(Some(found)) }];
            body.push(Stmt { line, kind: StmtKind::If { c: differs, t: found, e: Vec::new() } });
        }
        let params = names.map(|name| Param { name, ty: self.pair.clone() }).into();
        let kind = ExprKind::Lambda { params, body, method: None };
        Some(Expr { id: numbers.id(), ty: both, line, kind })
    }

    fn expr(&self, k: &MethodKey, e: &mut Expr, numbers: &mut Numbers) {
        let ty = Type::Deque(Box::new(self.pair.clone()));
        if place_of(k, e).is_some_and(|p| p == self.place) {
            e.ty = ty;
            return;
        }
        if let ExprKind::Assign { target, value } = &mut e.kind
            && self.is(k, target)
        {
            self.make(value, numbers);
            e.ty = ty;
            return;
        }
        let ExprKind::Op(op, args) = &mut e.kind else { return };
        if !args.first().is_some_and(|q| self.is(k, q)) {
            return;
        }
        match op.as_str() {
            "deque.offer" | "deque.push_back" | "list.push" => {
                args[1] = self.pair(&args[0], &args[1], numbers);
            }
            "deque.remove" => {
                let at = Expr {
                    id: numbers.id(),
                    ty: Type::I32,
                    line: e.line,
                    kind: ExprKind::Int(self.at as i64),
                };
                args.push(at);
            }
            "add_all" => {
                let line = e.line;
                let from = args.pop().expect("what it adds");
                let name = numbers.name("it");
                let x = Expr {
                    id: numbers.id(),
                    ty: self.elem.clone(),
                    line,
                    kind: ExprKind::Local(name.clone()),
                };
                let body =
                    vec![Stmt { line, kind: StmtKind::Return(Some(self.pair(&args[0], &x, numbers))) }];
                let params = vec![Param { name, ty: self.elem.clone() }];
                let mut make = |ty: Type, kind: ExprKind| Expr { id: numbers.id(), ty, line, kind };
                let function = Type::Fn(vec![self.elem.clone()], Box::new(self.pair.clone()));
                let function = make(function, ExprKind::Lambda { params, body, method: None });
                let of = Type::Stream(Box::new(self.elem.clone()));
                let all = make(of, ExprKind::Op("stream".into(), vec![from]));
                let to = Type::Stream(Box::new(self.pair.clone()));
                let pairs = make(to, ExprKind::Op("stream.map".into(), vec![all, function]));
                let list = Type::List(Box::new(self.pair.clone()));
                args.push(make(list, ExprKind::Op("stream.to_frozen_list".into(), vec![pairs])));
            }
            "deque.poll_front" | "deque.pop_front" | "deque.peek_front" | "deque.first" => {
                let ty = std::mem::replace(&mut e.ty, self.pair.clone());
                let kind = std::mem::replace(&mut e.kind, ExprKind::Null);
                let whole = Expr { id: e.id, ty: self.pair.clone(), line: e.line, kind };
                *e = self.part(whole, self.at, ty, numbers);
            }
            _ => {}
        }
    }

    fn make(&self, made: &mut Expr, numbers: &mut Numbers) {
        let mut e = made;
        while let ExprKind::Cast(_) = &e.kind {
            e.ty = Type::Deque(Box::new(self.pair.clone()));
            let ExprKind::Cast(inner) = &mut e.kind else { unreachable!("a cast") };
            e = inner;
        }
        let line = e.line;
        let order = self.order(line, numbers);
        let op = if order.is_some() { "heap.new_by" } else { "heap.new" };
        e.kind = ExprKind::Op(op.into(), order.into_iter().collect());
        e.ty = Type::Deque(Box::new(self.pair.clone()));
    }
}

/// Whether the place that is written is in something that `is` finds.
fn within(target: &Expr, is: &dyn Fn(&Expr) -> bool) -> bool {
    match &target.kind {
        ExprKind::Index { array, .. } => within(array, is) || is(array),
        ExprKind::Field { obj, .. } => is(target) || within(obj, is),
        _ => is(target),
    }
}
