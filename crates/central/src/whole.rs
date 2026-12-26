//! An object that gets its fields right after it is made is made with them:
//!
//! ```text
//! Node parent = new Node();                 let parent = Node {
//! parent.weight = a.weight + b.weight;          weight: a.weight + b.weight,
//! parent.left = a;                              left: Some(Box::new(a)),
//! parent.right = b;                             right: Some(Box::new(b)),
//!                                           };
//! ```
//!
//! The constructor may do nothing but work out the fields. What it gives one that is given another
//! value right away has to be worth nothing by itself, and most of the fields have to be said: the
//! rest is better left to the constructor.
//!
//! Other statements may stand in between. They then come first, and a value that they could change has
//! a name of its own until the object is made. The fields of the objects that it was just given count
//! too: `root.left.right = new Node(5)`.
//!
//! One that only goes into a list or a queue then needs no name: `queue.push(Node { .. })`.

use crate::dissolve::{
    FIELDS, Numbers, Targets, add_maker, all_filled, each_list, given_again, is_const, is_fixed, made_empty,
    stands_alone, takes_fields, worked_out,
};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashSet;
use std::collections::BTreeMap;

/// The most fields that an object made in place may have.
const MOST: usize = 6;

/// The constructors that take the fields of an object in some order, with the constructor of the
/// program that each of them is like.
type Makers = BTreeMap<MethodKey, (MethodKey, Vec<Param>)>;

struct Whole<'a> {
    p: &'a Closed,
    targets: &'a Targets,
    makers: &'a mut Makers,
    numbers: &'a mut Numbers,
    /// The locals of the method that get another value after their first.
    again: HashSet<String>,
}

