//! Objects that do for every kind, although their class says one: `static final Iterator<Object> NONE
//! = new Iterator<>() { .. }`, which a method gives as an `Iterator<A>`. Where nothing in the class
//! gives a value of that one kind, or looks at one that it gets, it is a class for any kind, as
//! `Chain<A>` is, and each kind that something asks for gets an object of its own. One without fields
//! is made where it is given, if nothing asks which object it is.

use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Program) {
    // The statics that are given as something of another kind, with what they are to be then.
    let mut asked: HashMap<(String, String), HashSet<String>> = HashMap::new();
    walk_program(p, &mut |e| {
        if let ExprKind::Cast(of) = &e.kind
            && let Type::Class(to, args) = &e.ty
            && !args.is_empty()
            && let Some((class, name)) = named(of)
        {
            asked.entry((class.into(), name.into())).or_default().insert(to.clone());
        }
    });
    let mut found = Vec::new();
    for c in &p.classes {
        for f in c.fields.iter().filter(|f| f.is_static && f.is_final) {
            let Some(new @ Expr { ty: Type::Class(made, _), kind: ExprKind::New { .. }, .. }) = &f.init
            else {
                continue;
            };
            let key = (c.name.clone(), f.name.clone());
            let to = asked.get(&key).into_iter().flatten().filter(|to| *to != made);
            found.extend(to.map(|to| (key.clone(), new.clone(), made.clone(), to.clone())));
        }
    }
    let mut bare = HashMap::new();
    for (key, new, made, to) in found {
        if generic(p, &made, &to) && !compared(p, [&made, &to]) {
            let class = p.classes.iter_mut().find(|c| c.name == made).expect("it was made generic");
            if crate::titles::is_nameless(&made) {
                class.short = crate::generate::camel(&key.1);
            }
            bare.insert(key, new);
        }
    }
    if bare.is_empty() {
        return;
    }
    each(p, &mut |e| {
        if let ExprKind::Cast(of) = &e.kind
            && let Type::Class(_, kinds) = &e.ty
            && let Some(new) = named(of).and_then(|(c, n)| bare.get(&(c.to_string(), n.to_string())))
            && let Type::Class(made, _) = &new.ty
        {
            *e = Expr { ty: Type::Class(made.clone(), kinds.clone()), line: e.line, ..new.clone() };
        }
    });
}

/// Whether the program asks if an object of one of the classes is the same as another, or whether
/// those of the first have fields.
fn compared(p: &Program, [made, to]: [&str; 2]) -> bool {
    let one = |e: &Expr| matches!(&e.ty, Type::Class(n, _) if n == made || n == to);
    let mut found = p.classes.iter().any(|c| c.name == made && c.fields.iter().any(|f| !f.is_static));
    walk_program(p, &mut |e| {
        if let ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } = &e.kind {
            found |=
                one(l) && !matches!(r.kind, ExprKind::Null) || one(r) && !matches!(l.kind, ExprKind::Null);
        }
    });
    found
}

/// Calls `f` on each expression of the program, after those in it.
fn each(p: &mut Program, f: &mut dyn FnMut(&mut Expr)) {
    for c in &mut p.classes {
        let inits = c.fields.iter_mut().filter_map(|f| f.init.as_mut());
        for e in inits.chain(c.constants.iter_mut().flat_map(|k| &mut k.args)) {
            rewrite(e, f);
        }
        for body in c.methods.iter_mut().filter_map(|m| m.body.as_mut()) {
            rewrite_stmts(body, f);
        }
    }
}

/// The static that the expression is.
pub fn named(e: &Expr) -> Option<(&str, &str)> {
    match &e.kind {
        ExprKind::Static { class, name } => Some((class, name)),
        ExprKind::Cast(e) => named(e),
        ExprKind::Op(name, args) if name == "needed" => named(&args[0]),
        _ => None,
    }
}

