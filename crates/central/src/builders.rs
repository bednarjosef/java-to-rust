//! A builder that has what the object will have is the object already.
//!
//! ```text
//! RowBuilder row = new RowBuilder(name);      let mut row = Row { name, count: 1, clone: None };
//! if (more) { row.count = 2; }                if more { row.count = 2; }
//! return row.build();                         row
//! ```
//!
//! A chain of calls is one struct by [`built`](crate::built). Where statements between the first call
//! and the last one decide what the builder gets, it has a name for that long. If all that it does in
//! the end is to hand on what it has to the object that it builds, and nothing asks for it after that,
//! its fields can be those of the object from the start.

use crate::dissolve::{
    FIELDS, Numbers, add_maker, each_list, is_const, made_empty, stands_alone, takes_fields, worked_out,
};
use crate::generate::same_value;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::cell::Cell;
use std::collections::BTreeMap;

/// How many fields a builder has at the most.
const MOST: usize = 128;

/// Makes such builders what they build; says whether there was one.
pub fn merge(p: &mut Closed) -> bool {
    let mut changed = false;
    for (class, made) in made_from(p) {
        if let Some(b) = Builder::of(p, &class, &made) {
            b.become_it(p);
            p.settle();
            changed = true;
        }
    }
    changed
}

/// The classes that can be builders, with an object that is made from what one of theirs has: by a
/// method of the builder, or where that was written out.
fn made_from(p: &Closed) -> BTreeMap<String, Expr> {
    let can: HashSet<&str> = p.classes.keys().map(String::as_str).filter(|c| can_build(p, c)).collect();
    let mut out = BTreeMap::new();
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let mut look = |e: &Expr| {
            let ExprKind::New { args, .. } = &e.kind else { return };
            let of = |a: &Expr| match (&copied(a).kind, &a.ty) {
                (ExprKind::Field { obj, class, .. }, _) if is_name(obj) => Some(class.clone()),
                (ExprKind::This | ExprKind::Local(_), Type::Class(c, _)) => Some(c.clone()),
                _ => None,
            };
            for class in args.iter().filter_map(of).filter(|c| can.contains(c.as_str())) {
                out.entry(class).or_insert_with(|| e.clone());
            }
        };
        walk(m, &mut look, &mut |_| {});
    }
    out
}

fn is_name(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::This | ExprKind::Local(_))
}

/// Whether the class can be a builder: a plain one that has nothing to do with others.
fn can_build(p: &Closed, class: &str) -> bool {
    let c = &p.classes[class];
    c.kind == ClassKind::Class
        && !c.absent
        && c.constants.is_empty()
        && c.supers.is_empty()
        && c.fields.iter().any(|f| !f.is_static)
        && p.created.contains(class)
        && stands_alone(p, class)
}

/// A builder, with what becomes of it.
struct Builder {
    class: String,
    /// The method that builds, if there is one, and what is built.
    method: Option<MethodKey>,
    built: String,
    /// A constructor of that.
    like: MethodKey,
    /// The field that each of its own is, and those that all objects have the same in, with that.
    fields: HashMap<String, Param>,
    fixed: Vec<(Param, Expr)>,
}

