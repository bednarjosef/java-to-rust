//! Objects that stand in for something of the library that someone else has as well: `new Out(text)`,
//! whose methods write to the text that whoever made it goes on with, or an object around what looks
//! through a text. Rust lends the thing itself, and what the methods do is a function that takes it.

use crate::infer::pure;
use crate::ir::*;
use crate::phantom::{class_types, expr_types, method_types};
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// The field that such a class has, and its type.
type Found = HashMap<String, (String, Type)>;

/// Puts what such objects hold in their place; says whether there were any.
pub fn without(p: &mut Closed) -> bool {
    let sure = sure(p);
    replaced(p) || sure
}

/// `text instanceof StringBuilder ? new One(text) : new Other(text)` is about whether there is a text:
/// where there always is, nothing is made of the other class.
fn sure(p: &mut Closed) -> bool {
    let mut tests: Vec<(ExprId, ExprId)> = Vec::new();
    crate::dissolve::each_expr(p, &mut |e| match &e.kind {
        ExprKind::Is { e: of, .. } if of.ty == Type::Builder => tests.push((e.id, of.id)),
        ExprKind::Binary { op: BinOp::Ne, l, r } if l.ty == Type::Builder && r.ty == Type::Null => {
            tests.push((e.id, l.id));
        }
        _ => {}
    });
    if tests.is_empty() || ones(p).len() < 2 {
        return false;
    }
    let facts = crate::infer::infer(p);
    let there = |of: ExprId| facts.exprs.get(of as usize).copied().flatten().is_some_and(|t| !facts.null(t));
    let holds: HashSet<ExprId> = tests.into_iter().filter(|(_, of)| there(*of)).map(|(e, _)| e).collect();
    if holds.is_empty() {
        return false;
    }
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if holds.contains(&e.id) {
                e.kind = ExprKind::Bool(true);
            }
        });
    }
    crate::simplify::simplify(p);
    let mut made: HashSet<String> = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| {
        if let (ExprKind::New { .. }, Type::Class(c, _)) = (&e.kind, &e.ty) {
            made.insert(c.clone());
        }
    });
    let gone: Vec<String> = ones(p).into_keys().filter(|c| !made.contains(c)).collect();
    p.created.retain(|c| !gone.contains(c));
    p.settle();
    crate::one_kind::named(p);
    true
}

/// The classes whose objects only hold something of the library.
fn ones(p: &Closed) -> Found {
    let mut found = Found::new();
    for (name, c) in p.classes.iter().filter(|(_, c)| c.kind == ClassKind::Class && !c.absent) {
        let mut own = c.fields.iter().filter(|f| !f.is_static);
        if let (Some(only), None) = (own.next(), own.next())
            && stands(&only.ty)
            && p.created.contains(name)
            && p.created.iter().all(|o| o == name || !p.extends(o, name))
            && made_with(p, name, &only.name)
        {
            found.insert(name.clone(), (only.name.clone(), only.ty.clone()));
        }
    }
    found
}

fn replaced(p: &mut Closed) -> bool {
    let mut found = ones(p);
    if found.is_empty() {
        return false;
    }
    let mut used = crate::plan::held_types(p);
    let code = p.methods.iter().filter(|(_, m)| {
        m.kind != MethodKind::Static && m.body.as_ref().is_some_and(|b| !crate::one_kind::plain(m, b))
    });
    used.extend(code.map(|(k, _)| k.0.clone()));
    found.retain(|name, _| p.supers(name).all(|above| !used.contains(above)));
    // Text that nobody else has is the object's own.
    let mut given: HashSet<String> = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| {
        if let (ExprKind::New { args, .. }, Type::Class(c, _)) = (&e.kind, &e.ty)
            && let [of] = &args[..]
            && (pure(of) || of.ty != Type::Builder)
        {
            given.insert(c.clone());
        }
    });
    found.retain(|name, _| given.contains(name));
    loop {
        let others = others(p, &found);
        let before = found.len();
        found.retain(|c, _| !others.contains(c));
        if found.len() == before {
            break;
        }
    }
    if found.is_empty() {
        return false;
    }
    let mut held = |t: &mut Type| *t = with(t, &found);
    for c in p.classes.values_mut() {
        let supers = c.supers.clone();
        class_types(c, &mut held);
        c.supers = supers;
    }
    p.statics.iter_mut().for_each(|s| held(&mut s.ty));
    let mut next = p.exprs;
    let mut plain = |e: &mut Expr| {
        match &mut e.kind {
            ExprKind::New { args, .. } if is_one(&e.ty, &found) => {
                *e = args.pop().expect("it is made with one");
            }
            ExprKind::Field { obj, class, .. } if found.contains_key(class) => {
                let nothing = Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null };
                *e = std::mem::replace(&mut **obj, nothing);
            }
            ExprKind::Call { class, on, recv, args, direct, .. } if found.contains_key(class) => {
                args.splice(0..0, recv.take().map(|r| *r));
                (*on, *direct) = (None, true);
            }
            _ => {}
        }
        expr_types(e, &mut |t| *t = with(t, &found));
    };
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut plain));
    p.methods.retain(|k, m| m.kind != MethodKind::Ctor || !found.contains_key(&k.0));
    for (k, m) in &mut p.methods {
        let body = m.body.get_or_insert_default();
        if let Some((field, ty)) = found.get(&k.0)
            && m.kind == MethodKind::Instance
        {
            m.kind = MethodKind::Static;
            m.params.insert(0, Param { name: field.clone(), ty: ty.clone() });
            rewrite_stmts(body, &mut |e| {
                if matches!(e.kind, ExprKind::This) {
                    e.kind = ExprKind::Local(field.clone());
                }
            });
            chained(body);
        }
        rewrite_stmts(body, &mut plain);
        method_types(m, &mut |t| *t = with(t, &found));
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if e.id == 0 {
                next += 1;
                e.id = next;
            }
        });
    }
    p.exprs = next + 1;
    p.created.retain(|c| !found.contains_key(c));
    p.settle();
    true
}

