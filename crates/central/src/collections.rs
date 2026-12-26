//! Places whose type says no more than that they hold a collection: `Iterable<String> names()`.
//! Where all that goes into them are sets, they hold a set. Where one gets a list here and a set
//! there, and all that the program does is go over what it got, each time gets a list.

use crate::copies::{Of, copied};
use crate::infer::{Facts, Ty};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashSet;

/// The program where such places hold one kind of collection, if there are any with several.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut both = HashSet::new();
    let mut lists = HashSet::new();
    let mut see = |e: &Expr| {
        let Some(t) = f.exprs.get(e.id as usize).copied().flatten() else { return };
        if f.holds_both(t) {
            both.insert(f.root(t.node));
            if matches!(e.ty, Type::List(_) | Type::Deque(_)) && !hands_on(e) {
                lists.insert(f.root(t.node));
            }
        }
    };
    crate::dissolve::each_expr(p, &mut see);
    if both.is_empty() {
        return None;
    }
    let mut sets: HashSet<u32> = both.difference(&lists).copied().collect();
    let mut out = p.clone();
    // Where something is done with one that no set can do, it stays what it is.
    while !sets.is_empty() {
        let mut all = Sets { f, sets: &sets, others: HashSet::new() };
        all.program(&mut out);
        let others = all.others;
        if others.is_empty() {
            break;
        }
        sets.retain(|s| !others.contains(s));
        out.clone_from(p);
    }
    if !lists.is_empty() {
        singles(p, f, &lists, &mut out);
        let missing =
            |e: &Expr| hands_on(e) && f.exprs.get(e.id as usize).copied().flatten().is_none_or(|t| f.null(t));
        let of = Of {
            place: |t| matches!(t, Type::List(_)),
            other: |t| matches!(t, Type::Set(_)),
            reads: goes_over,
            copied: |t| (Type::List(Box::new(t.parts()[0].clone())), "list.copy"),
            changes: true,
            missing: &missing,
        };
        let with_sets = out.clone();
        copied(&with_sets, &of, &mut out);
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// A set of one element, or none, that is made for a place that gets lists too, is such a list.
fn singles(p: &Closed, f: &Facts, lists: &HashSet<u32>, out: &mut Closed) {
    let is_list = |t: &Type| matches!(t, Type::List(_));
    let made = |e: &mut Expr| {
        let of_lists = |e: &Expr| {
            let t = f.exprs.get(e.id as usize).copied().flatten();
            t.is_some_and(|t| lists.contains(&f.root(t.node)))
        };
        if let ExprKind::Op(op, args) = &mut e.kind
            && op == "set.of"
            && matches!(&args[..], [] | [Expr { kind: ExprKind::Items(_), .. }])
            && args.iter().all(|a| matches!(&a.kind, ExprKind::Items(items) if items.len() < 2))
            && let Type::Set(of) = &e.ty
        {
            let ty = Type::List(of.clone());
            if of_lists(e) {
                e.ty = ty;
                if let ExprKind::Op(op, _) = &mut e.kind {
                    *op = "list.of".into();
                }
            }
        }
    };
    fn each(e: &mut Expr, made: &impl Fn(&mut Expr)) {
        match &mut e.kind {
            ExprKind::Cond { t, e, .. } => {
                each(t, made);
                each(e, made);
            }
            _ => made(e),
        }
    }
    fn given(s: &mut Stmt, made: &impl Fn(&mut Expr)) {
        if let StmtKind::Return(Some(e)) = &mut s.kind {
            each(e, made);
        }
        own_bodies(s, &mut |body| body.iter_mut().for_each(|s| given(s, made)));
    }
    let mut at_places = |e: &mut Expr| {
        let to = crate::there::targets(p, e);
        match &mut e.kind {
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } if !to.is_empty() => {
                for (i, a) in args.iter_mut().enumerate() {
                    let takes = |k| p.methods.get(k).and_then(|m| m.params.get(i));
                    if to.iter().all(|k| takes(k).is_some_and(|q| is_list(&q.ty))) {
                        each(a, &made);
                    }
                }
            }
            ExprKind::Assign { target, value, .. } if is_list(&target.ty) => each(value, &made),
            _ => {}
        }
    };
    for m in out.methods.values_mut() {
        let gives = is_list(&m.ret);
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut at_places);
        if gives {
            body.iter_mut().for_each(|s| given(s, &made));
        }
        crate::unrelated::every(body, &mut |s| {
            if let StmtKind::Let { init: Some(e), ty, .. } = &mut s.kind
                && is_list(ty)
            {
                each(e, &made);
            }
        });
    }
}

/// Whether the value is one that something else had before, and not one that is made here.
pub fn hands_on(e: &Expr) -> bool {
    match &e.kind {
        // `text.append(more)` is the text itself.
        ExprKind::Op(_, args) if e.ty == Type::Builder => {
            args.first().is_some_and(|a| a.ty == Type::Builder && hands_on(a))
        }
        ExprKind::Op(op, args) => {
            let inside = |a: &Expr| a.ty.parts().iter().any(|t| *t == e.ty || t.parts().contains(&e.ty));
            op == "non_null" || args.first().is_some_and(inside)
        }
        ExprKind::NewArray(_) | ExprKind::Items(_) | ExprKind::New { .. } => false,
        _ => true,
    }
}

