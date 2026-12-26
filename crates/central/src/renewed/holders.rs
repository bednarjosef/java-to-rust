//! Which classes' objects have one holder each, a field or a static, and what else has such an object
//! for a while. That can be a local, a method that is given it, or an object that is itself only there
//! for a while: `new Questions(unit).nearest()`.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::still::used;
use crate::there::targets;
use hashbrown::{HashMap, HashSet};
use std::rc::Rc;

/// A parameter, by the place where it is given; `THIS` for the object of the method.
type Place = (MethodKey, usize);

const THIS: usize = usize::MAX;

/// Something that has an object of a class from another holder for as long as it runs. The holder must
/// not get another object meanwhile.
pub enum Met<'a> {
    Method(MethodKey),
    Body(&'a [Stmt]),
    /// The parts of a call, which are worked out one after the other.
    Parts(Vec<&'a Expr>),
}

/// What else uses the objects of each class, for the classes whose objects each have one holder.
pub fn holders<'a>(p: &'a Closed, classes: &HashSet<&'a str>) -> HashMap<&'a str, Vec<Met<'a>>> {
    let mut passing = passing(p, classes);
    let mut classes = classes.clone();
    let mut taken: HashSet<Place> = HashSet::new();
    let fresh = makers(p, &classes);
    loop {
        let all: HashSet<&str> = classes.iter().chain(passing.keys()).copied().collect();
        let known = (taken.len(), all.len());
        let mut met: HashMap<&str, Vec<Met>> = classes.iter().map(|c| (*c, Vec::new())).collect();
        let mut bad: HashSet<&str> = HashSet::new();
        let mut now: HashSet<Place> = HashSet::new();
        let mut look = |method: Option<(&'a MethodKey, &'a Method)>, init: Option<(&'a Expr, How<'a>)>| {
            let mut w = Walk {
                p,
                classes: &all,
                passing: &passing,
                fresh: &fresh,
                taken: &taken,
                method,
                result: method.map(|(_, m)| &m.ret),
                locals: HashMap::new(),
                loops: Vec::new(),
                late: 0,
                at: 0,
                here: &[],
                bad: Vec::new(),
                met: Vec::new(),
            };
            if let Some((_, m)) = method {
                let body = m.body.as_deref().unwrap_or_default();
                for (i, q) in m.params.iter().enumerate() {
                    w.declare(&q.name, &q.ty, Some(i), true, body);
                }
                w.body(body);
            }
            init.iter().for_each(|(e, how)| w.expr(e, how.clone()));
            now.extend(w.done());
            bad.extend(w.bad);
            w.met.into_iter().for_each(|(c, m)| met.entry(c).or_default().push(m));
        };
        p.methods.iter().for_each(|m| look(Some(m), None));
        for e in p.statics.iter().filter_map(|s| s.init.as_ref()) {
            look(None, Some((e, How::Kept(&e.ty, None))));
        }
        for e in p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args) {
            look(None, Some((e, How::Lost)));
        }
        taken.extend(now);
        classes.retain(|c| !bad.contains(c));
        passing.retain(|c, _| !bad.contains(c));
        if (taken.len(), classes.len() + passing.len()) == known {
            return met;
        }
        // What had the objects of one that is not only there for a while is a holder.
        for of in passing.values_mut() {
            of.retain(|c| classes.contains(c));
        }
    }
}