pub fn objects(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    let mut makers = Makers::new();
    for k in p.methods.keys().cloned().collect::<Vec<_>>() {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        let again = given_again(&body);
        let mut whole = Whole { p, targets: &targets, makers: &mut makers, numbers: &mut numbers, again };
        each_list(&mut body, &mut |list| changed |= whole.fill(list) | put_away(p, list));
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    for ((class, name), (like, fields)) in makers {
        if !p.methods.contains_key(&(class, name.clone())) {
            add_maker(p, &mut numbers, &like, name, fields);
        }
    }
    numbers.give_back(p);
    changed
}

impl Whole<'_> {
    /// Makes the objects of the list with what the statements after them say of their fields.
    fn fill(&mut self, list: &mut Vec<Stmt>) -> bool {
        let mut changed = false;
        let mut i = 0;
        while i < list.len() {
            let (before, after) = list.split_at_mut(i + 1);
            i += 1;
            let Some((name, made)) = made_by(&mut before[i - 1]) else { continue };
            // As many of them as can be said where the object is made.
            let mut run = run(after, name);
            let mut found = None;
            while let (None, Some(most)) = (&found, run.last()) {
                let sets: Vec<_> = run.iter().filter_map(|i| set(&after[*i], name)).collect();
                let others = most + 1 - run.len();
                found = self.with(made, &sets, others > 0).map(|made| (made, *most, others));
                if found.is_none() {
                    run.pop();
                }
            }
            let Some(((mut object, first), most, others)) = found else { continue };
            let ExprKind::New { ctor, args } = &mut object.kind else { continue };
            // What stands between them comes first.
            let mut out = Vec::new();
            for (at, s) in list.drain(i..=i + most).enumerate() {
                let Some(set) = run.iter().position(|r| *r == at) else {
                    out.push(s);
                    continue;
                };
                // One that something still to come can change is worked out where it was.
                let Some(value) = args.get_mut(first + set) else { continue };
                if at - set < others && !self.kept(value) {
                    let Type::Class(class, _) = &object.ty else { continue };
                    let field = &self.makers[&(class.clone(), ctor.clone())].1[first + set];
                    let name = self.numbers.name(&field.name);
                    let kind = ExprKind::Local(name.clone());
                    let local = Expr { id: self.numbers.id(), kind, ..value.clone() };
                    let init = Some(std::mem::replace(value, local));
                    let kind = StmtKind::Let { name, ty: field.ty.clone(), init };
                    out.push(Stmt { line: s.line, kind });
                }
            }
            let mut s = list.remove(i - 1);
            if let Some((_, made)) = made_by(&mut s) {
                *made = object;
            }
            out.push(s);
            list.splice(i - 1..i - 1, out);
            changed = true;
        }
        changed
    }

    /// The object made with the fields that the statements give it, and how many come before those of
    /// its own that are given.
    fn with(&mut self, made: &Expr, sets: &[(Vec<&str>, &Expr)], others: bool) -> Option<(Expr, usize)> {
        let mut object = made.clone();
        let own: Vec<_> = sets.iter().filter(|(path, _)| path.len() == 1).collect();
        // What is said of the objects within it is said after its own fields.
        let straight = own.len() == sets.len();
        if !straight && (others || !own.iter().all(|(_, value)| self.still(value))) {
            return None;
        }
        if !own.is_empty() {
            let own: Vec<_> = own.into_iter().map(|(path, value)| (path[0], *value)).collect();
            self.give(&mut object, &own)?;
        }
        for (path, value) in sets.iter().filter(|(path, _)| path.len() > 1) {
            let (last, way) = path.split_last()?;
            let mut at = &mut object;
            for field in way {
                let Type::Class(c, _) = &at.ty else { return None };
                let ExprKind::New { ctor, args } = &mut at.kind else { return None };
                let key = (c.clone(), ctor.clone());
                let fields = match self.makers.get(&key) {
                    Some((_, fields)) => fields,
                    None if takes_fields(ctor) => &self.p.methods.get(&key)?.params,
                    None => return None,
                };
                at = args.get_mut(fields.iter().position(|f| f.name == *field)?)?;
            }
            if !self.still(value) {
                return None;
            }
            self.give(at, &[(last, value)])?;
        }
        let ExprKind::New { args, .. } = &object.kind else { return None };
        let first = if straight { args.len() - sets.len() } else { args.len() };
        if others && !args[..first].iter().all(|v| self.kept(v)) {
            return None;
        }
        Some((object, first))
    }

    /// Makes the object with some of its fields. They come after the others, in their order.
    fn give(&mut self, made: &mut Expr, sets: &[(&str, &Expr)]) -> Option<()> {
        let key = self.targets.of(made).pop()?;
        let ExprKind::New { ctor, args } = &mut made.kind else { return None };
        let class = self.p.classes.get(&key.0)?;
        if class.kind != ClassKind::Class
            || is_fixed(self.p, &key)
            || key.0.contains("$Lambda")
            || !stands_alone(self.p, &key.0)
        {
            return None;
        }
        // What the constructor gives each field: a value of its own, or one that has to do with what
        // it is given.
        let (fields, values, said) = if takes_fields(ctor) {
            let said: Vec<bool> = args.iter().map(|a| !settled(a)).collect();
            let fields = self.makers.get(&key).map(|(_, fields)| fields);
            let fields = fields.or_else(|| self.p.methods.get(&key).map(|m| &m.params))?.clone();
            (fields, args.clone(), said)
        } else {
            let m = self.p.methods.get(&key)?;
            let (fields, values) = worked_out(class, m, MOST)?;
            let said = values.iter().map(asks).collect();
            (fields, all_filled(values, &m.params, args, self.numbers, &self.again)?, said)
        };
        if fields.len() > MOST {
            return None;
        }
        let mut all: Vec<(Param, Expr, bool)> =
            fields.into_iter().zip(values).zip(said).map(|((f, v), said)| (f, v, said)).collect();
        for (field, value) in sets {
            let i = all.iter().position(|(f, ..)| f.name == *field)?;
            let (f, old, _) = all.remove(i);
            if !settled(&old) && !matches!(old.kind, ExprKind::Local(_)) {
                return None;
            }
            all.push((f, (*value).clone(), true));
        }
        let silent = all.iter().filter(|(_, _, said)| !said).count();
        if silent * 2 > all.len() {
            return None;
        }
        let (fields, values): (Vec<Param>, Vec<Expr>) = all.into_iter().map(|(f, v, _)| (f, v)).unzip();
        let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
        let name = format!("{FIELDS}/{}", names.join(","));
        (*ctor, *args) = (name.clone(), values);
        let like = self.makers.get(&key).map_or(&key, |(like, _)| like).clone();
        self.makers.entry((key.0, name)).or_insert((like, fields));
        Some(())
    }

    /// Whether nothing that runs later can change the value.
    fn kept(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Local(n) => !self.again.contains(n),
            ExprKind::Op(name, args) => args.is_empty() && made_empty(name),
            _ => settled(e),
        }
    }

    /// Whether it makes no difference when the value is worked out: also that of a new object.
    fn still(&self, e: &Expr) -> bool {
        let ExprKind::New { ctor, args } = &e.kind else { return self.kept(e) };
        let Type::Class(c, _) = &e.ty else { return false };
        let key = (c.clone(), ctor.clone());
        let plain = |m: &Method| {
            worked_out(&self.p.classes[c], m, usize::MAX)
                .is_some_and(|(_, values)| values.iter().all(|v| self.kept(v)))
        };
        args.iter().all(|a| self.still(a))
            && (takes_fields(ctor) || self.p.methods.get(&key).is_some_and(plain))
    }
}

