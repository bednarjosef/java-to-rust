//! A method that is given most of what an object has is given the object: `cost(grid, column, row)`
//! that asks `grid.width` itself, for `cost(grid.width, grid.height, grid.wet, grid.open, column, row)`,
//! if all of its callers take them from one.

use crate::generate::{same_value, snake, unwrapped};
use crate::infer::{Facts, pure};
use crate::ir::*;
use crate::passed::{Writes, groups};
use crate::specialize::{Closed, MethodKey, assigns};
use crate::usually::only_bodies;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// How many fields of one object a method is given at least, and how many if it takes a lot.
const FIELDS: usize = 4;
const FEWER: usize = 3;

/// How many parameters are a lot.
const PARAMS: usize = 8;

/// A field, by the class that has it and its name.
type Field = (String, String);

/// The fields that can get another value while a method runs.
type Written<'a> = dyn Fn(&MethodKey) -> HashSet<Field> + 'a;

/// What a method is called on, and what it is given.
type Call<'a> = (Option<&'a Expr>, &'a [Expr]);

/// The parameters that go, each with the field that it is, and the object that comes instead.
struct Instead {
    fields: BTreeMap<usize, Field>,
    class: Type,
    name: String,
    /// The fields that can get another value while the method runs.
    written: HashSet<Field>,
}

/// The program with methods that take the object, or `None` where there are none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let bodies = only_bodies(p);
    let to = |class: &str, method: &str| {
        let k = (p.implementation(class, method)?, method.to_string());
        bodies.contains(&k).then_some(k)
    };
    let mut calls: BTreeMap<MethodKey, Vec<Call>> = BTreeMap::new();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Call { class, method, args, recv, .. } = &e.kind
                    && args.len() >= FIELDS
                    && let Some(k) = to(class, method)
                {
                    calls.entry(k).or_default().push((recv.as_deref(), args));
                }
            },
            &mut |_| {},
        );
    }
    let of: HashMap<MethodKey, MethodKey> = groups(p).into_iter().collect();
    let writes = Writes::of(p, &|k| of.get(&k));
    let written = |k: &MethodKey| {
        let owner = || p.implementation(&k.0, &k.1).map(|owner| (owner, k.1.clone()));
        let group = of.get(k).cloned().or_else(|| of.get(&owner()?).cloned());
        writes.while_running(&group.unwrap_or_else(|| k.clone()))
    };
    let mut instead: BTreeMap<MethodKey, Instead> = BTreeMap::new();
    for (k, calls) in &calls {
        // What is called from elsewhere as well keeps its parameters.
        if elsewhere(p, k) {
            continue;
        }
        if let Some(object) = object(p, f, k, calls, &written) {
            instead.insert(k.clone(), object);
        }
    }
    if instead.is_empty() {
        return None;
    }
    let mut out = p.clone();
    for (k, m) in &mut out.methods {
        let body = m.body.get_or_insert_default();
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Call { class, method, args, .. } = &mut e.kind else { return };
            let Some(i) = to(class, method).and_then(|k| instead.get(&k)) else { return };
            let first = *i.fields.keys().next().expect("there are some");
            let ExprKind::Field { obj, .. } = &unwrapped(&args[first]).kind else { return };
            let object = Expr { id: 0, ..(**obj).clone() };
            let mut at = 0..;
            args.retain(|_| !i.fields.contains_key(&at.next().expect("there is always one more")));
            args.insert(first.min(args.len()), object);
        });
        if let Some(i) = instead.get(k) {
            i.take(m);
        }
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

impl Instead {
    /// Gives the method the object, and has it ask for the fields.
    fn take(&self, m: &mut Method) {
        let body = m.body.get_or_insert_default();
        let field = |at: usize, ty: &Type, line: u32| {
            let (class, name) = &self.fields[&at];
            let of = Expr { id: 0, ty: self.class.clone(), line, kind: ExprKind::Local(self.name.clone()) };
            let kind = ExprKind::Field { obj: Box::new(of), class: class.clone(), name: name.clone() };
            Expr { id: 0, ty: ty.clone(), line, kind }
        };
        let mut first = Vec::new();
        for at in self.fields.keys() {
            let Param { name, ty } = m.params[*at].clone();
            if self.written.contains(&self.fields[at]) || assigns(body, &name) || in_function(body, &name) {
                let kind = StmtKind::Let { init: Some(field(*at, &ty, m.line)), name, ty };
                first.push(Stmt { line: m.line, kind });
                continue;
            }
            rewrite_stmts(body, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                    *e = Expr { id: e.id, ..field(*at, &e.ty.clone(), e.line) };
                }
            });
        }
        body.splice(..0, first);
        let place = *self.fields.keys().next().expect("there are some");
        let mut at = 0..;
        m.params.retain(|_| !self.fields.contains_key(&at.next().expect("there is always one more")));
        m.params.insert(place, Param { name: self.name.clone(), ty: self.class.clone() });
    }
}

