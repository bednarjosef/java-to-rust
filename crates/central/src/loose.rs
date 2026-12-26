//! An object that knows its owner, and that only one method of the owner ever sees, as long as the
//! method runs: the printer of one row, say, which goes back to the whole printer for everything.
//! Its fields are as good as locals of the method. So are those of an object that only hands functions
//! to the method: as locals, they are closures, and in an object each would need a place on the heap.

use crate::dissolve::{Numbers, all_filled, given_again, is_const, takes_fields, worked_out};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, declared};
use hashbrown::{HashMap, HashSet};

/// The most fields that such an object has.
const MOST: usize = 6;

/// Makes locals of the fields of such objects; says whether there were any.
pub fn loose(p: &mut Closed) -> bool {
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        while let Some((name, locals)) = found(p, &body, &mut numbers) {
            in_list(&mut body, &name, &locals);
            changed = true;
        }
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    numbers.give_back(p);
    changed
}

/// What a field is from then on: another value, or a local with its first one.
enum Local {
    Is(Expr),
    Has(String, Type, Expr),
}

type Locals = Vec<(String, Local)>;

fn found(p: &Closed, body: &[Stmt], numbers: &mut Numbers) -> Option<(String, Locals)> {
    let mut made: Vec<(&String, &String, &String, &[Expr])> = Vec::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, ty: Type::Class(c, _), init: Some(e) } = &s.kind
            && let ExprKind::New { ctor, args } = &e.kind
            && matches!(&e.ty, Type::Class(of, _) if of == c)
        {
            made.push((name, c, ctor, args));
        }
    });
    if made.is_empty() {
        return None;
    }
    let again = given_again(body);
    let names = declared(body);
    made.into_iter().find_map(|(name, class, ctor, args)| {
        if again.contains(name) || names.iter().filter(|n| *n == name).count() != 1 {
            return None;
        }
        let set = only_fields(body, name)?;
        let c = &p.classes[class];
        let (fields, values) = if takes_fields(ctor) {
            let fields = c.fields.iter().filter(|f| !f.is_static);
            let fields: Vec<Param> =
                fields.map(|f| Param { name: f.name.clone(), ty: f.ty.clone() }).collect();
            (fields, args.to_vec())
        } else {
            let m = p.methods.get(&(class.clone(), ctor.clone()))?;
            let (fields, values) = worked_out(c, m, MOST)?;
            (fields, all_filled(values, &m.params, args, numbers, &again)?)
        };
        let loose = |(f, v): (&Param, &Expr)| {
            f.name == "outer"
                || matches!(v.kind, ExprKind::This | ExprKind::Lambda { .. })
                || matches!(f.ty, Type::Fn(..))
        };
        if !fields.iter().zip(&values).any(loose) || fields.len() != values.len() || fields.len() > MOST {
            return None;
        }
        let steady = |e: &Expr| {
            is_const(e)
                || matches!(e.kind, ExprKind::This)
                || matches!(&e.kind, ExprKind::Local(n) if !again.contains(n))
        };
        // A function that is asked for once is written there: nothing runs until it is called.
        let there = |f: &Param, value: &Expr| {
            matches!(&value.kind, ExprKind::Lambda { body, .. } if !changes(body, &again))
                && times(body, name, &f.name) == 1
        };
        let local = |(f, value): (Param, Expr)| {
            let is = !set.contains(&f.name) && value.ty == f.ty && (steady(&value) || there(&f, &value));
            let new = match is {
                true => Local::Is(value),
                false => Local::Has(numbers.name(&f.name), f.ty, value),
            };
            (f.name, new)
        };
        Some((name.clone(), fields.into_iter().zip(values).map(local).collect()))
    })
}

/// Whether the statements name something that gets several values.
fn changes(body: &[Stmt], again: &HashSet<String>) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if again.contains(n)), &mut |_| {});
    found
}

/// How often the statements read the field of the object.
fn times(body: &[Stmt], object: &str, field: &str) -> usize {
    let mut count = 0;
    let mut see = |e: &Expr| {
        if let ExprKind::Field { obj, name, .. } = &e.kind {
            count += usize::from(name == field && matches!(&obj.kind, ExprKind::Local(n) if n == object));
        }
    };
    walk(body, &mut see, &mut |_| {});
    count
}

/// The fields of the object that the method changes, if it asks the object for nothing but fields,
/// and no function that it makes changes them.
fn only_fields(body: &[Stmt], name: &str) -> Option<HashSet<String>> {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let field = |e: &Expr| match &e.kind {
        ExprKind::Field { obj, name, .. } if is(obj) => Some(name.clone()),
        _ => None,
    };
    let (mut all, mut parts) = (0, 0);
    let mut set = HashSet::new();
    let mut within = HashSet::new();
    walk(
        body,
        &mut |e| {
            all += usize::from(is(e));
            parts += usize::from(field(e).is_some());
            match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    set.extend(field(target));
                }
                ExprKind::Lambda { body, .. } => {
                    walk(body, &mut |e| within.extend(field(e)), &mut |_| {});
                }
                _ => {}
            }
        },
        &mut |_| {},
    );
    (all == parts && set.is_disjoint(&within)).then_some(set)
}

fn in_list(list: &mut Vec<Stmt>, name: &str, locals: &Locals) {
    let mut i = 0;
    while i < list.len() {
        own_bodies(&mut list[i], &mut |b| in_list(b, name, locals));
        inner_bodies(&mut list[i], &mut |b| in_list(b, name, locals));
        if matches!(&list[i].kind, StmtKind::Let { name: n, .. } if n == name) {
            let line = list[i].line;
            let lets = locals.iter().filter_map(|(_, l)| match l {
                Local::Has(name, ty, value) => {
                    let (name, ty, init) = (name.clone(), ty.clone(), Some(value.clone()));
                    Some(Stmt { line, kind: StmtKind::Let { name, ty, init } })
                }
                Local::Is(_) => None,
            });
            let lets: Vec<Stmt> = lets.collect();
            let count = lets.len();
            list.splice(i..=i, lets);
            i += count;
            continue;
        }
        i += 1;
    }
    let by_name: HashMap<&str, &Local> = locals.iter().map(|(n, l)| (n.as_str(), l)).collect();
    rewrite_stmts(list, &mut |e| {
        let ExprKind::Field { obj, name: field, .. } = &e.kind else { return };
        if !matches!(&obj.kind, ExprKind::Local(n) if n == name) {
            return;
        }
        e.kind = match by_name[field.as_str()] {
            Local::Is(value) => value.kind.clone(),
            Local::Has(local, ..) => ExprKind::Local(local.clone()),
        };
    });
}
