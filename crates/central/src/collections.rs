//! Places whose type says no more than that they hold a collection: `Iterable<String> names()`.
//! Where all that goes into them are sets, they hold a set. Where one gets a list here and a set
//! there, and all that the program does is go over what it got, each time gets a list.

use crate::infer::{Facts, Ty};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use crate::touches::Touches;
use hashbrown::{HashMap, HashSet};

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
    let sets: HashSet<u32> = both.difference(&lists).copied().collect();
    let mut out = p.clone();
    if !sets.is_empty() {
        Sets { f, sets }.program(&mut out)?;
    }
    if !lists.is_empty() {
        copied(p, f, &mut out);
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// Whether the value is one that something else had before, and not one that is made here.
fn hands_on(e: &Expr) -> bool {
    match &e.kind {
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
    sets: HashSet<u32>,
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

    fn program(&self, out: &mut Closed) -> Option<()> {
        for (class, c) in &mut out.classes {
            for field in &mut c.fields {
                if let Some(t) = self.f.fields.get(&(class.clone(), field.name.clone())) {
                    field.ty = self.ty(&field.ty, *t);
                }
            }
        }
        let mut known = true;
        let nowhere = MethodKey::default();
        for s in &mut out.statics {
            s.ty = self.ty(&s.ty, self.f.statics[&(s.class.clone(), s.name.clone())]);
            s.init.iter_mut().for_each(|e| known &= self.expr(&nowhere, e));
        }
        for constant in out.classes.values_mut().flat_map(|c| &mut c.constants) {
            constant.args.iter_mut().for_each(|e| known &= self.expr(&nowhere, e));
        }
        for (k, m) in &mut out.methods {
            m.params.iter_mut().for_each(|x| self.local(k, &x.name, &mut x.ty));
            m.ret = self.ty(&m.ret, self.f.returns[k]);
            for s in m.body.iter_mut().flatten() {
                self.stmt(k, s);
                rewrite_stmt(s, &mut |e| known &= self.expr(k, e));
            }
        }
        known.then_some(())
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

    /// Whether what is done with the value can be done with a set.
    fn expr(&self, k: &MethodKey, e: &mut Expr) -> bool {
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
                    "list.copy" | "list.frozen_copy" | "list.max" | "list.min" => return true,
                    op => return !op.starts_with("list.") && !op.starts_with("deque."),
                };
            }
            _ => {}
        }
        true
    }
}

/// What the operation does with its operands is over when it is, and changes none of them.
fn only_goes_over(op: &str, i: usize) -> bool {
    match op {
        "stream" | "len" | "is_empty" | "for_each" | "text" | "list.copy" | "list.frozen_copy"
        | "set.copy_hash" | "set.copy_linked" | "set.copy_tree" | "set.frozen_copy" | "deque.copy"
        | "list.max" | "list.min" | "to_array" => i == 0,
        "add_all" | "remove_all" | "str.join" => i == 1,
        op => op.starts_with("out.print") || op.starts_with("err.print"),
    }
}

fn arguments(e: &Expr) -> &[Expr] {
    match &e.kind {
        ExprKind::Call { args, .. } | ExprKind::New { args, .. } => args,
        _ => &[],
    }
}

struct Walks<'a> {
    p: &'a Closed,
    touches: Touches,
    /// The parameters that the methods go over and do nothing else with.
    params: HashSet<(MethodKey, usize)>,
}