/// The object that has what all of the callers give the method, if that is worth it.
fn object(p: &Closed, f: &Facts, k: &MethodKey, calls: &[Call], written: &Written) -> Option<Instead> {
    let m = &p.methods[k];
    let least = if m.params.len() >= PARAMS { FEWER } else { FIELDS };
    let mut all = calls.iter().map(|(_, args)| given(p, f, args, written));
    // By the class of the object, as there can be two of them that a call takes something from.
    let mut shared = all.next()?;
    for next in all {
        for (ty, fields) in &mut shared {
            let same = next.iter().find(|(other, _)| other == ty);
            fields.retain(|at, field| same.is_some_and(|(_, fields)| fields.get(at) == Some(field)));
        }
    }
    let (class, fields) = shared.into_iter().max_by_key(|(_, fields)| fields.len())?;
    if fields.len() < least {
        return None;
    }
    let first = *fields.keys().next()?;
    // An object that is handed over as well, or that the method runs on, is asked by another pass.
    let ExprKind::Field { obj, .. } = &unwrapped(&calls[0].1[first]).kind else { return None };
    let has = |(on, args): &Call| on.iter().copied().chain(*args).any(|e| same_value(e, obj));
    if calls.iter().any(has) {
        return None;
    }
    let body = m.body.as_deref()?;
    let taken = crate::tidy::names(&m.params, body);
    let gone: HashSet<&str> = fields.keys().map(|at| m.params[*at].name.as_str()).collect();
    let base = match &obj.kind {
        ExprKind::Local(n) => n.split('#').next().unwrap_or(n).to_string(),
        ExprKind::Field { name, .. } => name.clone(),
        _ => {
            let Type::Class(c, _) = &class else { return None };
            let short = snake(&p.classes.get(c)?.short);
            short.rsplit('_').next().unwrap_or(&short).to_string()
        }
    };
    let name = [base.clone(), format!("{base}#0")]
        .into_iter()
        .find(|n| !taken.contains(n) && !gone.contains(n.as_str()))?;
    Some(Instead { fields, class, name, written: written(k) })
}

/// The objects that a call takes several of its arguments from, by their class, with the fields.
fn given(p: &Closed, f: &Facts, args: &[Expr], written: &Written) -> Vec<(Type, BTreeMap<usize, Field>)> {
    let mut found: Vec<(&Expr, BTreeMap<usize, Field>)> = Vec::new();
    for (at, a) in args.iter().enumerate() {
        let ExprKind::Field { obj, class, name } = &unwrapped(a).kind else { continue };
        let there = matches!(obj.kind, ExprKind::This) || obj.id != 0 && !f.null(f.of(obj));
        let whole = matches!(&obj.ty, Type::Class(c, _)
            if p.declaring(c, name) == Some(class) && !crate::opened::is_kind(p, c));
        // What a later argument changes would be different when the method asks for it.
        if !there || !whole || !pure(obj) || !stays(unwrapped(a), &args[at + 1..], written) {
            continue;
        }
        let field = (class.clone(), name.clone());
        match found.iter_mut().find(|(of, _)| same_value(of, obj)) {
            Some((_, fields)) => _ = fields.insert(at, field),
            None => found.push((obj, BTreeMap::from([(at, field)]))),
        }
    }
    let mut by_class: Vec<(Type, BTreeMap<usize, Field>)> = Vec::new();
    for (obj, fields) in found {
        // Two objects of one class are more than one.
        match by_class.iter_mut().find(|(ty, _)| *ty == obj.ty) {
            Some((_, known)) if known.len() < fields.len() => *known = fields,
            Some(_) => {}
            None => by_class.push((obj.ty.clone(), fields)),
        }
    }
    by_class
}

/// Whether the field keeps its value while the others are worked out.
fn stays(field: &Expr, others: &[Expr], written: &Written) -> bool {
    let mut path = HashSet::new();
    let mut now = field;
    let known = loop {
        match &now.kind {
            ExprKind::Field { obj, class, name } => {
                path.insert((class.clone(), name.clone()));
                now = obj;
            }
            ExprKind::This | ExprKind::Local(_) => break true,
            _ => break false,
        }
    };
    let mut stays = true;
    for other in others {
        walk_expr(
            other,
            &mut |e| {
                stays &= match &e.kind {
                    ExprKind::Call { class, method, .. } => {
                        known && written(&(class.clone(), method.clone())).is_disjoint(&path)
                    }
                    ExprKind::Assign { .. } | ExprKind::Update { .. } | ExprKind::New { .. } => false,
                    ExprKind::Op(op, _) => crate::touches::reads(op),
                    _ => true,
                };
            },
            &mut |_| {},
        );
    }
    stays
}

/// Whether something else than the code of a method calls it.
fn elsewhere(p: &Closed, k: &MethodKey) -> bool {
    let mut found = false;
    let mut see = |e: &Expr| {
        walk_expr(
            e,
            &mut |e| {
                if let ExprKind::Call { method, .. } = &e.kind {
                    found |= *method == k.1;
                }
            },
            &mut |_| {},
        );
    };
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(&mut see);
    p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args).for_each(&mut see);
    found
}

/// Whether a function in the code asks for the local.
fn in_function(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
            }
        },
        &mut |_| {},
    );
    found
}
