//! Classes that leave `equals` or `hashCode` to Java's `Object`, next to others of their kind that
//! have their own: an object of theirs is equal to itself only, and any number does for its hash. They
//! say so here as the others say theirs.

use crate::ir::*;
use crate::simplify::{make, number};
use crate::specialize::Closed;
use hashbrown::HashSet;

const EQUALS: &str = "equals/1";
const HASH: &str = "hashCode/0";

pub fn improve(p: &mut Closed) {
    let mut any = false;
    for (method, op) in [(EQUALS, "equals"), (HASH, "hash")] {
        let Some(like) = p.methods.iter().find(|(k, _)| k.1 == method).map(|(_, m)| m.clone()) else {
            continue;
        };
        for class in lacking(p, method, op) {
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
fn lacking(p: &Closed, name: &str, op: &str) -> HashSet<String> {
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
    let mut out = HashSet::new();
    for class in asked {
        let made = || p.created.iter().filter(|c| p.extends(c, &class));
        let classes = made().all(|c| p.classes[c].kind == ClassKind::Class);
        if classes && made().any(|c| p.implementation(c, name).is_some()) {
            let without = made().filter(|c| p.implementation(c, name).is_none());
            out.extend(without.map(|c| topmost(p, c)));
        }
    }
    out
}

/// The class itself, or the one furthest above it that is a class of the program.
fn topmost(p: &Closed, class: &str) -> String {
    let above = p.supers(class).find(|c| p.classes.get(*c).is_some_and(|c| c.kind == ClassKind::Class));
    above.map_or_else(|| class.to_string(), |c| topmost(p, c))
}
