//! Whether there is one yet. What the program has only one of is not handed around, but where it is
//! made when someone asks for it first, `if (cached == null) cached = load();`, something has to know
//! whether that has happened: `if !self.loaded { self.load(); self.loaded = true; }`.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::touches::UNSAID;

/// Lets a truth value say whether there is an object of a class that has nothing any more, where the
/// program asks for no more of it than that. `nothing`: the constructor of what is left.
pub fn flags(p: &mut Closed, nothing: &str) -> bool {
    let mut left: Vec<String> = crate::only::left(p).into_iter().filter(|c| is_token(p, c)).collect();
    left.sort();
    left.iter().for_each(|c| flag(p, c, nothing));
    !left.is_empty()
}

/// Whether nothing takes an object of the class for anything but whether it is there.
fn is_token(p: &Closed, class: &str) -> bool {
    let is = |t: &Type| matches!(t, Type::Class(c, _) if c == class);
    fn within(t: &Type, is: &dyn Fn(&Type) -> bool) -> bool {
        t.parts().iter().any(|t| is(t) || within(t, is))
    }
    // How often there is a value that can be one, and how often that goes where it can be a truth value.
    let (mut all, mut known, mut fine) = (0, 0, true);
    let one = |e: &Expr| usize::from(is(&e.ty));
    let none = |e: &Expr| matches!(e.kind, ExprKind::Null);
    // The arguments that go to such a parameter, whichever method is called.
    let given = |class: &str, method: &str, args: &[Expr]| {
        let called = p.methods.iter().filter(|(k, _)| k.1 == method);
        let mut called =
            called.filter(|(k, _)| k.0 == class || p.extends(&k.0, class) || p.extends(class, &k.0));
        let to_one = |i: usize| called.clone().all(|(_, m)| m.params.get(i).is_some_and(|q| is(&q.ty)));
        let fits = args.iter().enumerate().filter(|(i, a)| is(&a.ty) && to_one(*i)).count();
        // One that says that there is none.
        let lacks = called.any(|(_, m)| m.params.iter().zip(args).any(|(q, a)| is(&q.ty) && none(a)));
        (fits, lacks)
    };
    let mut look = |e: &Expr| {
        all += one(e);
        fine &= !within(&e.ty, &is);
        known += match &e.kind {
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if none(l) || none(r) => one(l) + one(r),
            ExprKind::Assign { target, value } if is(&target.ty) => 1 + one(value),
            ExprKind::Cond { t, e: other, .. } if is(&e.ty) => one(t) + one(other),
            // What it says of itself is no more than what it is.
            ExprKind::Op(name, args) if name == "text" => args.iter().map(one).sum(),
            ExprKind::Call { class, method, args, .. } => {
                let (fits, lacks) = given(class, method, args);
                fine &= !lacks;
                fits
            }
            ExprKind::New { ctor, args } => {
                let Type::Class(made, _) = &e.ty else { return };
                let (fits, lacks) = given(made, ctor, args);
                fine &= !lacks;
                fits
            }
            _ => 0,
        };
        let has = matches!(
            e.kind,
            ExprKind::Local(_)
                | ExprKind::Static { .. }
                | ExprKind::Field { .. }
                | ExprKind::Call { .. }
                | ExprKind::New { .. }
                | ExprKind::Cond { .. }
                | ExprKind::Assign { .. }
        );
        fine &= !is(&e.ty) || has && !p.needed.contains(&e.id);
    };
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args);
    let firsts = p.statics.iter().filter_map(|s| s.init.as_ref());
    firsts.chain(constants).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    // The library calls these for objects that it is given.
    let unsaid = |k: &MethodKey| k.0 == class && UNSAID.contains(&k.1.as_str());
    let bodies = || p.methods.iter().filter(|(k, _)| !unsaid(k)).map(|(_, m)| m);
    for m in bodies() {
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    known += p.statics.iter().filter(|s| is(&s.ty)).filter_map(|s| s.init.as_ref()).map(one).sum::<usize>();
    let mut fields = p.classes.values().flat_map(|c| &c.fields).map(|f| &f.ty);
    fine &= !fields.any(|t| within(t, &is)) && !p.statics.iter().any(|s| within(&s.ty, &is));
    for m in bodies() {
        let body = m.body.as_deref().unwrap_or_default();
        let mut taken = |e: &Expr| {
            if let ExprKind::Lambda { params, .. } = &e.kind {
                fine &= !params.iter().any(|q| is(&q.ty) || within(&q.ty, &is));
            }
        };
        walk(body, &mut taken, &mut |_| {});
        if is(&m.ret) {
            crate::collections::returned(m, &mut |e| {
                known += one(e);
                fine &= is(&e.ty);
            });
        }
        fine &= !within(&m.ret, &is) && !m.params.iter().any(|q| within(&q.ty, &is));
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { ty, init: Some(e), .. } if is(ty) => known += one(e),
            StmtKind::Let { ty, .. } => fine &= !within(ty, &is),
            StmtKind::Expr(e) => known += one(e),
            StmtKind::Construct { on, .. } => fine &= !is(on),
            _ => {}
        });
    }
    fine && all == known
}

