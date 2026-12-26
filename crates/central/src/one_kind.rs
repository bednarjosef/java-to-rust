//! Interfaces, and abstract classes without code, that only one class of objects is of. Whatever a place says that it holds such a thing
//! has an object of that class, or nothing: it says the class instead, and what is known of the class is
//! known of the place.

use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashMap;

/// Whether the method is a constructor that does nothing of its own.
pub fn plain(m: &Method, body: &[Stmt]) -> bool {
    let nothing = |s: &Stmt| match &s.kind {
        StmtKind::Fields => true,
        StmtKind::Construct { args, .. } => args.is_empty(),
        _ => false,
    };
    m.kind == MethodKind::Ctor && body.iter().all(nothing)
}

/// Names the class where the program names such a kind; says whether there was any.
pub fn named(p: &mut Closed) -> bool {
    let code: Vec<&str> = p
        .methods
        .iter()
        .filter(|(_, m)| m.kind != MethodKind::Static && m.body.as_ref().is_some_and(|b| !plain(m, b)))
        .map(|(k, _)| k.0.as_str())
        .collect();
    let mut found: HashMap<String, String> = HashMap::new();
    for (name, c) in &p.classes {
        let above = match c.kind {
            ClassKind::Interface => true,
            ClassKind::Class => !p.created.contains(name) && c.fields.iter().all(|f| f.is_static),
            _ => false,
        };
        if !above || c.absent || code.contains(&name.as_str()) {
            continue;
        }
        let mut made = p.created.iter().filter(|o| *o != name && p.extends(o, name));
        if let (Some(one), None) = (made.next(), made.next())
            && matches!(p.classes[one].kind, ClassKind::Class | ClassKind::Record)
            && p.classes.iter().all(|(o, c)| c.kind != ClassKind::Enum || !p.extends(o, name))
        {
            found.insert(name.clone(), one.clone());
        }
    }
    if found.is_empty() {
        return false;
    }
    let mut named = |t: &mut Type| {
        *t = with(t, &found);
    };
    for c in p.classes.values_mut() {
        let supers = c.supers.clone();
        crate::phantom::class_types(c, &mut named);
        c.supers = supers;
    }
    for s in &mut p.statics {
        named(&mut s.ty);
        s.init.iter_mut().for_each(|e| rewrite(e, &mut |e| crate::phantom::expr_types(e, &mut named)));
    }
    p.methods.values_mut().for_each(|m| crate::phantom::method_types(m, &mut named));
    let mut plain = |e: &mut Expr| match &mut e.kind {
        ExprKind::Call { class, recv: Some(_), .. } => {
            if let Some(one) = found.get(class.as_str()) {
                class.clone_from(one);
            }
        }
        ExprKind::Cast(of) if matches!((&of.ty, &e.ty), (Type::Class(a, _), Type::Class(b, _)) if a == b) => {
            let of =
                std::mem::replace(&mut **of, Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null });
            *e = of;
        }
        _ => {}
    };
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut plain));
    }
    for s in &mut p.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut plain));
    }
    for c in p.classes.values_mut() {
        c.fields.iter_mut().filter_map(|f| f.init.as_mut()).for_each(|e| rewrite(e, &mut plain));
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut plain));
    }
    true
}

fn with(t: &Type, found: &HashMap<String, String>) -> Type {
    match t {
        Type::Class(c, _) => {
            found.get(c).map_or_else(|| t.clone(), |one| Type::Class(one.clone(), Vec::new()))
        }
        t => t.map(&mut |t| with(t, found)),
    }
}