/// Gives each place that gets sets here and lists there a list of its own.
fn copied(p: &Closed, f: &Facts, out: &mut Closed) {
    let mut w = Walks { p, touches: Touches::find(p), params: HashSet::new() };
    w.find_params();
    // Which of its arguments each call gives as lists, and which methods give lists.
    let mut given: HashMap<ExprId, Vec<usize>> = HashMap::new();
    let mut seen_through = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| {
        let to = targets(p, e);
        for (i, a) in arguments(e).iter().enumerate() {
            let list =
                |k: &MethodKey| matches!(p.methods[k].params.get(i), Some(Param { ty: Type::List(_), .. }));
            if to.is_empty() || !to.iter().all(list) || !has_set(a) || missing(f, a) {
                continue;
            }
            if to.iter().all(|k| w.params.contains(&(k.clone(), i)) && w.same_till_read(k, i, a)) {
                given.entry(e.id).or_default().push(i);
            }
        }
    });
    let mut read: HashSet<ExprId> = HashSet::new();
    for m in p.methods.values() {
        w.read_at_once(m.body.as_deref().unwrap_or_default(), &mut read);
    }
    crate::dissolve::each_expr(p, &mut |e| {
        if !read.contains(&e.id) {
            seen_through.extend(targets(p, e));
        }
    });
    let gives: HashSet<&MethodKey> = p
        .methods
        .iter()
        .filter(|(k, m)| {
            let mut sets = false;
            let mut all = true;
            returned(m, &mut |e| {
                sets |= has_set(e);
                all &= !has_set(e) || !missing(f, e);
            });
            matches!(m.ret, Type::List(_)) && sets && all && !seen_through.contains(*k)
        })
        .map(|(k, _)| k)
        .collect();
    let mut wrap = |e: &mut Expr| {
        if let Some(at) = given.get(&e.id)
            && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut e.kind
        {
            at.iter().for_each(|i| as_list(&mut args[*i]));
        }
    };
    for (k, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut wrap);
        if gives.contains(k) {
            body.iter_mut().for_each(lists_returned);
        }
    }
}

/// Whether the value is a set, or one of the values that it is between is.
fn has_set(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cond { t, e, .. } => has_set(t) || has_set(e),
        _ => matches!(e.ty, Type::Set(_)),
    }
}

fn missing(f: &Facts, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cond { t, e, .. } => missing(f, t) || missing(f, e),
        _ => f.exprs.get(e.id as usize).copied().flatten().is_none_or(|t| f.null(t)),
    }
}

fn as_list(e: &mut Expr) {
    if let ExprKind::Cond { t, e: other, .. } = &mut e.kind {
        as_list(t);
        as_list(other);
        return;
    }
    if let Type::Set(of) = &e.ty {
        let (ty, line) = (Type::List(of.clone()), e.line);
        let set = std::mem::replace(e, Expr { id: 0, ty, line, kind: ExprKind::Null });
        e.kind = ExprKind::Op("list.copy".into(), vec![set]);
    }
}

/// What the method gives, but for what functions in it give.
pub fn returned(m: &Method, f: &mut dyn FnMut(&Expr)) {
    fn stmt(s: &Stmt, f: &mut dyn FnMut(&Expr)) {
        if let StmtKind::Return(Some(e)) = &s.kind {
            f(e);
        }
        let mut inner = Vec::new();
        stmt_children(s, &mut |_| {}, &mut |s| inner.push(s));
        inner.into_iter().for_each(|s| stmt(s, f));
    }
    m.body.iter().flatten().for_each(|s| stmt(s, f));
}

/// Every list that the method gives is one of its own, as those of its sets are.
fn lists_returned(s: &mut Stmt) {
    if let StmtKind::Return(Some(e)) = &mut s.kind {
        as_list(e);
        if matches!(e.kind, ExprKind::Field { .. } | ExprKind::Static { .. }) {
            let (ty, line) = (e.ty.clone(), e.line);
            let list = std::mem::replace(e, Expr { id: 0, ty, line, kind: ExprKind::Null });
            e.kind = ExprKind::Op("list.copy".into(), vec![list]);
        }
    }
    own_bodies(s, &mut |body| body.iter_mut().for_each(lists_returned));
}