/// The classes that have an object of the others, or of one of these, and that may only be there for a
/// while, with those of the others that they lead to.
fn passing<'a>(p: &'a Closed, classes: &HashSet<&'a str>) -> HashMap<&'a str, HashSet<&'a str>> {
    let mut out: HashMap<&str, HashSet<&str>> = HashMap::new();
    loop {
        let mut again = false;
        for (name, c) in &p.classes {
            if !matches!(c.kind, ClassKind::Class | ClassKind::Record)
                || classes.contains(name.as_str())
                || !p.created.contains(name)
                || !crate::dissolve::stands_alone(p, name)
            {
                continue;
            }
            let mut to: HashSet<&str> = HashSet::new();
            for f in c.fields.iter().filter(|f| !f.is_static) {
                let Type::Class(of, _) = &f.ty else { continue };
                to.extend(classes.get(of.as_str()));
                to.extend(out.get(of.as_str()).into_iter().flatten());
            }
            if to.is_empty() {
                continue;
            }
            let known = out.entry(name).or_default();
            let before = known.len();
            known.extend(to);
            again |= known.len() > before;
        }
        if !again {
            return out;
        }
    }
}

/// The methods that only give objects of the classes that they have made.
fn makers(p: &Closed, classes: &HashSet<&str>) -> HashSet<MethodKey> {
    let gives = |m: &Method| matches!(&m.ret, Type::Class(c, _) if classes.contains(c.as_str()));
    let own = p.methods.iter().filter(|(_, m)| m.kind != MethodKind::Ctor && m.body.is_some() && gives(m));
    let mut out: HashSet<MethodKey> = own.map(|(k, _)| k.clone()).collect();
    loop {
        let known = out.len();
        let mut wrong: Vec<MethodKey> = Vec::new();
        for k in &out {
            let mut fine = true;
            let mut see = |e: &Expr| fine &= is_fresh(p, &out, e);
            crate::copies::returned(&p.methods[k], &mut see);
            if !fine {
                wrong.push(k.clone());
            }
        }
        wrong.iter().for_each(|k| _ = out.remove(k));
        if out.len() == known {
            return out;
        }
    }
}

/// Whether nothing else has what the expression gives.
fn is_fresh(p: &Closed, makers: &HashSet<MethodKey>, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::New { .. } | ExprKind::Null => true,
        ExprKind::Cond { t, e, .. } => is_fresh(p, makers, t) && is_fresh(p, makers, e),
        ExprKind::Call { .. } => {
            let all = targets(p, e);
            !all.is_empty() && all.iter().all(|k| makers.contains(k))
        }
        _ => false,
    }
}

/// What is done with a value.
#[derive(Clone)]
enum How<'a> {
    /// It is only looked at where it is.
    Looked,
    /// Something of the type has it from then on, which is in an object of the class, if it is a field.
    Kept(&'a Type, Option<&'a str>),
    /// A local of the type has it.
    Named(&'a Type),
    Returned,
    /// A parameter of each of the methods gets it.
    To(Rc<Vec<MethodKey>>, usize),
    /// Nobody knows.
    Lost,
}

struct Local<'a> {
    param: Option<usize>,
    /// Whether nothing else had what it was given.
    fresh: bool,
    loops: Vec<u32>,
    late: u32,
    uses: u32,
    /// How often something else gets what it has.
    held: u32,
    /// The statements from where it is declared to the last that names it.
    body: &'a [Stmt],
}

struct Walk<'a, 'w> {
    p: &'a Closed,
    classes: &'w HashSet<&'a str>,
    passing: &'w HashMap<&'a str, HashSet<&'a str>>,
    fresh: &'w HashSet<MethodKey>,
    taken: &'w HashSet<Place>,
    method: Option<(&'a MethodKey, &'a Method)>,
    /// What the function gives that is being looked at.
    result: Option<&'a Type>,
    locals: HashMap<&'a str, (&'a str, Local<'a>)>,
    loops: Vec<u32>,
    /// The function around it, where something may run that later.
    late: u32,
    at: u32,
    /// The statement that it is in.
    here: &'a [Stmt],
    /// The classes whose objects can have several holders, or are not only there for a while.
    bad: Vec<&'a str>,
    met: Vec<(&'a str, Met<'a>)>,
}