fn flag(p: &mut Closed, class: &str, nothing: &str) {
    // Nobody has an object that these could be asked for.
    p.methods.retain(|k, _| k.0 != class || k.1 != nothing && !UNSAID.contains(&k.1.as_str()));
    let is = |t: &Type| matches!(t, Type::Class(c, _) if c == class);
    let short = p.classes[class].short.clone();
    let none = |e: &mut Expr| {
        if matches!(e.kind, ExprKind::Null) {
            (e.kind, e.ty) = (ExprKind::Bool(false), Type::Bool);
        }
    };
    let mut change = |e: &mut Expr| {
        let found = is(&e.ty);
        match &mut e.kind {
            ExprKind::Binary { op, l, r } if is(&l.ty) || is(&r.ty) => {
                let asked = if is(&l.ty) { l } else { r };
                let mut there = (**asked).clone();
                there.ty = Type::Bool;
                e.kind = match op {
                    BinOp::Ne => there.kind,
                    _ => ExprKind::Unary { op: UnOp::Not, e: Box::new(there) },
                };
            }
            ExprKind::Assign { target, value } if is(&target.ty) => none(value),
            ExprKind::Op(name, args) if name == "text" && args.iter().any(|a| is(&a.ty)) => {
                e.kind = ExprKind::Str(short.clone());
            }
            ExprKind::Cond { t, e, .. } if found => [t, e].into_iter().for_each(|e| none(e)),
            _ => {}
        }
    };
    let mut kinds = |e: &mut Expr| {
        if is(&e.ty) {
            e.ty = Type::Bool;
            if matches!(&e.kind, ExprKind::New { ctor, .. } if ctor == nothing) {
                e.kind = ExprKind::Bool(true);
            }
        }
    };
    let types = |t: &mut Type| {
        if is(t) {
            *t = Type::Bool;
        }
    };
    for s in &mut p.statics {
        if let Some(e) = &mut s.init {
            if is(&s.ty) {
                none(e);
            }
            rewrite(e, &mut change);
            rewrite(e, &mut kinds);
        }
        types(&mut s.ty);
    }
    for c in p.classes.values_mut() {
        c.fields.iter_mut().for_each(|f| types(&mut f.ty));
        for e in c.constants.iter_mut().flat_map(|c| &mut c.args) {
            rewrite(e, &mut change);
            rewrite(e, &mut kinds);
        }
    }
    for m in p.methods.values_mut() {
        types(&mut m.ret);
        m.params.iter_mut().for_each(|q| types(&mut q.ty));
        let Some(body) = &mut m.body else { continue };
        crate::dissolve::each_stmt(body, &mut |s| {
            if let StmtKind::Let { ty, init, .. } = &mut s.kind
                && is(ty)
            {
                init.iter_mut().for_each(none);
                *ty = Type::Bool;
            }
        });
        rewrite_stmts(body, &mut change);
        rewrite_stmts(body, &mut kinds);
    }
}