impl Builder {
    fn of(p: &Closed, class: &str, made: &Expr) -> Option<Builder> {
        // Nothing shows a builder or compares it: `stays` sees to that.
        let unsaid = |k: &MethodKey| crate::touches::UNSAID.contains(&k.1.as_str());
        let own = |(k, m): &(&MethodKey, &Method)| k.0 == class && m.kind != MethodKind::Ctor && !unsaid(k);
        let mut own = p.methods.iter().filter(own);
        let method = own.next();
        if own.next().is_some() {
            return None;
        }
        let made = match method.map(|(_, m)| (m, m.body.as_deref())) {
            None => made,
            Some((m, Some([Stmt { kind: StmtKind::Return(Some(made)), .. }])))
                if m.params.is_empty() && m.kind == MethodKind::Instance =>
            {
                made
            }
            _ => return None,
        };
        let (ExprKind::New { ctor, .. }, Type::Class(built, _)) = (&made.kind, &made.ty) else {
            return None;
        };
        p.classes.get(built).filter(|c| {
            matches!(c.kind, ClassKind::Class | ClassKind::Record) && !c.absent && built != class
        })?;
        let (fields, fixed, _) = handed(p, class, made)?;
        let out = Builder {
            class: class.to_string(),
            method: method.map(|(k, _)| k.clone()),
            built: built.clone(),
            like: (built.clone(), ctor.clone()),
            fields,
            fixed,
        };
        // What the object does not get is of no use, but for the others.
        let mut all = p.classes[class].fields.iter().filter(|f| !f.is_static);
        let whole = all.all(|f| out.fields.contains_key(&f.name)) && out.fields.len() >= out.fixed.len();
        let is_it = |t: &Type| matches!(t, Type::Class(c, _) if c == class);
        (whole && out.stays(p, &is_it)).then_some(out)
    }

    /// Whether the program only fills the builders and asks each for its object as the last thing.
    fn stays(&self, p: &Closed, is_it: &dyn Fn(&Type) -> bool) -> bool {
        let mut hidden = false;
        let mut holds = |t: &Type| hidden |= !is_it(t) && mentions(t, &self.class);
        for (name, c) in &p.classes {
            if *name != self.class {
                c.fields.iter().for_each(|f| holds(&wrapped(&f.ty)));
                c.supers.iter().for_each(&mut holds);
            }
        }
        p.statics.iter().for_each(|s| holds(&wrapped(&s.ty)));
        for (k, m) in &p.methods {
            if k.0 != self.class {
                holds(&wrapped(&m.ret));
            }
        }
        if hidden {
            return false;
        }
        p.statics.iter().filter_map(|s| s.init.as_ref()).all(|e| self.known(e, is_it))
            && p.methods.iter().all(|(k, m)| k.0 == self.class || self.last_asked(p, m, is_it))
    }

    /// Whether the expression has no builder that is anywhere else than where its fields are read or
    /// set, where it is asked for its object, or where it is handed to a method for that.
    fn known(&self, e: &Expr, is_it: &dyn Fn(&Type) -> bool) -> bool {
        let (all, fine) = (Cell::new(0), Cell::new(0));
        walk_expr(e, &mut |e| self.count(e, is_it, &all, &fine), &mut |s| self.count_in(s, is_it, &fine));
        all.get() == fine.get()
    }

    fn count(&self, e: &Expr, is_it: &dyn Fn(&Type) -> bool, all: &Cell<usize>, fine: &Cell<usize>) {
        all.set(all.get() + usize::from(is_it(&e.ty) || !is_it(&e.ty) && mentions(&e.ty, &self.class)));
        let named = |e: &Expr| usize::from(is_it(&e.ty) && matches!(e.kind, ExprKind::Local(_)));
        match &e.kind {
            ExprKind::Field { obj, .. } => fine.set(fine.get() + named(obj)),
            // It can run at another time, and again.
            ExprKind::Lambda { body, .. } => {
                let mut held = false;
                walk(body, &mut |e| held |= is_it(&e.ty), &mut |_| {});
                all.set(all.get() + usize::from(held));
            }
            ExprKind::Call { recv, args, .. } => {
                fine.set(
                    fine.get() + recv.as_deref().map_or(0, named) + args.iter().map(named).sum::<usize>(),
                );
            }
            ExprKind::New { args, .. } => {
                fine.set(fine.get() + args.iter().map(named).sum::<usize>());
            }
            _ => {}
        }
    }

    fn count_in(&self, s: &Stmt, is_it: &dyn Fn(&Type) -> bool, fine: &Cell<usize>) {
        if let StmtKind::Let { init: Some(e), .. } = &s.kind {
            fine.set(fine.get() + usize::from(is_it(&e.ty) && self.new(e).is_some()));
        }
    }