/// Gives the places of some groups the type of a set.
struct Sets<'a> {
    f: &'a Facts,
    sets: &'a HashSet<u32>,
    /// Those of them that something else is done with.
    others: HashSet<u32>,
}

impl Sets<'_> {
    fn ty(&self, t: &Type, ty: Ty) -> Type {
        let mut args = self.f.args_as(ty, t).into_iter();
        let mut of = |t: &Type| args.next().map_or(t.clone(), |a| self.ty(t, a));
        match t {
            Type::List(of_what) if self.sets.contains(&self.f.root(ty.node)) => {
                Type::Set(Box::new(of(of_what)))
            }
            Type::Fn(params, gives) => {
                let params = params.iter().map(&mut of).collect();
                Type::Fn(params, Box::new(of(gives)))
            }
            Type::Class(..) | Type::Boxed(_) => t.clone(),
            t => t.map(&mut of),
        }
    }

    fn program(&mut self, out: &mut Closed) {
        for (class, c) in &mut out.classes {
            for field in &mut c.fields {
                if let Some(t) = self.f.fields.get(&(class.clone(), field.name.clone())) {
                    field.ty = self.ty(&field.ty, *t);
                }
            }
        }
        let nowhere = MethodKey::default();
        for s in &mut out.statics {
            s.ty = self.ty(&s.ty, self.f.statics[&(s.class.clone(), s.name.clone())]);
            s.init.iter_mut().for_each(|e| self.expr(&nowhere, e));
        }
        for constant in out.classes.values_mut().flat_map(|c| &mut c.constants) {
            constant.args.iter_mut().for_each(|e| self.expr(&nowhere, e));
        }
        for (k, m) in &mut out.methods {
            m.params.iter_mut().for_each(|x| self.local(k, &x.name, &mut x.ty));
            m.ret = self.ty(&m.ret, self.f.returns[k]);
            for s in m.body.iter_mut().flatten() {
                self.stmt(k, s);
                rewrite_stmt(s, &mut |e| self.expr(k, e));
            }
        }
    }

    fn local(&self, k: &MethodKey, name: &str, ty: &mut Type) {
        if let Some(t) = self.f.locals.get(&(k.clone(), name.to_string())) {
            *ty = self.ty(ty, *t);
        }
    }

    /// The locals that the statement and those in it declare.
    fn stmt(&self, k: &MethodKey, s: &mut Stmt) {
        if let StmtKind::Let { name, ty, .. } | StmtKind::Each { name, ty, .. } = &mut s.kind {
            self.local(k, name, ty);
        }
        inner_bodies(s, &mut |body| body.iter_mut().for_each(|s| self.stmt(k, s)));
        own_bodies(s, &mut |body| body.iter_mut().for_each(|s| self.stmt(k, s)));
    }

    /// Does with a set what is done with the value, if a set can.
    fn expr(&mut self, k: &MethodKey, e: &mut Expr) {
        if let Some(t) = self.f.exprs.get(e.id as usize).copied().flatten() {
            e.ty = self.ty(&e.ty, t);
        }
        match &mut e.kind {
            ExprKind::Lambda { params, .. } => {
                params.iter_mut().for_each(|x| self.local(k, &x.name, &mut x.ty));
            }
            ExprKind::Op(op, args) if matches!(args.first(), Some(Expr { ty: Type::Set(_), .. })) => {
                *op = match op.as_str() {
                    "list.push" => "set.add".into(),
                    "list.remove" => "set.remove".into(),
                    "list.first" => "set.first".into(),
                    "list.last" => "set.last".into(),
                    // What makes a list of a collection takes any.
                    "list.copy" | "list.frozen_copy" | "list.max" | "list.min" => return,
                    op => {
                        if op.starts_with("list.") || op.starts_with("deque.") {
                            let of = self.f.exprs.get(args[0].id as usize).copied().flatten();
                            let of = of.map(|t| self.f.root(t.node));
                            self.others.extend(of.filter(|n| self.sets.contains(n)));
                        }
                        return;
                    }
                };
            }
            _ => {}
        }
    }
}

/// Whether the operation goes over its operand at the place, and has done so when it is over.
fn goes_over(op: &str, i: usize) -> bool {
    match op {
        "stream" | "len" | "is_empty" | "has" | "for_each" | "text" | "list.copy" | "list.frozen_copy"
        | "set.copy_hash" | "set.copy_linked" | "set.copy_tree" | "set.frozen_copy" | "deque.copy"
        | "list.first" | "list.last" | "list.max" | "list.min" | "to_array" => i == 0,
        "add_all" | "remove_all" | "has_all" | "str.join" => i == 1,
        op => op.starts_with("out.print") || op.starts_with("err.print"),
    }
}