impl<'a> Walk<'a, '_> {
    fn class(&self, t: &Type) -> Option<&'a str> {
        let Type::Class(c, _) = t else { return None };
        self.classes.get(c.as_str()).copied()
    }

    /// The classes whose objects something of the type has inside.
    fn within(&mut self, t: &Type) {
        if let Type::Fn(params, result) = t {
            for t in params {
                self.bad.extend(self.class(t));
                self.within(t);
            }
            // What a function gives is followed where it is called.
            self.within(result);
            return;
        }
        for t in t.parts() {
            self.bad.extend(self.class(&t));
            self.within(&t);
        }
    }

    fn declare(&mut self, name: &'a str, ty: &Type, param: Option<usize>, fresh: bool, body: &'a [Stmt]) {
        self.within(ty);
        let Some(class) = self.class(ty) else { return };
        let of = Local { param, fresh, loops: self.loops.clone(), late: self.late, uses: 0, held: 0, body };
        if self.locals.insert(name, (class, of)).is_some() {
            self.bad.push(class);
        }
        // As long as it is there, it has what it was made with.
        if param.is_none() {
            self.meet(class, body);
        }
    }

    /// Something that is only there for a while is there as long as `body` runs.
    fn meet(&mut self, class: &str, body: &'a [Stmt]) {
        let all = self.passing.get(class).into_iter().flatten();
        self.met.extend(all.map(|c| (*c, Met::Body(body))));
    }

    /// The parameters that something keeps, once all of the method has been seen.
    fn done(&mut self) -> Vec<Place> {
        let mut out = Vec::new();
        let locals = self.locals.values().filter(|(c, _)| !self.passing.contains_key(c));
        for (class, of) in locals {
            if of.held > 1 || of.held == 1 && !of.fresh {
                self.bad.push(class);
            }
            if of.held == 1
                && let (Some(i), Some((k, _))) = (of.param, self.method)
            {
                out.push((k.clone(), i));
            }
            if of.held == 1 && of.uses > 1 || !of.fresh {
                self.met.push((class, Met::Body(of.body)));
            }
        }
        out
    }

    /// An object of one of the classes is there, and something is done with it.
    fn seen(&mut self, class: &'a str, e: &'a Expr, how: &How<'a>) {
        let passes = self.passing.contains_key(class);
        // Whether something is given it that keeps it.
        let kept = match how {
            How::Looked | How::Named(_) | How::Returned => false,
            How::Kept(_, Some(by)) if self.passing.contains_key(by) => false,
            How::Kept(..) => true,
            How::To(to, i) => to.iter().any(|k| self.taken.contains(&(k.clone(), *i))),
            How::Lost => {
                self.bad.push(class);
                return;
            }
        };
        let same = |t: &Type| *t == e.ty;
        let right = match how {
            How::Kept(t, _) | How::Named(t) => same(t),
            How::Returned => self.result.is_some_and(same),
            How::To(_, i) if *i == THIS => true,
            How::Looked | How::Lost => true,
            How::To(to, i) => {
                let of = |k: &MethodKey| self.p.methods.get(k).and_then(|m| m.params.get(*i));
                !to.is_empty() && to.iter().all(|k| of(k).is_some_and(|q| same(&q.ty)))
            }
        };
        if !right || kept && passes {
            self.bad.push(class);
            return;
        }
        match &e.kind {
            ExprKind::Local(n) => {
                let Some((_, of)) = self.locals.get_mut(n.as_str()) else {
                    self.bad.push(class);
                    return;
                };
                of.uses += 1;
                of.held += u32::from(kept);
                if of.late != self.late || kept && of.loops != self.loops {
                    self.bad.push(class);
                }
            }
            ExprKind::This if self.late != 0 || kept => self.bad.push(class),
            // What its parts give is seen there.
            ExprKind::Cond { .. } | ExprKind::Match { .. } | ExprKind::Cast(_) | ExprKind::Assign { .. } => {}
            _ if passes => self.meet(class, self.here),
            _ if kept && !is_fresh(self.p, self.fresh, e) => self.bad.push(class),
            _ => {}
        }
        if passes || is_fresh(self.p, self.fresh, e) {
            return;
        }
        match how {
            How::To(to, _) => self.met.extend(to.iter().map(|k| (class, Met::Method(k.clone())))),
            How::Named(_) if matches!(e.kind, ExprKind::This) => {
                self.met.extend(self.method.map(|(k, _)| (class, Met::Method(k.clone()))));
            }
            _ => {}
        }
    }

    fn expr(&mut self, e: &'a Expr, how: How<'a>) {
        self.within(&e.ty);
        if let Some(class) = self.class(&e.ty) {
            self.seen(class, e, &how);
        }
        match &e.kind {
            ExprKind::Assign { target, value } => {
                match &target.kind {
                    ExprKind::Local(n) => {
                        let fresh = is_fresh(self.p, self.fresh, value);
                        if let Some((class, of)) = self.locals.get_mut(n.as_str()) {
                            of.fresh &= fresh && of.late == self.late;
                            // Something else has been given what it had before.
                            if of.held > 0 || of.loops != self.loops {
                                self.bad.push(class);
                            }
                        }
                        self.expr(value, How::Named(&target.ty));
                    }
                    ExprKind::Field { class, .. } => {
                        self.expr(target, How::Looked);
                        self.expr(value, How::Kept(&target.ty, Some(class)));
                    }
                    _ => {
                        self.expr(target, How::Looked);
                        self.expr(value, How::Kept(&target.ty, None));
                    }
                }
                if !matches!(how, How::Looked) {
                    self.bad.extend(self.class(&e.ty));
                }
            }
            ExprKind::Cond { c, t, e } => {
                self.expr(c, How::Looked);
                self.expr(t, how.clone());
                self.expr(e, how);
            }
            ExprKind::Cast(of) if of.ty == e.ty => self.expr(of, how),
            ExprKind::Cast(of) => {
                // Under another name nobody can follow it.
                self.bad.extend(self.class(&e.ty));
                self.expr(of, How::Lost);
            }
            ExprKind::Binary { op, l, r } => {
                let null = |e: &Expr| matches!(e.kind, ExprKind::Null);
                let compared = matches!(op, BinOp::Eq | BinOp::Ne) && !null(l) && !null(r);
                let how = if compared { How::Lost } else { How::Looked };
                self.expr(l, how.clone());
                self.expr(r, how);
            }
            ExprKind::Call { recv, args, .. } => {
                let recv = recv.as_deref().map(|r| (THIS, r));
                self.call(e, recv.into_iter().chain(args.iter().enumerate()).collect());
            }
            ExprKind::New { args, .. } => self.call(e, args.iter().enumerate().collect()),
            ExprKind::Lambda { .. } => self.function(e, true),
            ExprKind::Match { subject, arms } => {
                self.expr(subject, How::Looked);
                self.bad.extend(self.class(&e.ty));
                for arm in arms {
                    arm.guard.iter().for_each(|g| self.expr(g, How::Looked));
                    self.body(&arm.body);
                }
            }
            ExprKind::Op(name, args) => self.op(e, name, args, how),
            ExprKind::Items(all) | ExprKind::NewArray(all) => {
                all.iter().for_each(|a| self.expr(a, How::Lost))
            }
            _ => children(e, &mut |e| self.expr(e, How::Looked), &mut |_| {}),
        }
    }

    fn op(&mut self, e: &'a Expr, name: &str, args: &'a [Expr], how: How<'a>) {
        let looks = matches!(e.ty, Type::Void | Type::Str) || e.ty.is_prim();
        let plain = |a: &Expr| self.class(&a.ty).is_some() || a.ty.is_prim() || a.ty == Type::Str;
        let looks = looks && name != "identity" && args.iter().all(plain);
        // A walk that something else goes on with runs its functions later.
        let lazy = matches!(e.ty, Type::Iter(_) | Type::Stream(_)) && !matches!(how, How::Looked);
        let once = ["list.", "array.", "map.", "set.", "stream.", "deque.", "opt."];
        let once = !lazy && once.iter().any(|of| name.starts_with(of));
        for (i, a) in args.iter().enumerate() {
            match &a.kind {
                ExprKind::Lambda { .. } if i > 0 => self.function(a, !once),
                _ if i == 0 && name == "non_null" && a.ty == e.ty => self.expr(a, how.clone()),
                _ => self.expr(a, if looks { How::Looked } else { How::Lost }),
            }
        }
    }

    /// Looks at a function, and whether it can run once what is around it is over.
    fn function(&mut self, e: &'a Expr, later: bool) {
        let ExprKind::Lambda { params, body, .. } = &e.kind else { return };
        let around = (self.late, self.result);
        self.at += 1;
        if later {
            self.late = self.at;
        }
        self.loops.push(self.at);
        self.result = if let Type::Fn(_, result) = &e.ty { Some(&**result) } else { None };
        for q in params {
            self.bad.extend(self.class(&q.ty));
            self.within(&q.ty);
        }
        self.body(body);
        self.loops.pop();
        (self.late, self.result) = around;
    }

    fn call(&mut self, e: &'a Expr, parts: Vec<(usize, &'a Expr)>) {
        let to = Rc::new(targets(self.p, e));
        parts.iter().for_each(|(i, a)| self.expr(a, How::To(to.clone(), *i)));
        let old = |a: &Expr| self.class(&a.ty).filter(|_| !is_fresh(self.p, self.fresh, a));
        let classes: Vec<&str> = parts.iter().filter_map(|(_, a)| old(a)).collect();
        for class in classes.into_iter().filter(|c| !self.passing.contains_key(c)) {
            self.met.push((class, Met::Parts(parts.iter().map(|(_, a)| *a).collect())));
        }
    }

    fn body(&mut self, body: &'a [Stmt]) {
        let around = self.here;
        for (i, s) in body.iter().enumerate() {
            self.here = std::slice::from_ref(s);
            if let StmtKind::Let { name, ty, init } = &s.kind {
                let fresh = init.as_ref().is_none_or(|e| is_fresh(self.p, self.fresh, e));
                let rest = used(&body[i + 1..], name).len();
                self.declare(name, ty, None, fresh, &body[i + 1..][..rest]);
                init.iter().for_each(|e| self.expr(e, How::Named(ty)));
            } else {
                self.stmt(s);
            }
        }
        self.here = around;
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Return(Some(e)) => self.expr(e, How::Returned),
            StmtKind::Yield(e) | StmtKind::Throw(e) => self.expr(e, How::Lost),
            StmtKind::Expr(e) => self.expr(e, How::Looked),
            StmtKind::If { c, t, e } => {
                self.expr(c, How::Looked);
                self.body(t);
                self.body(e);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                self.at += 1;
                self.loops.push(self.at);
                cond.iter().for_each(|e| self.expr(e, How::Looked));
                self.body(body);
                self.body(update);
                self.loops.pop();
            }
            StmtKind::Each { name, ty, over, body, .. } => {
                self.expr(over, How::Looked);
                self.at += 1;
                self.loops.push(self.at);
                self.declare(name, ty, None, false, body);
                self.body(body);
                self.loops.pop();
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.body(body),
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    self.expr(&r.init, How::Looked);
                    self.expr(&r.close, How::Looked);
                }
                self.body(body);
                catches.iter().for_each(|c| self.body(&c.body));
                self.body(last);
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                let to = Rc::new(vec![(c.clone(), ctor.clone())]);
                args.iter().enumerate().for_each(|(i, a)| self.expr(a, How::To(to.clone(), i)));
            }
            _ => stmt_parts(s, &mut |q| match q {
                Part::Expr(e) => self.expr(e, How::Lost),
                Part::Stmt(s) => self.stmt(s),
            }),
        }
    }
}