    /// The constructor and the arguments of a new builder.
    fn new<'e>(&self, e: &'e Expr) -> Option<(&'e str, &'e [Expr])> {
        match (&e.kind, &e.ty) {
            (ExprKind::New { ctor, args }, Type::Class(c, _)) if *c == self.class => Some((ctor, args)),
            _ => None,
        }
    }

    /// The builder that the expression asks for its object, and how often it has the name for that.
    fn asks(&self, p: &Closed, e: &Expr) -> Option<(String, usize)> {
        match &e.kind {
            ExprKind::Call { class, method, recv: Some(on), .. }
                if *class == self.class && self.method.as_ref().is_some_and(|k| k.1 == *method) =>
            {
                match &on.kind {
                    ExprKind::Local(n) => Some((n.clone(), 1)),
                    _ => None,
                }
            }
            ExprKind::New { .. } if matches!(&e.ty, Type::Class(c, _) if *c == self.built) => {
                let (fields, fixed, name) = handed(p, &self.class, e)?;
                let same = fields.len() == self.fields.len()
                    && fields.iter().all(|(f, to)| self.fields.get(f).is_some_and(|q| q.name == to.name))
                    && fixed
                        .iter()
                        .zip(&self.fixed)
                        .all(|(a, b)| a.0.name == b.0.name && same_value(&a.1, &b.1));
                let ExprKind::Local(name) = name.kind else { return None };
                let mut times = 0;
                walk_expr(e, &mut |e| times += usize::from(is_local(e, &name)), &mut |_| {});
                same.then_some((name, times))
            }
            _ => None,
        }
    }

    fn last_asked(&self, p: &Closed, m: &Method, is_it: &dyn Fn(&Type) -> bool) -> bool {
        let Some(body) = &m.body else { return true };
        let (all, fine) = (Cell::new(0), Cell::new(0));
        let mut asked: Vec<String> = Vec::new();
        let mut makers = true;
        walk(
            body,
            &mut |e| {
                self.count(e, is_it, &all, &fine);
                makers &= self.new(e).is_none_or(|(ctor, args)| self.given(p, ctor, args).is_some());
                asked.extend(self.asks(p, e).map(|(name, _)| name));
            },
            &mut |s| self.count_in(s, is_it, &fine),
        );
        if all.get() != fine.get() || !makers {
            return false;
        }
        asked.sort_unstable();
        asked.dedup();
        asked.iter().all(|n| self.ends_with(p, body, n))
    }

    /// Whether the variable of the name, which is one of the method's own, is not read any more after it
    /// was asked for its object.
    fn ends_with(&self, p: &Closed, body: &[Stmt], name: &str) -> bool {
        // The list in which the variable is made.
        let mut found: Option<Vec<Stmt>> = None;
        let mut times = 0;
        let mut all = body.to_vec();
        each_list(&mut all, &mut |list| {
            let at = list.iter().position(|s| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name));
            if let Some(at) = at {
                times += 1;
                found = Some(list[at + 1..].to_vec());
            }
        });
        times == 1 && found.is_some_and(|list| self.over(p, &list, name, false).is_some())
    }

    /// Whether the statements can end with the object asked for, or none if it is read after that. In a
    /// loop, the start comes after the end.
    fn over(&self, p: &Closed, list: &[Stmt], name: &str, mut asked: bool) -> Option<bool> {
        for s in list {
            let mut inside: Vec<&Stmt> = Vec::new();
            let (mut reads, mut asks, mut inner) = (0, 0, 0);
            let mut see = |e: &Expr| {
                reads += usize::from(is_local(e, name));
                if let Some((_, times)) = self.asks(p, e).filter(|(n, _)| n == name) {
                    asks += 1;
                    inner += times;
                }
            };
            stmt_children(s, &mut |e| walk_expr(e, &mut see, &mut |_| {}), &mut |s| inside.push(s));
            if asked && reads > 0 || asks > 1 || asks == 1 && reads != inner {
                return None;
            }
            let here = asks == 1;
            match &s.kind {
                StmtKind::If { t, e, .. } => {
                    let (t, e) =
                        (self.over(p, t, name, asked || here)?, self.over(p, e, name, asked || here)?);
                    asked = t || e;
                }
                StmtKind::Block(body) | StmtKind::Labeled { body, .. } => {
                    asked = self.over(p, body, name, asked || here)?;
                }
                _ => {
                    let mut asks = 0;
                    let mut reads = 0;
                    for s in inside {
                        let mut see = |e: &Expr| {
                            reads += usize::from(is_local(e, name));
                            asks += usize::from(self.asks(p, e).is_some_and(|(n, _)| n == name));
                        };
                        walk(std::slice::from_ref(s), &mut see, &mut |_| {});
                    }
                    if asks > 0 || asked && reads > 0 {
                        return None;
                    }
                    asked |= here;
                }
            }
            if matches!(s.kind, StmtKind::Return(_) | StmtKind::Throw(_)) {
                return Some(false);
            }
        }
        Some(asked)
    }

    /// What a new builder has in its fields at first, in the order in which that is worked out.
    fn given(&self, p: &Closed, ctor: &str, args: &[Expr]) -> Option<Vec<(Param, Expr)>> {
        let maker = p.methods.get(&(self.class.clone(), ctor.to_string()))?;
        if takes_fields(ctor) {
            return Some(maker.params.iter().cloned().zip(args.iter().cloned()).collect());
        }
        let (fields, mut values) = worked_out(&p.classes[&self.class], maker, MOST)?;
        // Which arguments are used, one after the other.
        let mut used: Vec<usize> = Vec::new();
        for v in &mut values {
            rewrite(v, &mut |e| {
                if let ExprKind::Local(n) = &e.kind
                    && let Some(i) = maker.params.iter().position(|q| q.name == *n)
                {
                    used.push(i);
                    *e = args[i].clone();
                }
            });
        }
        // Those that do something do it once, and in the same order.
        let does: Vec<usize> = (0..args.len()).filter(|i| !pure(&args[*i])).collect();
        let same = used.iter().filter(|i| does.contains(i)).eq(&does);
        let once = same
            && args
                .iter()
                .enumerate()
                .all(|(i, a)| is_const(a) || used.iter().filter(|n| **n == i).count() < 2);
        once.then(|| fields.into_iter().zip(values).collect())
    }

    fn become_it(self, p: &mut Closed) {
        let mut numbers = Numbers::take(p);
        let mut makers: Vec<(String, Vec<Param>)> = Vec::new();
        let there = p.methods.get(&(self.built.clone(), FIELDS.to_string())).map(|m| m.params.clone());
        let mut new: HashMap<ExprId, (String, Vec<Expr>)> = HashMap::new();
        let mut done: HashSet<ExprId> = HashSet::new();
        for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
            walk(
                m,
                &mut |e| {
                    if self.asks(p, e).is_some() {
                        done.insert(e.id);
                    }
                    let Some((ctor, args)) = self.new(e) else { return };
                    let given = self.given(p, ctor, args).expect("it was looked at");
                    let own = given.into_iter().map(|(q, a)| (self.fields[&q.name].clone(), a));
                    let (fields, values): (Vec<Param>, Vec<Expr>) =
                        own.chain(self.fixed.iter().cloned()).unzip();
                    let same =
                        |other: &[Param]| other.iter().map(|q| &q.name).eq(fields.iter().map(|q| &q.name));
                    let name = match &there {
                        Some(there) if !same(there) => {
                            let names: Vec<&str> = fields.iter().map(|q| q.name.as_str()).collect();
                            format!("{FIELDS}/{}", names.join(","))
                        }
                        _ => FIELDS.to_string(),
                    };
                    let name = match makers.iter().find(|(n, _)| *n == name) {
                        Some((_, other)) if !same(other) => {
                            let names: Vec<&str> = fields.iter().map(|q| q.name.as_str()).collect();
                            format!("{FIELDS}/{}", names.join(","))
                        }
                        _ => name,
                    };
                    if makers.iter().all(|(n, _)| *n != name) {
                        makers.push((name.clone(), fields));
                    }
                    new.insert(e.id, (name, values));
                },
                &mut |_| {},
            );
        }
        for (name, fields) in makers {
            if !p.methods.contains_key(&(self.built.clone(), name.clone())) {
                add_maker(p, &mut numbers, &self.like, name, fields);
            }
        }
        p.methods.retain(|k, _| k.0 != self.class);
        p.classes.remove(&self.class);
        p.created.remove(&self.class);
        p.created.insert(self.built.clone());
        p.settle();
        p.declared.retain(|k| k.0 != self.class);
        let short = p.classes[&self.built].short.clone();
        for m in p.methods.values_mut() {
            self.rename(m, &short, &mut numbers);
            crate::phantom::method_types(m, &mut |t| {
                if matches!(t, Type::Class(c, _) if *c == self.class) {
                    *t = Type::Class(self.built.clone(), Vec::new());
                }
            });
            m.body
                .iter_mut()
                .for_each(|b| rewrite_stmts(b, &mut |e| self.change(e, &mut new, &done, &mut numbers)));
        }
        numbers.give_back(p);
    }

    /// Calls the object what it is, where the variable is named after the builder.
    fn rename(&self, m: &mut Method, short: &str, numbers: &mut Numbers) {
        let Some(body) = &mut m.body else { return };
        let mut to: HashMap<String, String> = HashMap::new();
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, ty: Type::Class(c, _), .. } = &s.kind
                && *c == self.class
            {
                let said = name.split('#').next().unwrap_or(name).to_lowercase();
                let first = short.chars().next().unwrap_or('x').to_ascii_lowercase();
                if ["b", "bldr"].contains(&said.as_str()) || said.ends_with("builder") {
                    let own = format!("{first}{}", short.chars().skip(1).collect::<String>());
                    to.insert(name.clone(), numbers.name(&own));
                }
            }
        });
        if to.is_empty() {
            return;
        }
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Local(n) = &mut e.kind
                && let Some(new) = to.get(n)
            {
                n.clone_from(new);
            }
        });
        each_list(body, &mut |list| {
            for s in list {
                if let StmtKind::Let { name, .. } = &mut s.kind
                    && let Some(new) = to.get(name)
                {
                    name.clone_from(new);
                }
            }
        });
    }

    fn change(
        &self,
        e: &mut Expr,
        new: &mut HashMap<ExprId, (String, Vec<Expr>)>,
        done: &HashSet<ExprId>,
        numbers: &mut Numbers,
    ) {
        if done.contains(&e.id) {
            let mut name = None;
            walk_expr(
                e,
                &mut |e| {
                    if let (ExprKind::Local(n), Type::Class(c, _)) = (&e.kind, &e.ty)
                        && *c == self.built
                    {
                        name.get_or_insert_with(|| n.clone());
                    }
                },
                &mut |_| {},
            );
            e.kind = ExprKind::Local(name.expect("the builder"));
            return;
        }
        match &mut e.kind {
            ExprKind::Field { class, name, .. } if *class == self.class => {
                name.clone_from(&self.fields[name.as_str()].name);
                class.clone_from(&self.built);
            }
            ExprKind::New { ctor, args } => {
                if let Some((name, mut values)) = new.remove(&e.id) {
                    values.iter_mut().for_each(|v| numbers.renew(v));
                    (*ctor, *args) = (name, values);
                }
            }
            _ => {}
        }
    }
}