fn walk_program<'a>(p: &'a Program, f: &mut dyn FnMut(&'a Expr)) {
    for c in &p.classes {
        let inits = c.fields.iter().filter_map(|f| f.init.as_ref());
        for e in inits.chain(c.constants.iter().flat_map(|k| &k.args)) {
            walk_expr(e, f, &mut |_| {});
        }
        for body in c.methods.iter().filter_map(|m| m.body.as_deref()) {
            walk(body, f, &mut |_| {});
        }
    }
}

/// Makes the class one for any kind of `to`, if it can be.
fn generic(p: &mut Program, made: &str, to: &str) -> bool {
    let Some(above) = p.classes.iter().find(|c| c.name == to) else { return false };
    let Some(i) = p.classes.iter().position(|c| c.name == made) else { return false };
    let class = &p.classes[i];
    // An unknown one, as a type without its parameters has, is any.
    let any = |t: &Type| matches!(t, Type::Any | Type::Var(_));
    if !class.params.is_empty()
        || !matches!(&class.supers[..], [Type::Class(n, args)] if n == to && args.iter().all(any))
        || class.fields.iter().any(|f| !f.is_static && open(&f.ty))
        || above.params.is_empty()
    {
        return false;
    }
    let params: Vec<String> = (0..above.params.len()).map(|i| format!("{made}.{i}")).collect();
    let vars: Vec<Type> = params.iter().cloned().map(Type::Var).collect();
    let subst = |t: &Type| with(t, &above.params, &vars);
    let mut methods = class.methods.clone();
    for m in &mut methods {
        let Some(said) = above.methods.iter().find(|a| a.name == m.name) else { continue };
        let body = m.body.as_deref().unwrap_or_default();
        if open(&said.ret) {
            let mut gives = false;
            walk(body, &mut |_| {}, &mut |s| {
                gives |= matches!(&s.kind, StmtKind::Return(Some(e)) if !matches!(e.kind, ExprKind::Null));
            });
            if gives {
                return false;
            }
        }
        for (q, said) in m.params.iter_mut().zip(&said.params).filter(|(_, said)| open(&said.ty)) {
            if crate::simplify::uses(body, &q.name) {
                return false;
            }
            q.ty = subst(&said.ty);
        }
        if open(&said.ret) {
            m.ret = subst(&said.ret);
        }
    }
    let own = Type::Class(made.to_string(), vars.clone());
    for body in methods.iter_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut |e| {
            if matches!(&e.ty, Type::Class(n, _) if n == made) {
                e.ty = own.clone();
            }
        });
    }
    let class = &mut p.classes[i];
    (class.params, class.supers) = (params, vec![Type::Class(to.to_string(), vars)]);
    class.methods = methods;
    true
}

/// Marks the casts of objects to one kind of a class that were made as another: the program goes on
/// with them, and here none of them is one.
pub fn refuse(p: &mut Closed) {
    let mut methods = std::mem::take(&mut p.methods);
    let known: &Closed = p;
    for body in methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Cast(of) = &e.kind
                && let (Type::Class(from, _), Type::Class(to, _)) = (&of.ty, &e.ty)
                && let Some((class, _)) = known.kinds.get(to).filter(|k| !k.1.is_empty())
                && let mut above = known.all_supers(from).into_iter()
                && let Some(own) = above.find(|c| known.kinds.get(*c).is_some_and(|k| k.0 == *class))
                && own != to
                && known.made(from).next().is_some()
                && !known.made(from).any(|c| known.extends(c, to))
            {
                let class = crate::simplify::simple(class);
                let what = format!("a `{class}` of one kind that is given as one of another");
                let text = Expr { id: 0, ty: Type::Str, line: e.line, kind: ExprKind::Str(what) };
                e.kind = ExprKind::Op("todo".into(), vec![text]);
            }
        });
    }
    p.methods = methods;
}

/// The type with others for the variables with these names.
pub fn with(t: &Type, names: &[String], to: &[Type]) -> Type {
    match t {
        Type::Var(v) => names.iter().position(|n| n == v).map_or(t.clone(), |i| to[i].clone()),
        other => other.map(&mut |t| with(t, names, to)),
    }
}

/// Whether the type says that something is of any kind.
fn open(t: &Type) -> bool {
    matches!(t, Type::Any | Type::Var(_)) || t.parts().iter().any(open)
}
