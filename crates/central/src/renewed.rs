//! Objects that are made anew to change some of what they have. A record cannot be changed, so whoever
//! has one says `unit = new Unit(unit.name(), unit.route(), speed)`. The route has two holders for a
//! moment then, and would be nobody's own. Where only that field has the old object, nobody can tell
//! that it is another one: `self.unit.speed = speed`.
//!
//! That is only worth it where a part goes over that can change itself. What is made of numbers and
//! texts alone is as good a value in Rust as it was in the program.

use crate::dissolve::{Numbers, stands_alone, worked_out};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, form};
use crate::there::targets;
use crate::touches::Touches;
use hashbrown::{HashMap, HashSet};
use holders::{Met, holders};

mod holders;

/// The program where such objects are changed, or `None` where it has none.
pub fn improve(p: &Closed) -> Option<Closed> {
    let direct = without_names(p);
    changed(direct.as_ref().unwrap_or(p))
}

/// The program where what is made anew has its parts right from the field: `State old = this.state;`
/// comes before that where the old object is asked for more than once.
fn without_names(p: &Closed) -> Option<Closed> {
    let mut out: Option<Closed> = None;
    let mut touches: Option<Touches> = None;
    for (k, m) in &p.methods {
        let mut found: HashMap<String, Expr> = HashMap::new();
        crate::nexts::lists(m.body.as_deref().unwrap_or_default(), &mut |list| {
            for (i, s) in list.iter().enumerate() {
                let StmtKind::Let { name, init: Some(place), .. } = &s.kind else { continue };
                let (class, field) = match &place.kind {
                    ExprKind::Field { obj, class, name } if pure(obj) => (class, name),
                    ExprKind::Static { class, name } => (class, name),
                    _ => continue,
                };
                let used = crate::still::used(&list[i + 1..], name);
                let Some((Stmt { kind: StmtKind::Expr(last), .. }, before)) = used.split_last() else {
                    continue;
                };
                let ExprKind::Assign { target, value } = &last.kind else { continue };
                let ExprKind::New { args, .. } = &value.kind else { continue };
                let named = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
                let part = |e: &Expr| matches!(&e.kind, ExprKind::Field { obj, .. } if named(obj));
                if form(target) != form(place) || !args.iter().any(part) || !args.iter().all(pure) {
                    continue;
                }
                let mut roots = HashSet::new();
                walk_expr(place, &mut |e| roots.extend(crate::still::root_local(e)), &mut |_| {});
                let touches = touches.get_or_insert_with(|| Touches::find(p));
                if !roots.iter().any(|n| crate::specialize::assigns(before, n))
                    && !touches.changes(p, before, place)
                    && !touches.gives_in(p, before, class, field)
                {
                    found.insert(name.clone(), place.clone());
                }
            }
        });
        if found.is_empty() {
            continue;
        }
        let out = out.get_or_insert_with(|| p.clone());
        let mut numbers = Numbers::take(out);
        let body = out.methods.get_mut(k).and_then(|m| m.body.as_mut()).expect("the same method");
        crate::dissolve::drop_stmts(body, &|s| {
            matches!(&s.kind, StmtKind::Let { name, .. } if found.contains_key(name.as_str())).then_some(None)
        });
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Local(n) = &e.kind
                && let Some(place) = found.get(n.as_str())
            {
                *e = place.clone();
                numbers.renew(e);
            }
        });
        numbers.give_back(out);
    }
    out
}

