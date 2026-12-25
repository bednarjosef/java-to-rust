//! The program's own interfaces that are only a kind of function: one method, objects that are all
//! written as functions, and nobody who keeps one or asks it for anything else. They become that kind
//! of function: `fn fold(all: &[i32], op: impl Fn(i32, i32) -> i32)`.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

/// The program with functions for the objects of such interfaces, if it has any.
pub fn opened(p: &Program) -> Option<Program> {
    let mut found: HashMap<&str, &Method> = p.classes.iter().filter_map(only_method).collect();
    if found.is_empty() {
        return None;
    }
    let mut look = Look { p, kinds: found.keys().copied().collect(), others: HashSet::new() };
    p.classes.iter().for_each(|c| look.class(c));
    found.retain(|name, _| !look.others.contains(*name));
    if found.is_empty() {
        return None;
    }
    let kinds: HashMap<String, Type> = p
        .classes
        .iter()
        .filter_map(|c| {
            let m = found.get(c.name.as_str())?;
            let params = m.params.iter().map(|q| q.ty.clone()).collect();
            let vars = Type::Tuple(c.params.iter().cloned().map(Type::Var).collect());
            Some((c.name.clone(), Type::Tuple(vec![vars, Type::Fn(params, Box::new(m.ret.clone()))])))
        })
        .collect();
    let mut p = p.clone();
    p.classes.iter_mut().for_each(|c| Change { kinds: &kinds }.class(c));
    Some(p)
}

/// The method of an interface that is all that its objects have.
fn only_method(c: &Class) -> Option<(&str, &Method)> {
    let plain = c.kind == ClassKind::Interface && c.supers.is_empty() && !c.absent;
    let mut own = c.methods.iter().filter(|m| m.kind != MethodKind::Static);
    let m = own.next().filter(|m| m.body.is_none() && m.tparams.is_empty())?;
    (plain && own.next().is_none()).then_some((c.name.as_str(), m))
}

/// Finds the interfaces whose objects are more than functions that are passed on and called.
struct Look<'a> {
    p: &'a Program,
    kinds: HashSet<&'a str>,
    others: HashSet<&'a str>,
}

impl<'a> Look<'a> {
    fn kind(&self, t: &Type) -> Option<&'a str> {
        let Type::Class(n, _) = t else { return None };
        self.kinds.get(n.as_str()).copied()
    }

    /// The type keeps an object of these interfaces, or stands for one.
    fn kept(&mut self, t: &Type) {
        self.others.extend(self.kind(t));
        self.within(t);
    }

    fn within(&mut self, t: &Type) {
        t.parts().iter().for_each(|t| self.kept(t));
    }

    fn class(&mut self, c: &'a Class) {
        c.supers.iter().for_each(|t| self.kept(t));
        for f in &c.fields {
            self.kept(&f.ty);
            f.init.iter().for_each(|e| self.expr(e));
        }
        for m in &c.methods {
            self.kept(&m.ret);
            m.params.iter().for_each(|q| self.within(&q.ty));
            m.body.iter().flatten().for_each(|s| self.stmt(s));
        }
        c.constants.iter().flat_map(|k| &k.args).for_each(|e| self.expr(e));
    }

    /// A value that something other than a call gets.
    fn expr(&mut self, e: &'a Expr) {
        self.others.extend(self.kind(&e.ty));
        self.parts(e);
    }

    /// A value for a place of the type.
    fn given(&mut self, e: &'a Expr, to: &Type) {
        match self.kind(to) {
            Some(kind) if self.kind(&e.ty) == Some(kind) => self.parts(e),
            to => {
                self.others.extend(to);
                self.expr(e);
            }
        }
    }

    fn args(&mut self, class: &str, method: &str, args: &'a [Expr]) {
        let m = self.method(class, method);
        for (i, a) in args.iter().enumerate() {
            match m.and_then(|m| m.params.get(i)) {
                Some(q) => self.given(a, &q.ty),
                None => self.expr(a),
            }
        }
    }

    fn method(&self, class: &str, method: &str) -> Option<&'a Method> {
        let c = self.p.classes.iter().find(|c| c.name == class)?;
        let own = c.methods.iter().find(|m| m.name == method);
        own.or_else(|| {
            c.supers.iter().find_map(|s| match s {
                Type::Class(n, _) => self.method(n, method),
                _ => None,
            })
        })
    }

    fn parts(&mut self, e: &'a Expr) {
        self.within(&e.ty);
        let ours = self.kind(&e.ty);
        match &e.kind {
            ExprKind::Local(_) => {}
            ExprKind::Lambda { params, body, .. } => {
                params.iter().for_each(|q| self.kept(&q.ty));
                body.iter().for_each(|s| self.stmt(s));
            }
            ExprKind::Cond { c, t, e: other } if ours.is_some() => {
                self.expr(c);
                self.given(t, &e.ty);
                self.given(other, &e.ty);
            }
            ExprKind::Cast(from) if ours.is_some() => self.given(from, &e.ty),
            ExprKind::Op(name, args) if name == "needed" && ours.is_some() => self.given(&args[0], &e.ty),
            ExprKind::Call { class, method, recv, args, direct, targs, on } => {
                targs.iter().for_each(|t| self.kept(t));
                on.iter().for_each(|t| self.within(t));
                self.others.extend(ours);
                match recv {
                    Some(r) if !direct && self.kind(&r.ty) == Some(class.as_str()) => self.parts(r),
                    Some(r) => self.expr(r),
                    None => {}
                }
                self.args(class, method, args);
            }
            ExprKind::New { ctor, args } => {
                self.others.extend(ours);
                match &e.ty {
                    Type::Class(c, _) => self.args(c, ctor, args),
                    _ => args.iter().for_each(|a| self.expr(a)),
                }
            }
            ExprKind::Is { e, class } => {
                self.kept(class);
                self.expr(e);
            }
            ExprKind::Match { subject, arms } => {
                self.others.extend(ours);
                self.expr(subject);
                for a in arms {
                    a.pats.iter().for_each(|q| self.pat(q));
                    a.guard.iter().for_each(|e| self.expr(e));
                    a.body.iter().for_each(|s| self.stmt(s));
                }
            }
            _ => {
                self.others.extend(ours);
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e));
                stmts.into_iter().for_each(|s| self.stmt(s));
            }
        }
    }

    fn pat(&mut self, q: &Pat) {
        match q {
            Pat::Type { class, .. } => self.kept(class),
            Pat::Record { class, subs, .. } => {
                self.kept(class);
                subs.iter().for_each(|q| self.pat(q));
            }
            Pat::Default | Pat::Null | Pat::Const(_) => {}
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { ty, init: Some(e), .. } => {
                self.within(ty);
                return self.given(e, ty);
            }
            StmtKind::Let { ty, .. } | StmtKind::Each { ty, .. } => self.kept(ty),
            StmtKind::Construct { on: Type::Class(c, args), ctor, args: given } => {
                args.iter().for_each(|t| self.kept(t));
                return self.args(c, ctor, given);
            }
            StmtKind::Try { resources, catches, .. } => {
                resources.iter().for_each(|r| self.kept(&r.ty));
                catches.iter().for_each(|c| self.kept(&c.ty));
            }
            _ => {}
        }
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(e));
        stmts.into_iter().for_each(|s| self.stmt(s));
    }
}