/// The fields that each field of the builder is in the object that is made from it, those that have
/// something else, with that, and the builder.
type Handed = (HashMap<String, Param>, Vec<(Param, Expr)>, Expr);

fn handed(p: &Closed, class: &str, made: &Expr) -> Option<Handed> {
    let (ExprKind::New { ctor, args }, Type::Class(built, _)) = (&made.kind, &made.ty) else { return None };
    let maker = p.methods.get(&(built.clone(), ctor.clone()))?;
    let (fields, values) = worked_out(p.classes.get(built)?, maker, MOST)?;
    let given: HashMap<&str, &Expr> = maker.params.iter().map(|q| q.name.as_str()).zip(args).collect();
    let (mut own, mut fixed) = (HashMap::new(), Vec::new());
    let mut by: Option<Expr> = None;
    for (field, mut value) in fields.into_iter().zip(values) {
        // The constructor can be given each value, or the builder itself.
        rewrite(&mut value, &mut |e| {
            if let ExprKind::Local(n) = &e.kind
                && let Some(given) = given.get(n.as_str())
            {
                *e = (*given).clone();
            }
        });
        match own_field(copied(&value), class).filter(|_| value.ty == field.ty) {
            Some((from, on)) => {
                let has = p.classes[class].fields.iter().any(|f| f.name == from && f.ty == field.ty);
                let same = by.get_or_insert_with(|| on.clone());
                let is_copy = !std::ptr::eq(copied(&value), &value);
                if !has
                    || !same_value(same, on)
                    || is_copy && !its_own(p, class, from)
                    || own.insert(from.to_string(), field).is_some()
                {
                    return None;
                }
            }
            None if is_const(&value) || matches!(value.kind, ExprKind::Null) || is_empty(&value) => {
                fixed.push((field, value));
            }
            None => return None,
        }
    }
    Some((own, fixed, by?))
}