fn changed(p: &Closed) -> Option<Closed> {
    let mut classes: HashSet<&str> = HashSet::new();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        walk(body, &mut |_| {}, &mut |s| classes.extend(renewed(p, s).map(|r| r.class)));
    }
    classes.retain(|c| stands_alone(p, c));
    if classes.is_empty() || at_once(p) {
        return None;
    }
    let touches = Touches::find(p);
    let met = holders(p, &classes);
    let gives = |met: &Met, class: &str, name: &str| match met {
        Met::Method(k) => touches.of(k).is_none_or(|d| d.gives(class, name)),
        Met::Body(body) => touches.gives_in(p, body, class, name),
        Met::Parts(parts) => parts.iter().any(|e| touches.gives(p, e, class, name)),
    };
    let fine = |r: &Renewed| {
        let (class, name) = r.place;
        let known = met.get(r.class);
        let sound = known.is_some_and(|all| !all.iter().any(|m| gives(m, class, name)))
            && r.values.iter().filter(|v| !pure(&v.value)).all(|v| {
                let own = |f: &Field| touches.gives(p, &v.value, r.class, &f.name);
                let mut others = r.values.iter().filter(|w| !w.same && w.field != v.field);
                !touches.gives(p, &v.value, class, name)
                    && !p.classes[r.class].fields.iter().any(own)
                    && !others.any(|w| touches.ordered(p, &v.value, &w.value))
            });
        if !sound {
            let why =
                if known.is_none() { "it can have several holders" } else { "the old one is still used" };
            crate::explained(&format!("{} is made anew for {class}.{name}, since {why}", r.class));
        }
        sound
    };
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    let mut changed: HashSet<(&str, &str)> = HashSet::new();
    for (k, m) in &p.methods {
        let mut all: Vec<Renewed> = Vec::new();
        let body = m.body.as_deref().unwrap_or_default();
        walk(body, &mut |_| {}, &mut |s| {
            all.extend(renewed(p, s).filter(|r| classes.contains(r.class) && fine(r)));
        });
        if all.is_empty() {
            continue;
        }
        for r in &all {
            changed.extend(r.values.iter().filter(|v| !v.same).map(|v| (r.class, v.field)));
        }
        let all: HashMap<ExprId, Renewed> = all.into_iter().map(|r| (r.id, r)).collect();
        let new = out.methods.get_mut(k).and_then(|m| m.body.as_mut()).expect("the same method");
        rewritten(new, &all, &mut numbers);
    }
    numbers.give_back(&mut out);
    if changed.is_empty() {
        return None;
    }
    for (class, field) in changed {
        let fields = out.classes.get_mut(class).map(|c| c.fields.iter_mut()).into_iter().flatten();
        fields.filter(|f| f.name == field).for_each(|f| f.is_final = false);
    }
    Some(out)
}

/// Whether parts of the program run at the same time, so that one can see an object that is half done.
pub fn at_once(p: &Closed) -> bool {
    let mut found = false;
    let mut see = |e: &Expr| {
        let ExprKind::Op(name, _) = &e.kind else { return };
        found |= name.starts_with("task.") || name.starts_with("pool.") || name == "thread.start";
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    found
}

/// What a field of the new object gets.
struct Value<'a> {
    field: &'a str,
    ty: &'a Type,
    value: Expr,
    /// It is what the old object has there.
    same: bool,
}

/// `place = new Class(place.a, b)`.
struct Renewed<'a> {
    /// The number of the assignment.
    id: ExprId,
    /// The field or static that has the object.
    place: (&'a str, &'a str),
    class: &'a str,
    values: Vec<Value<'a>>,
}

/// What the statement makes anew, if it does that.
fn renewed<'a>(p: &'a Closed, s: &'a Stmt) -> Option<Renewed<'a>> {
    let StmtKind::Expr(Expr { id, kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
        return None;
    };
    let Type::Class(class, _) = &value.ty else { return None };
    let (ctor, args) = &made(p, target, value)?;
    let place = match &target.kind {
        ExprKind::Field { obj, class, name } if pure(obj) => (class.as_str(), name.as_str()),
        ExprKind::Static { class, name } => (class.as_str(), name.as_str()),
        _ => return None,
    };
    let (of, _) = p.classes.get_key_value(class).filter(|_| target.ty == value.ty)?;
    let m = p.methods.get(&(class.clone(), ctor.clone()))?;
    let old = form(target);
    let from_old = |e: &Expr| matches!(&e.kind, ExprKind::Field { obj, .. } if form(obj) == old);
    if !args.iter().any(from_old) || m.params.len() != args.len() {
        return None;
    }
    let (fields, mut values) = worked_out(&p.classes[class], m, usize::MAX)?;
    if !filled(&mut values, &m.params, args, None) {
        return None;
    }
    let own: Vec<&Field> = p.classes[class].fields.iter().filter(|f| !f.is_static).collect();
    let values: Option<Vec<Value>> = fields
        .iter()
        .zip(values)
        .map(|(q, value)| {
            let field = own.iter().find(|f| f.name == q.name)?;
            let same =
                matches!(&value.kind, ExprKind::Field { name, .. } if *name == q.name) && from_old(&value);
            Some(Value { field: &field.name, ty: &field.ty, value, same })
        })
        .collect();
    let values = values?;
    let part = |v: &Value| v.same && is_part(p, v.ty);
    values.iter().any(part).then_some(Renewed { id: *id, place, class: of, values })
}

/// The constructor that the value is made with, and what that is given: right there, or in a method of
/// the old object that does nothing else, such as `unit.withSpeed(speed)`.
fn made(p: &Closed, target: &Expr, value: &Expr) -> Option<(String, Vec<Expr>)> {
    match &value.kind {
        ExprKind::New { ctor, args } => Some((ctor.clone(), args.clone())),
        ExprKind::Call { recv: Some(recv), args: given, .. } if form(recv) == form(target) => {
            let [k] = &targets(p, value)[..] else { return None };
            let m = p.methods.get(k)?;
            let Some([Stmt { kind: StmtKind::Return(Some(new)), .. }]) = m.body.as_deref() else {
                return None;
            };
            let ExprKind::New { ctor, args } = &new.kind else { return None };
            let mut args = args.clone();
            let right = new.ty == value.ty && m.params.len() == given.len();
            (right && filled(&mut args, &m.params, given, Some(target))).then(|| (ctor.clone(), args))
        }
        _ => None,
    }
}

/// Puts what the parameters are given in their places, and `this` in that of the object. False where
/// something would run twice, not at all or in another order.
fn filled(values: &mut [Expr], params: &[Param], given: &[Expr], this: Option<&Expr>) -> bool {
    let mut used = vec![0; params.len()];
    let mut fine = true;
    for value in values {
        rewrite(value, &mut |e| match &e.kind {
            ExprKind::Local(n) => match params.iter().position(|q| q.name == *n) {
                Some(i) => {
                    used[i] += 1;
                    *e = given[i].clone();
                }
                None => fine = false,
            },
            ExprKind::This => match this {
                Some(of) => *e = of.clone(),
                None => fine = false,
            },
            _ => {}
        });
    }
    let acts = given.iter().zip(&used).filter(|(a, _)| !pure(a));
    fine && acts.clone().all(|(_, n)| *n == 1) && acts.count() <= 1
}

/// Whether what is there can change itself, so that it should have one holder.
fn is_part(p: &Closed, t: &Type) -> bool {
    match t {
        Type::Array(_) | Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..) | Type::Builder => {
            true
        }
        Type::Class(c, _) => p
            .classes
            .get(c)
            .is_some_and(|c| matches!(c.kind, ClassKind::Class | ClassKind::Interface | ClassKind::Record)),
        _ => false,
    }
}