/// Writes a function for each object of the interfaces, and its type for theirs.
struct Change<'a> {
    /// The variables of each, and the type of function that it is.
    kinds: &'a HashMap<String, Type>,
}

impl Change<'_> {
    fn ty(&self, t: &mut Type) {
        *t = self.new(t);
    }

    fn new(&self, t: &Type) -> Type {
        let new = t.map(&mut |t| self.new(t));
        let Type::Class(n, args) = &new else { return new };
        let Some(Type::Tuple(kind)) = self.kinds.get(n) else { return new };
        let Type::Tuple(vars) = &kind[0] else { return new };
        held(&self.new(&kind[1]), vars, args)
    }

    fn class(&self, c: &mut Class) {
        c.fields.iter_mut().for_each(|f| {
            self.ty(&mut f.ty);
            f.init.iter_mut().for_each(|e| self.expr(e));
        });
        c.supers.iter_mut().for_each(|t| self.ty(t));
        for m in &mut c.methods {
            self.ty(&mut m.ret);
            m.params.iter_mut().for_each(|q| self.ty(&mut q.ty));
            m.body.iter_mut().flatten().for_each(|s| self.stmt(s));
        }
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| self.expr(e));
    }

    fn expr(&self, e: &mut Expr) {
        let ours = matches!(&e.ty, Type::Class(n, _) if self.kinds.contains_key(n));
        self.ty(&mut e.ty);
        children_mut(e, &mut |e| self.expr(e), &mut |b| b.iter_mut().for_each(|s| self.stmt(s)));
        match &mut e.kind {
            ExprKind::Lambda { params, method, .. } => {
                params.iter_mut().for_each(|q| self.ty(&mut q.ty));
                if ours {
                    *method = None;
                }
            }
            ExprKind::Is { class, .. } => self.ty(class),
            ExprKind::Match { arms, .. } => {
                arms.iter_mut().flat_map(|a| &mut a.pats).for_each(|q| self.pat(q));
            }
            ExprKind::Call { class, recv: Some(r), args, .. } if self.kinds.contains_key(class) => {
                let function = std::mem::replace(
                    &mut **r,
                    Expr { id: 0, ty: Type::Void, line: 0, kind: ExprKind::This },
                );
                let args = std::iter::once(function).chain(std::mem::take(args)).collect();
                e.kind = ExprKind::Op("call".into(), args);
            }
            ExprKind::Call { on, targs, .. } => {
                on.iter_mut().chain(targs).for_each(|t| self.ty(t));
            }
            _ => {}
        }
    }

    fn pat(&self, q: &mut Pat) {
        match q {
            Pat::Type { class, .. } => self.ty(class),
            Pat::Record { class, subs, .. } => {
                self.ty(class);
                subs.iter_mut().for_each(|q| self.pat(q));
            }
            Pat::Const(e) => self.expr(e),
            Pat::Default | Pat::Null => {}
        }
    }

    fn stmt(&self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { ty, .. } | StmtKind::Each { ty, .. } => self.ty(ty),
            StmtKind::Construct { on, .. } => self.ty(on),
            StmtKind::Try { resources, catches, .. } => {
                for r in resources {
                    self.ty(&mut r.ty);
                    self.expr(&mut r.close);
                }
                catches.iter_mut().for_each(|c| self.ty(&mut c.ty));
            }
            _ => {}
        }
        own_exprs(s, &mut |e| self.expr(e));
        own_bodies(s, &mut |b| b.iter_mut().for_each(|s| self.stmt(s)));
    }
}

/// The type with what its variables stand for; what is not said can be anything.
fn held(t: &Type, vars: &[Type], args: &[Type]) -> Type {
    match vars.iter().position(|v| v == t) {
        Some(i) => args.get(i).cloned().unwrap_or(Type::Any),
        None => t.map(&mut |t| held(t, vars, args)),
    }
}