impl Walks<'_> {
    /// The parameters that nothing is done with but to go over them, there or in what is called.
    fn find_params(&mut self) {
        for (k, m) in self.p.methods.iter().filter(|(_, m)| m.body.is_some()) {
            let lists = m.params.iter().enumerate().filter(|(_, x)| matches!(x.ty, Type::List(_)));
            self.params.extend(lists.map(|(i, _)| (k.clone(), i)));
        }
        loop {
            let bad: Vec<(MethodKey, usize)> = self
                .params
                .iter()
                .filter(|(k, i)| {
                    let m = &self.p.methods[k];
                    let lazy = matches!(m.ret, Type::Stream(_) | Type::Iter(_));
                    lazy || !self.only_walked(m.body.as_deref().unwrap_or_default(), &m.params[*i].name)
                })
                .cloned()
                .collect();
            if bad.is_empty() {
                return;
            }
            bad.iter().for_each(|b| _ = self.params.remove(b));
        }
    }

    /// Whether the call, or the operation, goes over its operand `i` and nothing else.
    fn walks(&self, e: &Expr, i: usize) -> bool {
        if let ExprKind::Op(op, _) = &e.kind {
            return only_goes_over(op, i);
        }
        let to = targets(self.p, e);
        !to.is_empty() && to.iter().all(|k| self.params.contains(&(k.clone(), i)))
    }

    /// The operands that `e` goes over.
    fn walked<'b>(&self, e: &'b Expr) -> Vec<&'b Expr> {
        let of = match &e.kind {
            ExprKind::Op(_, args) => args,
            _ => arguments(e),
        };
        of.iter().enumerate().filter(|(i, _)| self.walks(e, *i)).map(|(_, a)| a).collect()
    }

    fn only_walked(&self, body: &[Stmt], name: &str) -> bool {
        let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
        let (mut all, mut walked, mut kept) = (0, 0, false);
        let read = std::cell::Cell::new(0);
        walk(
            body,
            &mut |e| {
                all += usize::from(is(e));
                read.set(read.get() + self.walked(e).into_iter().filter(|a| is(a)).count());
                if let ExprKind::Lambda { body, .. } = &e.kind {
                    kept |= crate::still::mentions(body, name);
                }
            },
            &mut |s| walked += usize::from(matches!(&s.kind, StmtKind::Each { over, .. } if is(over))),
        );
        all == walked + read.get() && !kept
    }

    /// Whether what the method goes over is what it was when the method was called.
    fn same_till_read(&self, k: &MethodKey, i: usize, given: &Expr) -> bool {
        let m = &self.p.methods[k];
        let body = m.body.as_deref().unwrap_or_default();
        let name = &m.params[i].name;
        let mentions = |s: &Stmt| crate::still::mentions(std::slice::from_ref(s), name);
        // From where it is read for the only time, what changes the collection ends the program.
        let once = body.iter().filter(|s| mentions(s)).count() == 1;
        let first = body.iter().position(mentions).unwrap_or(0);
        let simple = |s: &Stmt| match &s.kind {
            StmtKind::Each { over, body, .. } => {
                matches!(over.kind, ExprKind::Local(_)) && !crate::still::mentions(body, name)
            }
            StmtKind::Let { .. } | StmtKind::Expr(_) | StmtKind::Return(_) => true,
            _ => false,
        };
        let before = if once && body.get(first).is_some_and(simple) { &body[..first] } else { body };
        let mut local = false;
        walk_expr(
            given,
            &mut |e| local |= matches!(e.kind, ExprKind::Local(_)) && !e.ty.is_prim(),
            &mut |_| {},
        );
        let looks = Expr {
            id: 0,
            ty: Type::I32,
            line: given.line,
            kind: ExprKind::Op("len".into(), vec![given.clone()]),
        };
        if local {
            !self.touches.changes_elements(self.p, before)
        } else {
            !self.touches.changes(self.p, before, &looks)
        }
    }

    /// The calls whose value is gone over right where it is given.
    fn read_at_once(&self, body: &[Stmt], out: &mut HashSet<ExprId>) {
        let read = std::cell::RefCell::new(out);
        walk(body, &mut |e| read.borrow_mut().extend(self.walked(e).into_iter().map(|a| a.id)), &mut |s| {
            if let StmtKind::Each { over, .. } = &s.kind {
                read.borrow_mut().insert(over.id);
            }
        });
    }
}