fn rewritten(body: &mut Vec<Stmt>, all: &HashMap<ExprId, Renewed>, numbers: &mut Numbers) {
    let mut out = Vec::with_capacity(body.len());
    for mut s in std::mem::take(body) {
        own_bodies(&mut s, &mut |b| rewritten(b, all, numbers));
        inner_bodies(&mut s, &mut |b| rewritten(b, all, numbers));
        let found = match &s.kind {
            StmtKind::Expr(Expr { id, kind: ExprKind::Assign { target, .. }, .. }) => {
                all.get(id).map(|r| (r, target))
            }
            _ => None,
        };
        match found {
            Some((r, target)) => out.extend(changes(r, target, s.line, numbers)),
            None => out.push(s),
        }
    }
    *body = out;
}

/// The statements that give the object the new values.
fn changes(r: &Renewed, target: &Expr, line: u32, numbers: &mut Numbers) -> Vec<Stmt> {
    let (mut first, mut then) = (Vec::new(), Vec::new());
    let new: Vec<&Value> = r.values.iter().filter(|v| !v.same).collect();
    for (i, v) in new.iter().enumerate() {
        let mut value = v.value.clone();
        numbers.renew(&mut value);
        // A later one still needs what is there now.
        if new[i + 1..].iter().any(|w| !pure(&w.value) || reads(&w.value, r.class, v.field)) {
            let name = numbers.name(v.field);
            let local =
                Expr { id: numbers.id(), ty: v.ty.clone(), line, kind: ExprKind::Local(name.clone()) };
            let init = Some(std::mem::replace(&mut value, local));
            first.push(Stmt { line, kind: StmtKind::Let { name, ty: v.ty.clone(), init } });
        }
        let mut obj = target.clone();
        numbers.renew(&mut obj);
        let kind =
            ExprKind::Field { obj: Box::new(obj), class: r.class.to_string(), name: v.field.to_string() };
        let field = Box::new(Expr { id: numbers.id(), ty: v.ty.clone(), line, kind });
        let kind = ExprKind::Assign { target: field, value: Box::new(value) };
        let all = Expr { id: numbers.id(), ty: v.ty.clone(), line, kind };
        then.push(Stmt { line, kind: StmtKind::Expr(all) });
    }
    first.extend(then);
    first
}

fn reads(e: &Expr, class: &str, field: &str) -> bool {
    let mut found = false;
    walk_expr(
        e,
        &mut |x| {
            found |= matches!(&x.kind, ExprKind::Field { class: c, name, .. } if c == class && name == field);
        },
        &mut |_| {},
    );
    found
}
