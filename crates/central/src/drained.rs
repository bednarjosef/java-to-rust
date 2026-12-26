//! A stream that goes elsewhere than into the next step of its chain is a list of what it gives: one
//! that a method or a function gives, that a variable keeps while other steps are added to it, or that
//! is handed to a method. Whoever takes it streams the list. One without an end, or whose steps can
//! be seen to run, is given as what it is by a method that only makes it, and has to stay where it is
//! everywhere else.

use crate::ir::*;
use crate::left;
use crate::specialize::{Closed, MethodKey};
use crate::touches::Touches;
use hashbrown::HashSet;
use std::collections::BTreeSet;

/// Makes the streams that are kept lists.
pub fn improve(p: &mut Closed) {
    let mut drain = Drain { next: p.exprs, goes_on: goes_on(p), late: late(p) };
    for (k, m) in p.methods.iter_mut() {
        let goes_on = drain.goes_on.contains(k);
        match &mut m.ret {
            Type::Stream(of) if goes_on => plain(of),
            ret => plain(ret),
        }
        m.params.iter_mut().for_each(|p| plain(&mut p.ty));
        m.body.iter_mut().for_each(|body| drain.stmts(body, goes_on));
    }
    for c in p.classes.values_mut() {
        c.fields.iter_mut().for_each(|f| plain(&mut f.ty));
    }
    for s in &mut p.statics {
        plain(&mut s.ty);
        s.init.iter_mut().for_each(|e| drain.expr(e, false));
    }
    p.exprs = drain.next;
}

/// The type with a list for each stream in it.
fn plain(t: &mut Type) {
    fn go(t: &Type) -> Type {
        match t.map(&mut go) {
            Type::Stream(of) => Type::List(of),
            t => t,
        }
    }
    *t = go(t);
}