/// What nothing was put into: a new list.
fn is_empty(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, args) if made_empty(name) && args.is_empty())
}

/// Whether the container in the field is one that was made for the builder, wherever it gets one: it is not
/// the list of somebody else, who goes on to change it.
fn its_own(p: &Closed, class: &str, field: &str) -> bool {
    let fresh = |e: &Expr| matches!(e.kind, ExprKind::Null) || crate::touches::fresh(e);
    let mut own = true;
    let mut given: HashMap<&str, usize> = HashMap::new();
    for (k, m) in &p.methods {
        let mut look = |e: &Expr| {
            let ExprKind::Assign { target, value } = &e.kind else { return };
            let ExprKind::Field { class: of, name, .. } = &target.kind else { return };
            if of != class || name != field || fresh(value) {
                return;
            }
            let param = m.params.iter().position(|q| is_local(value, &q.name));
            match param.filter(|_| m.kind == MethodKind::Ctor && given.get(k.1.as_str()).is_none()) {
                Some(i) => _ = given.insert(&k.1, i),
                None => own = false,
            }
        };
        let mut calls_other = false;
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |s| {
            calls_other |= matches!(&s.kind, StmtKind::Construct { on: Type::Class(c, _), .. } if c == class);
        });
        own &= !calls_other;
    }
    crate::dissolve::each_expr(p, &mut |e| {
        if let ExprKind::New { ctor, args } = &e.kind
            && matches!(&e.ty, Type::Class(c, _) if c == class)
            && let Some(i) = given.get(ctor.as_str())
        {
            own &= fresh(&args[*i]);
        }
    });
    own
}

/// The container that the value is a copy of, or else the value. Nothing asks the builder for what it
/// has after it is done, so the object can have that itself.
fn copied(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Op(name, args)
            if args.len() == 1
                && args[0].ty == e.ty
                && name.split_once('.').is_some_and(|(_, n)| n.starts_with("copy")) =>
        {
            &args[0]
        }
        _ => e,
    }
}

/// The field, and the builder that has it.
fn own_field<'e>(e: &'e Expr, class: &str) -> Option<(&'e str, &'e Expr)> {
    match &e.kind {
        ExprKind::Field { obj, class: c, name } if c == class && is_name(obj) => Some((name, obj)),
        _ => None,
    }
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

/// The type in another one, so that the class itself is seen as something that a type mentions.
fn wrapped(t: &Type) -> Type {
    Type::List(Box::new(t.clone()))
}

fn mentions(t: &Type, class: &str) -> bool {
    let mut found = matches!(t, Type::Class(c, _) if c == class);
    if let Type::Class(_, args) = t {
        found |= args.iter().any(|a| mentions(a, class));
    }
    t.map(&mut |t| {
        found |= mentions(t, class);
        t.clone()
    });
    found
}
