//! Objects that are nothing but what they hold. The library's own classes that a program needs beside
//! classes of its own often do no more, once the program is seen as a whole, than keep a list or a text
//! that they were made with: that list or text goes where the object did.

use crate::dissolve::takes_fields;
use crate::ir::*;
use crate::phantom::{class_types, expr_types, method_types};
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;

/// Takes such objects away; says whether there were any.
pub fn without(p: &mut Closed) -> bool {
    let mut found: HashMap<String, Type> = HashMap::new();
    for (name, c) in p.classes.iter().filter(|(n, c)| n.starts_with("java.") && c.kind == ClassKind::Class) {
        let mut own = c.fields.iter().filter(|f| !f.is_static);
        if let (Some(only), None, true) = (own.next(), own.next(), p.created.contains(name))
            && only.is_final
            && p.created.iter().all(|o| o == name || !p.extends(o, name))
        {
            found.insert(name.clone(), only.ty.clone());
        }
    }
    if found.is_empty() {
        return false;
    }
    let used = crate::plan::used_types(p);
    found.retain(|name, _| p.supers(name).all(|above| !used.contains(above)));
    for ((class, name), m) in &p.methods {
        if m.kind == MethodKind::Ctor && !takes_fields(name) {
            found.remove(class);
        }
    }
    let stay = others(p, &found);
    found.retain(|c, _| !stay.contains(c));
    if found.is_empty() {
        return false;
    }
    let mut held = |t: &mut Type| *t = with(t, &found);
    for c in p.classes.values_mut() {
        let supers = c.supers.clone();
        class_types(c, &mut held);
        c.supers = supers;
    }
    for s in &mut p.statics {
        held(&mut s.ty);
    }
    let mut plain = |e: &mut Expr| {
        let inner = match &mut e.kind {
            ExprKind::New { args, .. } if is_one(&e.ty, &found) => args.pop(),
            ExprKind::Field { obj, class, .. } if found.contains_key(class) => Some(std::mem::replace(
                &mut **obj,
                Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null },
            )),
            _ => None,
        };
        if let Some(inner) = inner {
            *e = inner;
        }
        expr_types(e, &mut |t| *t = with(t, &found));
    };
    for s in &mut p.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut plain));
    }
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut plain));
        method_types(m, &mut |t| *t = with(t, &found));
    }
    p.methods.retain(|k, m| !is_own(k, m, &found));
    p.created.retain(|c| !found.contains_key(c));
    p.settle();
    true
}

/// Whether it is a method of such an object, or makes one.
fn is_own(k: &MethodKey, m: &Method, found: &HashMap<String, Type>) -> bool {
    m.kind != MethodKind::Static && found.contains_key(&k.0)
}

fn is_one(t: &Type, found: &HashMap<String, Type>) -> bool {
    matches!(t, Type::Class(c, _) if found.contains_key(c))
}

fn with(t: &Type, found: &HashMap<String, Type>) -> Type {
    match t {
        Type::Class(c, _) if found.contains_key(c) => with(&found[c], found),
        Type::Class(..) => t.clone(),
        t => t.map(&mut |t| with(t, found)),
    }
}

/// Those whose objects are more than that to something: they are compared, or stand where any object can.
fn others(p: &Closed, found: &HashMap<String, Type>) -> HashSet<String> {
    let class = |t: &Type| match t {
        Type::Class(c, _) if found.contains_key(c) => Some(c.clone()),
        _ => None,
    };
    // How often there is a value of the class, less how often it stands where one is expected.
    let count: RefCell<HashMap<String, isize>> = RefCell::default();
    let see = |t: &Type, by: isize| {
        if let Some(c) = class(t) {
            *count.borrow_mut().entry(c).or_default() += by;
        }
    };
    let expected = |e: &Expr, to: &Type| {
        if class(&e.ty).is_some() && class(&e.ty) == class(to) {
            see(&e.ty, -1);
        }
    };
    let look = |e: &Expr| {
        see(&e.ty, 1);
        match &e.kind {
            ExprKind::Field { obj, class, .. } => expected(obj, &Type::Class(class.clone(), Vec::new())),
            ExprKind::Assign { target, value } => {
                expected(target, &target.ty);
                expected(value, &target.ty);
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                expected(l, &l.ty);
            }
            ExprKind::Cond { t, e: other, .. } => [t, other].iter().for_each(|x| expected(x, &e.ty)),
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                let to = targets(p, e);
                for (i, a) in args.iter().enumerate() {
                    let takes = |k: &MethodKey| {
                        p.methods.get(k).and_then(|m| m.params.get(i)).is_some_and(|q| q.ty == a.ty)
                    };
                    if !to.is_empty() && to.iter().all(takes) {
                        expected(a, &a.ty);
                    }
                }
            }
            ExprKind::Op(op, args) if matches!(op.as_str(), "needed" | "non_null") => {
                expected(&args[0], &e.ty)
            }
            _ => {}
        }
    };
    // Whoever asks one of them for something else than what it holds has it as a receiver.
    for m in p.methods.iter().filter(|(k, m)| !is_own(k, m, found)).map(|(_, m)| m) {
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| look(e), &mut |s| match &s.kind {
            StmtKind::Let { ty, init: Some(e), .. } => expected(e, ty),
            StmtKind::Expr(e) => expected(e, &e.ty),
            _ => {}
        });
        crate::collections::returned(m, &mut |e| expected(e, &m.ret));
    }
    for s in &p.statics {
        s.init.iter().for_each(|e| {
            walk_expr(e, &mut |e| look(e), &mut |_| {});
            expected(e, &s.ty);
        });
    }
    for c in p.classes.values() {
        c.constants.iter().flat_map(|k| &k.args).for_each(|e| walk_expr(e, &mut |e| look(e), &mut |_| {}));
    }
    count.into_inner().into_iter().filter(|(_, n)| *n > 0).map(|(c, _)| c).collect()
}