/// The methods that make a stream which has to stay one, and do nothing else: each has a type of its
/// own for it, so there is one place where it is made, and one such method for a call.
pub fn goes_on(p: &Closed) -> BTreeSet<MethodKey> {
    let mut out: BTreeSet<MethodKey> = BTreeSet::new();
    loop {
        let more = p.methods.iter().filter(|(k, m)| {
            let straight = |s: &Stmt| matches!(s.kind, StmtKind::Let { .. });
            let Some([before @ .., Stmt { kind: StmtKind::Return(Some(e)), .. }]) = m.body.as_deref() else {
                return false;
            };
            let alone = m.kind == MethodKind::Static
                || p.targets(&k.0, &k.1).iter().all(|(_, owner)| *owner == k.0)
                    && !p.supers(&k.0).any(|s| p.declares(s, &k.1));
            matches!(m.ret, Type::Stream(_))
                && !out.contains(*k)
                && alone
                && before.iter().all(straight)
                && stays_with(e, &out)
        });
        let more: Vec<MethodKey> = more.map(|(k, _)| k.clone()).collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

struct Drain {
    next: ExprId,
    goes_on: BTreeSet<MethodKey>,
    late: HashSet<ExprId>,
}

/// The streams in variables that do not give what they would if they ran where they are made: what they
/// ask for changes before their last use, or they do something while others do, too.
fn late(p: &Closed) -> HashSet<ExprId> {
    let kept = |s: &Stmt| matches!(&s.kind, StmtKind::Let { ty: Type::Stream(_), init: Some(_), .. });
    let mut some = Vec::new();
    for m in p.methods.values().filter_map(|m| m.body.as_deref()) {
        let mut found = false;
        walk(m, &mut |_| {}, &mut |s| found |= kept(s));
        some.extend(found.then_some(m));
    }
    let mut out = HashSet::new();
    if some.is_empty() {
        return out;
    }
    let touches = Touches::find(p);
    let acts = |body: &[Stmt]| touches.alters(p, body) || touches.tells(p, body);
    for body in some {
        crate::dissolve::each_list(&mut body.to_vec(), &mut |list| {
            for (i, s) in list.iter().enumerate() {
                let StmtKind::Let { name, ty: Type::Stream(_), init: Some(init) } = &s.kind else { continue };
                let uses = |s: &Stmt| crate::still::mentions(std::slice::from_ref(s), name);
                let Some(last) = list.iter().rposition(uses).filter(|last| *last > i) else { continue };
                let between = &list[i + 1..last];
                let shows = touches.changes(p, between, init)
                    || acts(between) && acts(&[Stmt { line: s.line, kind: StmtKind::Expr(init.clone()) }]);
                if shows {
                    out.insert(init.id);
                }
            }
        });
    }
    out
}

/// Whether the operation takes the elements of its first operand one after the other.
fn streams(op: &str) -> bool {
    op.starts_with("stream.")
}

/// Whether there is no last element, or a step of the chain does something that can be seen.
pub fn stays(e: &Expr) -> bool {
    stays_with(e, &BTreeSet::new())
}

/// `known`: the methods that give a stream of that kind.
fn stays_with(e: &Expr, known: &BTreeSet<MethodKey>) -> bool {
    if let ExprKind::Call { class, method, .. } = &e.kind {
        return !known.is_empty() && known.contains(&(class.clone(), method.clone()));
    }
    let ExprKind::Op(op, args) = &e.kind else { return false };
    let mut seen = false;
    for a in args.iter().filter(|a| matches!(a.kind, ExprKind::Lambda { .. })) {
        let shows = |op: &str| ["out.", "err.", "input."].iter().any(|k| op.starts_with(k));
        walk_expr(
            a,
            &mut |e| match &e.kind {
                ExprKind::Op(op, _) => seen |= shows(op),
                ExprKind::Assign { .. } | ExprKind::Update { .. } => seen = true,
                _ => {}
            },
            &mut |_| {},
        );
    }
    seen || match op.as_str() {
        "stream.generate" | "stream.iterate" | "stream.until_none" => true,
        "stream.limit" | "stream.take_while" => match &args[0].kind {
            ExprKind::Op(op, _) if matches!(op.as_str(), "stream.generate" | "stream.iterate") => false,
            _ => stays_with(&args[0], known),
        },
        _ => streams(op) && args.iter().any(|a| stays_with(a, known)),
    }
}

impl Drain {
    fn wrap(&mut self, e: &mut Expr, op: &str, ty: Type) {
        self.next += 1;
        let line = e.line;
        let inner = std::mem::replace(e, Expr { id: self.next, ty, line, kind: ExprKind::Null });
        e.kind = ExprKind::Op(op.into(), vec![inner]);
    }

    fn stmts(&mut self, body: &mut [Stmt], stream: bool) {
        body.iter_mut().for_each(|s| self.stmt(s, stream));
    }

    /// `stream`: what the function gives goes on as a stream.
    fn stmt(&mut self, s: &mut Stmt, stream: bool) {
        match &mut s.kind {
            StmtKind::Let { ty, init, .. } => {
                plain(ty);
                init.iter_mut().for_each(|e| self.expr(e, false));
            }
            StmtKind::Return(Some(e)) => self.expr(e, stream),
            StmtKind::Expr(e) if matches!(e.ty, Type::Stream(_)) => self.expr(e, true),
            StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => self.expr(e, false),
            StmtKind::If { c, t, e } => {
                self.expr(c, false);
                self.stmts(t, stream);
                self.stmts(e, stream);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                cond.iter_mut().for_each(|e| self.expr(e, false));
                self.stmts(body, stream);
                self.stmts(update, stream);
            }
            StmtKind::Each { ty, over, body, .. } => {
                plain(ty);
                self.expr(over, false);
                self.stmts(body, stream);
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.stmts(body, stream),
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    plain(&mut r.ty);
                    self.expr(&mut r.init, false);
                    self.expr(&mut r.close, false);
                }
                self.stmts(body, stream);
                catches.iter_mut().for_each(|c| self.stmts(&mut c.body, stream));
                self.stmts(last, stream);
            }
            StmtKind::Construct { args, .. } => args.iter_mut().for_each(|e| self.expr(e, false)),
            _ => {}
        }
    }

    /// `wanted`: the place that the value goes to takes a stream.
    fn expr(&mut self, e: &mut Expr, wanted: bool) {
        let Type::Stream(of) = &e.ty else {
            self.within(e);
            plain(&mut e.ty);
            return;
        };
        let mut of = (**of).clone();
        plain(&mut of);
        match &e.kind {
            ExprKind::Call { class, method, .. }
                if self.goes_on.contains(&(class.clone(), method.clone())) =>
            {
                self.within(e);
                e.ty = Type::Stream(Box::new(of.clone()));
                if !wanted {
                    self.refuse(e, of);
                }
            }
            ExprKind::Op(op, _)
                if !matches!(op.as_str(), "call" | "same_value" | "todo")
                    && (op == "opt.stream" || !op.starts_with("opt.")) =>
            {
                let stays = !wanted && (stays_with(e, &self.goes_on) || self.late.contains(&e.id));
                self.within(e);
                e.ty = Type::Stream(Box::new(of.clone()));
                if wanted {
                    return;
                }
                if stays {
                    self.refuse(e, of);
                } else if let ExprKind::Op(op, args) = &mut e.kind
                    && op == "stream"
                    && args[0].ty == Type::List(Box::new(of.clone()))
                {
                    *op = "list.copy".into();
                    e.ty = args[0].ty.clone();
                } else {
                    self.wrap(e, "stream.to_frozen_list", Type::List(Box::new(of)));
                }
            }
            _ => {
                self.within(e);
                e.ty = Type::List(Box::new(of.clone()));
                if wanted && !left::is_open(e) {
                    self.wrap(e, "stream", Type::Stream(Box::new(of)));
                }
            }
        }
    }

    fn refuse(&mut self, e: &mut Expr, of: Type) {
        let what = "a stream without an end, or whose steps show when they run, that is kept in a variable";
        self.next += 1;
        let text = Expr { id: self.next, ty: Type::Str, line: e.line, kind: ExprKind::Str(what.into()) };
        *e = Expr { ty: Type::List(Box::new(of)), kind: ExprKind::Op("todo".into(), vec![text]), ..*e };
    }

    /// `f`, which gives lists, as the function that streams what it gives: `x -> f(x).stream()`.
    fn each(&mut self, f: &mut Expr) {
        let Type::Fn(given, made) = f.ty.clone() else { return };
        let (Type::List(of), [of_param]) = (&*made, &given[..]) else { return };
        let mut new = |ty: Type, kind: ExprKind| {
            self.next += 1;
            Expr { id: self.next, ty, line: f.line, kind }
        };
        let name = "each".to_string();
        let it = new(of_param.clone(), ExprKind::Local(name.clone()));
        let call = new((*made).clone(), ExprKind::Op("call".into(), vec![f.clone(), it]));
        let all = new(Type::Stream(of.clone()), ExprKind::Op("stream".into(), vec![call]));
        let body = vec![Stmt { line: f.line, kind: StmtKind::Return(Some(all)) }];
        let params = vec![Param { name, ty: of_param.clone() }];
        *f = new(f.ty.clone(), ExprKind::Lambda { params, body, method: None });
    }

    fn within(&mut self, e: &mut Expr) {
        if let ExprKind::Lambda { params, .. } = &mut e.kind {
            params.iter_mut().for_each(|p| plain(&mut p.ty));
        }
        match &mut e.kind {
            ExprKind::Op(op, args) if streams(op) => {
                let flat = op == "stream.flat_map";
                for (i, a) in args.iter_mut().enumerate() {
                    match &mut a.kind {
                        ExprKind::Lambda { params, body, method: None } if flat && i == 1 => {
                            params.iter_mut().for_each(|p| plain(&mut p.ty));
                            self.stmts(body, true);
                        }
                        _ if flat && i == 1 => {
                            self.expr(a, false);
                            self.each(a);
                        }
                        _ => self.expr(a, true),
                    }
                }
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject, false);
                for arm in arms {
                    arm.guard.iter_mut().for_each(|e| self.expr(e, false));
                    self.stmts(&mut arm.body, false);
                }
            }
            ExprKind::Is { class, .. } => plain(class),
            _ => {}
        }
        if !matches!(&e.kind, ExprKind::Op(op, _) if streams(op)) && !matches!(e.kind, ExprKind::Match { .. })
        {
            let this = std::cell::RefCell::new(self);
            children_mut(e, &mut |e| this.borrow_mut().expr(e, false), &mut |body| {
                this.borrow_mut().stmts(body, false)
            });
        }
    }
}
