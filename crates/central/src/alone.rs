//! Classes that leave `equals` or `hashCode` to Java's `Object`, next to others of their kind that
//! have their own: an object of theirs is equal to itself only, and any number does for its hash. They
//! say so here as the others say theirs, and records next to them compare their parts.

use crate::ir::*;
use crate::simplify::{make, number};
use crate::specialize::Closed;
use crate::spelled;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

const EQUALS: &str = "equals/1";
const HASH: &str = "hashCode/0";

pub fn improve(p: &mut Closed) {
    // Records next to those are compared by their parts, as they always are.
    let records: Vec<String> = [(EQUALS, "equals"), (HASH, "hash")]
        .into_iter()
        .flat_map(|(method, op)| lacking(p, method, op, ClassKind::Record))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    spelled::improve(p, &records);
    let mut any = false;
    for (method, op) in [(EQUALS, "equals"), (HASH, "hash")] {
        let Some(like) = p.methods.iter().find(|(k, _)| k.1 == method).map(|(_, m)| m.clone()) else {
            continue;
        };
        for class in lacking(p, method, op, ClassKind::Class) {
            let (ty, line) = (Type::Class(class.clone(), Vec::new()), like.line);
            let object = |kind| Box::new(make(ty.clone(), line, kind));
            let other = "other".to_string();
            let (ret, value, params) = if method == HASH {
                (Type::I32, ExprKind::Int(0), Vec::new())
            } else {
                let (l, r) = (object(ExprKind::This), object(ExprKind::Local(other.clone())));
                let param = Param { name: other, ty: ty.clone() };
                (Type::Bool, ExprKind::Binary { op: BinOp::Eq, l, r }, vec![param])
            };
            let body = Stmt { line, kind: StmtKind::Return(Some(make(ret, line, value))) };
            let method = Method { params, body: Some(vec![body]), ..like.clone() };
            p.methods.insert((class, method.name.clone()), method);
            any = true;
        }
    }
    if any {
        number(p);
        p.settle();
    }
}

/// The classes that have to say it: those without the method that something calls it for, where it
/// calls it for others that have it as well.
fn lacking(p: &Closed, name: &str, op: &str, kind: ClassKind) -> HashSet<String> {
    let mut asked: HashSet<String> = HashSet::new();
    let mut see = |e: &Expr| match &e.kind {
        ExprKind::Op(o, args) if o == op => {
            asked.extend(args.iter().filter_map(|a| match &a.ty {
                Type::Class(c, _) => Some(c.clone()),
                _ => None,
            }));
        }
        ExprKind::Call { class, method, .. } if method == name => drop(asked.insert(class.clone())),
        _ => {}
    };
    p.methods.values().for_each(|m| walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {}));
    if asked.is_empty() {
        return HashSet::new();
    }
    let mut near: HashMap<&str, Vec<&str>> = HashMap::new();
    for c in p.classes.keys() {
        for above in p.supers(c).filter(|s| p.classes.contains_key(*s)) {
            near.entry(above).or_default().push(c);
            near.entry(c).or_default().push(above);
        }
    }
    let mut out = HashSet::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for class in &asked {
        if seen.contains(class.as_str()) {
            continue;
        }
        // What is asked of one is written for all that something of the program stands for together.
        let family = related(p, &near, class);
        seen.extend(&family);
        let made = || family.iter().filter(|c| p.created.contains(**c));
        if made().any(|c| p.implementation(c, name).is_some()) {
            let without = made().filter(|c| p.implementation(c, name).is_none());
            let classes = without.filter(|c| p.classes[**c].kind == kind);
            out.extend(
                classes.map(|c| if kind == ClassKind::Record { c.to_string() } else { topmost(p, c) }),
            );
        }
    }
    out
}

/// The classes of the program that have something above or below them in common with the class.
fn related<'p>(p: &'p Closed, near: &HashMap<&str, Vec<&'p str>>, class: &str) -> HashSet<&'p str> {
    let mut out = HashSet::new();
    let mut left: Vec<&str> = p.classes.get_key_value(class).map(|(c, _)| c.as_str()).into_iter().collect();
    while let Some(c) = left.pop() {
        if out.insert(c) {
            left.extend(near.get(c).into_iter().flatten());
        }
    }
    out
}

/// The class itself, or the one furthest above it that is a class of the program.
fn topmost(p: &Closed, class: &str) -> String {
    let above = p.supers(class).find(|c| p.classes.get(*c).is_some_and(|c| c.kind == ClassKind::Class));
    above.map_or_else(|| class.to_string(), |c| topmost(p, c))
}