/// What the library has that two can hold at once.
fn stands(t: &Type) -> bool {
    *t == Type::Builder || matches!(t, Type::Lib(name) if name == "Matcher")
}

/// `text.append(x); return text;` gives what the step gives.
fn chained(body: &mut Vec<Stmt>) {
    let [first, Stmt { kind: StmtKind::Return(Some(last)), .. }] = &body[..] else { return };
    let StmtKind::Expr(e) = &first.kind else { return };
    if let (ExprKind::Op(op, args), ExprKind::Local(name)) = (&e.kind, &last.kind)
        && op.starts_with("sb.append")
        && is_part(&args[0], name)
        && e.ty == Type::Builder
    {
        let step = e.clone();
        body.truncate(1);
        body[0].kind = StmtKind::Return(Some(step));
    }
}

/// Whether it is the local, or a field of it, which may have to be there.
fn is_part(e: &Expr, name: &str) -> bool {
    match &e.kind {
        ExprKind::Local(n) => n == name,
        ExprKind::Field { obj, .. } => is_part(obj, name),
        ExprKind::Op(op, args) => op == "needed" && is_part(&args[0], name),
        _ => false,
    }
}

/// Whether the class has one constructor, that puts what it is given into the field.
fn made_with(p: &Closed, class: &str, field: &str) -> bool {
    let mut ctors = p.methods.iter().filter(|(k, m)| k.0 == class && m.kind == MethodKind::Ctor);
    let (Some((_, m)), None) = (ctors.next(), ctors.next()) else { return false };
    let mut code = m.body.iter().flatten().filter(|s| !matches!(s.kind, StmtKind::Fields));
    let (Some(Stmt { kind: StmtKind::Expr(e), .. }), None) = (code.next(), code.next()) else { return false };
    let ExprKind::Assign { target, value } = &e.kind else { return false };
    let own = matches!(&target.kind, ExprKind::Field { obj, name, .. }
        if name == field && matches!(obj.kind, ExprKind::This));
    let [given] = &m.params[..] else { return false };
    own && matches!(&value.kind, ExprKind::Local(n) if *n == given.name)
}

fn is_one(t: &Type, found: &Found) -> bool {
    matches!(t, Type::Class(c, _) if found.contains_key(c))
}

fn with(t: &Type, found: &Found) -> Type {
    match t {
        Type::Class(c, _) if found.contains_key(c) => found[c].1.clone(),
        Type::Class(..) => t.clone(),
        t => t.map(&mut |t| with(t, found)),
    }
}

/// Those whose objects are more than that: something asks which one it is, or has it as one of any kind.
fn others(p: &Closed, found: &Found) -> HashSet<String> {
    let class = |t: &Type| match t {
        Type::Class(c, _) if found.contains_key(c) => Some(c.clone()),
        _ => None,
    };
    let mut out: HashSet<String> = HashSet::new();
    let mut look = |e: &Expr| match &e.kind {
        ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
            out.extend(class(&l.ty).into_iter().chain(class(&r.ty)));
        }
        ExprKind::Cast(of) if of.ty != e.ty => out.extend(class(&of.ty).into_iter().chain(class(&e.ty))),
        ExprKind::Is { e, .. } => out.extend(class(&e.ty)),
        ExprKind::Assign { target, .. } => {
            if let ExprKind::Field { class, obj, .. } = &target.kind
                && !matches!(obj.kind, ExprKind::This)
                && found.contains_key(class)
            {
                out.insert(class.clone());
            }
        }
        // The library asks an object for its text, and for whether it is equal to another one.
        ExprKind::Op(op, args) if op != "needed" && op != "non_null" => {
            out.extend(args.iter().filter_map(|a| class(&a.ty)));
        }
        ExprKind::Concat(args) => out.extend(args.iter().filter_map(|a| class(&a.ty))),
        ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
            let to = crate::there::targets(p, e);
            for (i, a) in args.iter().enumerate() {
                let takes = |k: &MethodKey| {
                    p.methods.get(k).and_then(|m| m.params.get(i)).is_some_and(|q| q.ty == a.ty)
                };
                if !to.iter().all(takes) {
                    out.extend(class(&a.ty));
                }
            }
        }
        _ => {}
    };
    crate::dissolve::each_expr(p, &mut look);
    out
}