/// Puts each new object that the next statement gives a container, and nothing else asks for, into
/// that statement.
fn put_away(p: &Closed, list: &mut Vec<Stmt>) -> bool {
    let mut changed = false;
    let mut i = 0;
    while i + 1 < list.len() {
        let (before, after) = list.split_at_mut(i + 1);
        i += 1;
        let Some((name, made)) = made_by(&mut before[i - 1]) else { continue };
        let mut uses = 0;
        let mut count = |x: &Expr| uses += usize::from(is_local(x, name));
        walk(after, &mut count, &mut |_| {});
        let StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }) = &mut after[0].kind else { continue };
        if uses != 1 || !PUTS.contains(&op.as_str()) || !pure(&args[0]) || !quiet(p, made) {
            continue;
        }
        let Some(last) = args.last_mut().filter(|a| is_local(a, name)) else { continue };
        *last = Expr { ty: last.ty.clone(), ..made.clone() };
        i -= 1;
        list.remove(i);
        changed = true;
    }
    changed
}

/// What puts its last argument into its first.
const PUTS: [&str; 8] = [
    "deque.offer",
    "deque.offer_front",
    "deque.push_back",
    "deque.push_front",
    "list.push",
    "list.push_first",
    "list.push_value",
    "set.add",
];

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// Whether making the object changes nothing that was there before.
fn quiet(p: &Closed, made: &Expr) -> bool {
    let mut quiet = true;
    walk_expr(
        made,
        &mut |x| {
            quiet &= match &x.kind {
                ExprKind::Call { .. } | ExprKind::Assign { .. } | ExprKind::Update { .. } => false,
                ExprKind::Lambda { .. } | ExprKind::Match { .. } => false,
                ExprKind::Op(op, _) => op != "call" && !crate::touches::changes(op),
                ExprKind::New { ctor, .. } => {
                    let Type::Class(c, _) = &x.ty else { return };
                    let m = p.methods.get(&(c.clone(), ctor.clone()));
                    takes_fields(ctor)
                        || m.and_then(|m| worked_out(&p.classes[c], m, usize::MAX))
                            .is_some_and(|(_, values)| values.iter().all(pure))
                }
                _ => true,
            }
        },
        &mut |_| {},
    );
    quiet
}

/// The local that a statement gives a new object, and the object.
fn made_by(s: &mut Stmt) -> Option<(&str, &mut Expr)> {
    let StmtKind::Let { name, init: Some(e), .. } = &mut s.kind else { return None };
    matches!((&e.kind, &e.ty), (ExprKind::New { .. }, Type::Class(..))).then_some((name, e))
}

/// The statements among those after the making of the object `name` that give its fields their values.
/// No more others may stand between them than there are of them.
fn run(after: &[Stmt], name: &str) -> Vec<usize> {
    let mut run = Vec::new();
    let mut straight = 0;
    for (i, s) in after.iter().enumerate() {
        if set(s, name).is_some() {
            run.push(i);
            straight += usize::from(straight == i);
        } else if !stands_between(s, name) || i + 1 - run.len() > run.len() {
            break;
        }
    }
    let others = run.last().map_or(0, |last| last + 1 - run.len());
    if others > run.len() {
        run.truncate(straight);
    }
    run
}

/// Whether a statement has nothing to do with the object and only goes on to the next one.
fn stands_between(s: &Stmt, name: &str) -> bool {
    let mut free = matches!(s.kind, StmtKind::Let { init: Some(_), .. } | StmtKind::Expr(_));
    let inner = &mut |s: &Stmt| free &= matches!(s.kind, StmtKind::Let { .. } | StmtKind::Expr(_));
    walk(std::slice::from_ref(s), &mut |_| {}, inner);
    walk(std::slice::from_ref(s), &mut |x| free &= !is_local(x, name), &mut |_| {});
    free
}

/// The way from the object `name` to the field that a statement gives a value, which has nothing to
/// do with the object, and the value.
fn set<'s>(s: &'s Stmt, name: &str) -> Option<(Vec<&'s str>, &'s Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    let mut path = Vec::new();
    let mut at = &**target;
    while let ExprKind::Field { obj, name, .. } = &at.kind {
        path.push(name.as_str());
        at = obj;
    }
    if path.is_empty() || !is_local(at, name) {
        return None;
    }
    path.reverse();
    let mut own = true;
    walk_expr(value, &mut |x| own &= !is_local(x, name), &mut |_| {});
    own.then_some((path, value))
}

fn settled(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Null) || is_const(e)
}

/// Whether a value has to do with a parameter.
fn asks(e: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= matches!(x.kind, ExprKind::Local(_)), &mut |_| {});
    found
}
