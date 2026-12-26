//! What an object holds goes on to the next one when nobody uses the first any more:
//!
//! ```text
//! Route build() { check(); return new Route(path, stops); }
//! ..
//! Route route = builder.build();       // and the builder is not used again
//! ```
//!
//! In a language where every object is a reference, both the builder and the route have the list from
//! then on. But nobody can ask the builder for it: the list has moved, and is a field of either like any
//! other. This finds the classes whose objects have one holder at a time, the calls after which such an
//! object is not used again, and the lists that it hands on there.

use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use crate::touches::fresh;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;
use std::rc::Rc;

/// What an object hands on that nobody uses any more.
pub const MOVED: &str = "value.moved";

/// The object that a method runs on, among its parameters.
const THIS: usize = usize::MAX;

/// A parameter of a method, by its number.
type Place = (MethodKey, usize);
/// A field, by its class and its name.
type Of<'a> = (&'a str, &'a str);

/// The program with what such objects hand on marked as that, or `None` if there is none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let classes = candidates(p);
    if classes.is_empty() {
        return None;
    }
    let own = Own { fluent: crate::built::fluent(p), makers: makers(p) };
    let mut all = Vec::new();
    for (k, m) in &p.methods {
        let mut w = Walk::new(p, &classes, &own, Some((k, m)));
        w.stmts(m.body.as_deref().unwrap_or_default());
        all.push(w);
    }
    let mut w = Walk::new(p, &classes, &own, None);
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| w.expr(e, &How::Kept));
    p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args).for_each(|e| w.expr(e, &How::Kept));
    all.push(w);
    let bad: HashSet<&str> = all.iter().flat_map(|w| &w.bad).copied().collect();
    let kept = kept(&all);
    let spent = spent(&all);
    let mut off: HashSet<Of> = all.iter().flat_map(|w| &w.off).copied().collect();
    let old: HashSet<&Place> = all.iter().flat_map(|w| &w.old).collect();
    for w in &all {
        let taken = w.taken.iter().filter(|(_, name, q)| w.seen.get(name) != Some(&1) || old.contains(q));
        off.extend(taken.map(|(of, ..)| *of));
    }
    let mut found: Vec<(Of, ExprId)> = Vec::new();
    let mut takes: BTreeSet<MethodKey> = BTreeSet::new();
    for w in &all {
        for s in &w.sites {
            if s.to.as_ref().is_some_and(|to| !to.iter().any(|q| kept.contains(q))) {
                continue;
            }
            if w.ends(s.of, &s.when, Some(s.field.1), &spent) {
                found.push((s.field, s.id));
                if let Some((k, _)) = w.method.filter(|_| s.of == Some("this")) {
                    takes.insert(k.clone());
                }
            } else {
                off.insert(s.field);
            }
        }
    }
    found.retain(|(of, _)| {
        // A container that is taken out leaves an empty one.
        let whole = p.classes[of.0].fields.iter().any(|x| x.name == of.1 && !holds(&x.ty));
        let there = whole || f.fields.get(&(of.0.to_string(), of.1.to_string())).is_some_and(|t| !f.null(*t));
        there && !bad.contains(of.0) && !off.contains(of)
    });
    if found.is_empty() {
        return None;
    }
    let found: HashSet<ExprId> = found.into_iter().map(|(_, id)| id).collect();
    let mut out = p.clone();
    let mut last = out.exprs;
    for m in out.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            if found.contains(&e.id) && matches!(e.kind, ExprKind::Field { .. }) {
                last += 1;
                let new = Expr { id: last, ty: e.ty.clone(), line: e.line, kind: ExprKind::Null };
                let of = std::mem::replace(e, new);
                e.kind = ExprKind::Op(MOVED.to_string(), vec![of]);
            }
        });
    }
    out.exprs = last;
    out.takes = takes;
    Some(out)
}

/// The classes that stand alone, and whose objects hold a container that they made.
fn candidates(p: &Closed) -> HashSet<&str> {
    let alone = |c: &str| {
        p.supers(c).all(|s| !p.classes.contains_key(s))
            && !p.classes.keys().any(|o| o != c && p.extends(o, c))
    };
    let is = |(name, c): (&String, &Class)| {
        c.kind == ClassKind::Class
            && p.created.contains(name)
            && c.fields.iter().any(|f| !f.is_static && is_part(p, &f.ty))
            && alone(name)
    };
    p.classes.iter().filter(|(n, c)| is((n, c))).map(|(n, _)| n.as_str()).collect()
}

fn holds(t: &Type) -> bool {
    matches!(t, Type::Array(_) | Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..))
}

/// What the methods of the program do with objects that they give.
struct Own {
    /// They give back the object that they are asked of.
    fluent: HashSet<MethodKey>,
    /// They make a new one, which nothing else has.
    makers: HashSet<MethodKey>,
}

impl Own {
    /// Whether the value was made here, so that nothing else has it.
    fn made(&self, p: &Closed, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::New { .. } => true,
            ExprKind::Cast(e) if !e.ty.is_prim() => self.made(p, e),
            ExprKind::Call { .. } => all_in(p, e, &self.makers),
            _ => fresh(e),
        }
    }

    /// The object that the methods which give it back are asked of.
    fn root<'e>(&self, p: &Closed, e: &'e Expr) -> &'e Expr {
        match &e.kind {
            ExprKind::Call { recv: Some(recv), .. } if all_in(p, e, &self.fluent) => self.root(p, recv),
            _ => e,
        }
    }
}

/// Whether the call can only run methods of these.
fn all_in(p: &Closed, call: &Expr, some: &HashSet<MethodKey>) -> bool {
    let to = targets(p, call);
    !to.is_empty() && to.iter().all(|k| some.contains(k))
}

/// The methods that give an object which they have just made and given to nothing else:
/// `BitSet copy = new BitSet(); copy.words = words.clone(); return copy;`.
fn makers(p: &Closed) -> HashSet<MethodKey> {
    let makes = |m: &Method| {
        let body = m.body.as_deref().unwrap_or_default();
        let mut lets: HashMap<&str, Vec<Option<&Expr>>> = HashMap::new();
        // How often a local is used, but for its fields.
        let mut uses: HashMap<&str, i32> = HashMap::new();
        let mut given: Vec<&Expr> = Vec::new();
        let mut late = false;
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Local(n) => *uses.entry(n).or_default() += 1,
                ExprKind::Field { obj, .. } => {
                    if let ExprKind::Local(n) = &obj.kind {
                        *uses.entry(n).or_default() -= 1;
                    }
                }
                ExprKind::Lambda { .. } => late = true,
                _ => {}
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, init, .. } => lets.entry(name).or_default().push(init.as_ref()),
                StmtKind::Return(Some(e)) => given.push(e),
                _ => {}
            },
        );
        let returned = |name: &str| given.iter().filter(|e| Walk::name(e) == Some(name)).count();
        let new = |e: &Expr| matches!(e.kind, ExprKind::New { .. });
        let fits = |e: &&Expr| match &e.kind {
            ExprKind::Local(n) => {
                matches!(lets.get(n.as_str()).map(Vec::as_slice), Some([Some(init)]) if new(init))
                    && uses.get(n.as_str()).copied() == i32::try_from(returned(n)).ok()
            }
            _ => new(e),
        };
        !late && !given.is_empty() && given.iter().all(fits)
    };
    p.methods.iter().filter(|(_, m)| makes(m)).map(|(k, _)| k.clone()).collect()
}

/// A container, or an object that can have only one holder.
fn is_part(p: &Closed, t: &Type) -> bool {
    let object = |c: &Class| matches!(c.kind, ClassKind::Class | ClassKind::Interface | ClassKind::Record);
    holds(t) || matches!(t, Type::Class(c, _) if p.classes.get(c).is_some_and(object))
}

/// Whether a value of the type can lead back to the container that it comes from.
fn leads(t: &Type) -> bool {
    holds(t) || matches!(t, Type::Iter(_) | Type::Stream(_) | Type::Entry(..) | Type::Opt(_))
}

/// The parameters whose containers a method keeps or gives to something that does.
fn kept(all: &[Walk]) -> HashSet<Place> {
    let mut out: HashSet<Place> = all.iter().flat_map(|w| w.kept.iter().cloned()).collect();
    loop {
        let before = out.len();
        for (from, to) in all.iter().flat_map(|w| &w.onto) {
            if to.iter().any(|q| out.contains(q)) {
                out.insert(from.clone());
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// The parameters whose objects are not used again by anyone once the method is done.
fn spent(all: &[Walk]) -> HashSet<Place> {
    let mut out: HashSet<Place> =
        all.iter().flat_map(|w| &w.gives).flat_map(|g| g.to.iter().cloned()).collect();
    loop {
        let before = out.len();
        for w in all {
            for g in &w.gives {
                if !w.ends(g.of, &g.when, None, &out) {
                    g.to.iter().for_each(|q| _ = out.remove(q));
                }
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// When something happens in a method.
#[derive(Clone, Default)]
struct When {
    at: u32,
    loops: Vec<u32>,
    /// The branches around it: the number of the choice, and which one it is.
    ways: Vec<(u32, u32)>,
    /// The `return` that it is a part of, after which nothing of the method runs.
    leaves: Option<usize>,
    /// The function around it.
    late: u32,
}

/// A local, a parameter or `this`, asked for something.
struct Use<'a> {
    when: When,
    /// The field that it is asked for, if that is all.
    field: Option<&'a str>,
}

/// An object that is given to methods.
struct Give<'a> {
    /// Its name; `None` if it has none, so that nobody can use it again.
    of: Option<&'a str>,
    to: Rc<Vec<Place>>,
    when: When,
}

/// A container of an object that goes to another holder.
struct Site<'a> {
    id: ExprId,
    field: Of<'a>,
    of: Option<&'a str>,
    /// The parameters that it goes to, which may only look at it.
    to: Option<Rc<Vec<Place>>>,
    when: When,
}

/// What is done with a value.
enum How<'a> {
    /// It is only looked at or changed where it is.
    Here,
    /// Something has it from then on.
    Kept,
    /// It has another name from then on, or nobody knows.
    Lost,
    Alone,
    Returned,
    Named(&'a Type),
    /// It is asked for the field.
    Asked(&'a str),
    To(Rc<Vec<Place>>),
}

struct Walk<'a> {
    p: &'a Closed,
    own: &'a Own,
    classes: &'a HashSet<&'a str>,
    method: Option<(&'a MethodKey, &'a Method)>,
    now: When,
    next: u32,
    /// Whether a `return` leads to other code of the method.
    stays: bool,
    /// Where each `return` ends.
    ends: Vec<u32>,
    /// The names of the objects, and when each is given to one.
    names: HashMap<&'a str, When>,
    uses: HashMap<&'a str, Vec<Use<'a>>>,
    gives: Vec<Give<'a>>,
    sites: Vec<Site<'a>>,
    /// The classes whose objects can have several holders.
    bad: HashSet<&'a str>,
    /// The fields whose containers can have a holder that is not known.
    off: HashSet<Of<'a>>,
    /// The fields that are given what a parameter is, with its name.
    taken: Vec<(Of<'a>, &'a str, Place)>,
    /// The parameters that get something that may have another holder.
    old: Vec<Place>,
    /// How often the method names each container.
    seen: HashMap<&'a str, usize>,
    kept: Vec<Place>,
    onto: Vec<(Place, Rc<Vec<Place>>)>,
    /// What is done with what a `match` gives.
    yields: Vec<bool>,
}

impl<'a> Walk<'a> {
    fn new(
        p: &'a Closed,
        classes: &'a HashSet<&'a str>,
        own: &'a Own,
        method: Option<(&'a MethodKey, &'a Method)>,
    ) -> Self {
        let mut out = Walk {
            p,
            own,
            classes,
            method,
            now: When::default(),
            next: 0,
            stays: false,
            ends: Vec::new(),
            names: HashMap::new(),
            uses: HashMap::new(),
            gives: Vec::new(),
            sites: Vec::new(),
            bad: HashSet::new(),
            off: HashSet::new(),
            taken: Vec::new(),
            old: Vec::new(),
            seen: HashMap::new(),
            kept: Vec::new(),
            onto: Vec::new(),
            yields: Vec::new(),
        };
        if let Some((k, m)) = method {
            let theirs = m.params.iter().filter(|q| out.class(&q.ty).is_some());
            out.names = theirs.map(|q| (q.name.as_str(), When::default())).collect();
            if classes.contains(k.0.as_str()) {
                out.names.insert("this", When::default());
            }
        }
        out
    }

    fn class(&self, t: &Type) -> Option<&'a str> {
        let Type::Class(c, _) = t else { return None };
        self.classes.get(c.as_str()).copied()
    }

    fn number(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// Now, at the end of what was looked at last.
    fn then(&mut self) -> When {
        self.now.at += 1;
        self.now.clone()
    }

    /// The parameter that has the name.
    fn param(&self, name: &str) -> Option<Place> {
        let (k, m) = self.method?;
        let i = if name == "this" { THIS } else { m.params.iter().position(|q| q.name == name)? };
        Some((k.clone(), i))
    }

    /// Whether the object of the name is not used again after that, but for other fields than this one.
    fn ends(&self, of: Option<&str>, when: &When, field: Option<&str>, spent: &HashSet<Place>) -> bool {
        let Some(name) = of else { return true };
        let Some(made) = self.names.get(name) else { return false };
        let over = |u: &Use| {
            let other = u.when.ways.iter().any(|(n, way)| when.ways.iter().any(|(m, w)| m == n && w != way));
            let left = when.leaves.is_some_and(|r| u.when.at > self.ends[r]);
            let apart = field.is_some() && u.field.is_some() && u.field != field;
            u.when.at <= when.at || other || left || apart
        };
        made.loops == when.loops
            && made.late == when.late
            && self.uses.get(name).is_none_or(|all| all.iter().all(over))
            && self.param(name).is_none_or(|q| spent.contains(&q))
    }

    fn name(e: &'a Expr) -> Option<&'a str> {
        match &e.kind {
            ExprKind::Local(n) => Some(n),
            ExprKind::This => Some("this"),
            _ => None,
        }
    }

    /// Whether an object of such a class can be there and still have one holder.
    fn is_fine(&self, class: &str, e: &Expr, how: &How) -> bool {
        let of = self.own.root(self.p, e);
        let new = matches!(of.kind, ExprKind::New { .. } | ExprKind::Call { .. });
        let name = Walk::name(of);
        if name.is_some_and(|n| self.names.get(n).is_none_or(|w| w.late != self.now.late))
            || !new && name.is_none()
        {
            return false;
        }
        let takes = |(k, i): &Place| {
            let q = self.p.methods.get(k).and_then(|m| m.params.get(*i));
            if *i == THIS { k.0 == class } else { q.is_some_and(|q| q.ty == e.ty) }
        };
        match how {
            How::To(to) => !to.is_empty() && to.iter().all(takes),
            How::Asked(_) => true,
            How::Alone => new || !std::ptr::eq(of, e),
            How::Named(ty) => new && **ty == e.ty,
            How::Returned => {
                let here = self.now.late == 0 && self.method.is_some_and(|(_, m)| m.ret == e.ty);
                let itself =
                    || name == Some("this") && self.method.is_some_and(|(k, _)| self.own.fluent.contains(k));
                here && (new || name.is_some_and(|n| self.param(n).is_none()) || itself())
            }
            How::Here | How::Kept | How::Lost => false,
        }
    }

    fn expr(&mut self, e: &'a Expr, how: &How<'a>) {
        self.now.at += 1;
        if let Some(c) = self.class(&e.ty)
            && !self.is_fine(c, e, how)
        {
            self.bad.insert(c);
        }
        match &e.kind {
            ExprKind::Local(_) | ExprKind::This => self.named(e, how),
            ExprKind::Field { obj, class, name } => {
                let known = self.class(&obj.ty).filter(|c| c == class);
                self.expr(obj, &How::Asked(name));
                let when = self.then();
                if let Some(c) = known.filter(|_| is_part(self.p, &e.ty)) {
                    let to = match how {
                        How::Here | How::Alone | How::Asked(_) => return,
                        How::Lost | How::Named(_) => {
                            self.off.insert((c, name));
                            return;
                        }
                        How::Kept | How::Returned => None,
                        How::To(to) => Some(to.clone()),
                    };
                    let of = Self::name(self.own.root(self.p, obj));
                    self.sites.push(Site { id: e.id, field: (c, name), of, to, when });
                }
            }
            ExprKind::Assign { target, value } => {
                if let ExprKind::Field { obj, name, .. } = &target.kind
                    && let Some(c) = self.class(&obj.ty)
                    && is_part(self.p, &target.ty)
                    && !(self.own.made(self.p, value) || matches!(value.kind, ExprKind::Null))
                {
                    let once = self.now.late == 0 && self.now.loops == When::default().loops;
                    match Self::name(value).and_then(|n| Some((n, self.param(n).filter(|_| once)?))) {
                        Some((n, q)) => self.taken.push(((c, name), n, q)),
                        None => drop(self.off.insert((c, name))),
                    }
                }
                self.expr(target, &How::Here);
                self.expr(value, if matches!(how, How::Alone) { &How::Kept } else { &How::Lost });
            }
            ExprKind::Op(name, args) => self.op(e, name, args, how),
            ExprKind::Call { recv, args, .. } => {
                let to = targets(self.p, e);
                let to: Vec<MethodKey> = to.into_iter().filter(|k| self.p.methods.contains_key(k)).collect();
                self.call(&to, recv.as_deref(), args);
            }
            ExprKind::New { args, .. } => {
                let to = targets(self.p, e);
                let to: Vec<MethodKey> = to.into_iter().filter(|k| self.p.methods.contains_key(k)).collect();
                self.call(&to, None, args);
            }
            ExprKind::Lambda { body, .. } => {
                let around = (self.now.clone(), std::mem::replace(&mut self.stays, true));
                self.now.late = self.number();
                self.stmts(body);
                let at = self.now.at;
                (self.now, self.stays) = around;
                self.now.at = at;
            }
            ExprKind::Cond { c, t, e } => {
                self.expr(c, &How::Here);
                let choice = self.number();
                for (i, e) in [t, e].into_iter().enumerate() {
                    self.now.ways.push((choice, i as u32));
                    self.expr(e, how);
                    self.now.ways.pop();
                }
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject, &How::Here);
                let choice = self.number();
                self.yields.push(matches!(how, How::Here | How::Alone));
                for (i, arm) in arms.iter().enumerate() {
                    self.now.ways.push((choice, i as u32));
                    arm.guard.iter().for_each(|g| self.expr(g, &How::Here));
                    self.stmts(&arm.body);
                    self.now.ways.pop();
                }
                self.yields.pop();
            }
            ExprKind::Cast(of) => self.expr(of, how),
            ExprKind::Items(all) => all.iter().for_each(|e| self.expr(e, &How::Kept)),
            _ => children(e, &mut |e| self.expr(e, &How::Here), &mut |_| {}),
        }
    }

    fn named(&mut self, e: &'a Expr, how: &How<'a>) {
        let name = Self::name(e).expect("a name");
        if self.class(&e.ty).is_some() {
            let field = if let How::Asked(f) = how { Some(*f) } else { None };
            self.uses.entry(name).or_default().push(Use { when: self.now.clone(), field });
        }
        let part = is_part(self.p, &e.ty);
        if part {
            *self.seen.entry(name).or_default() += 1;
        }
        if part && let Some(q) = self.param(name) {
            match how {
                How::Here | How::Alone | How::Asked(_) if self.now.late == 0 => {}
                How::To(to) if self.now.late == 0 => self.onto.push((q, to.clone())),
                _ => self.kept.push(q),
            }
        }
    }

    fn op(&mut self, e: &'a Expr, name: &str, args: &'a [Expr], how: &How<'a>) {
        let Some((first, rest)) = args.split_first() else { return };
        let same = matches!(name, "list.view" | "set.view" | "map.view");
        let new = fresh(e) || name.starts_with("stream.") && holds(&e.ty);
        if same {
            self.expr(first, how);
        } else if leads(&e.ty) && !new && !matches!(how, How::Here | How::Alone) {
            self.expr(first, &How::Lost);
        } else {
            self.expr(first, &How::Here);
        }
        for a in rest {
            let element = |t: &Type| *t == a.ty || matches!(t, Type::Any | Type::Var(_));
            let stored = match &first.ty {
                Type::List(t) | Type::Deque(t) | Type::Set(t) | Type::Array(t) | Type::Iter(t) => element(t),
                Type::Map(k, v) => element(k) || element(v),
                t => !holds(t) && !matches!(t, Type::Str | Type::Builder),
            };
            self.expr(a, if stored { &How::Kept } else { &How::Here });
        }
    }

    fn call(&mut self, to: &[MethodKey], recv: Option<&'a Expr>, args: &'a [Expr]) {
        let place = |i: usize| Rc::new(to.iter().map(|k| (k.clone(), i)).collect::<Vec<Place>>());
        let mut given: Vec<(&'a Expr, Rc<Vec<Place>>)> = Vec::new();
        let all = recv.map(|r| (THIS, r)).into_iter().chain(args.iter().enumerate());
        for (i, a) in all {
            let to = place(i);
            if to.is_empty() {
                self.expr(a, &How::Lost);
                continue;
            }
            self.expr(a, &How::To(to.clone()));
            if is_part(self.p, &a.ty) && !self.own.made(self.p, a) {
                self.old.extend(to.iter().cloned());
            }
            if self.class(&a.ty).is_some() {
                given.push((self.own.root(self.p, a), to));
            }
        }
        let when = self.then();
        for (i, (a, _)) in given.iter().enumerate() {
            // Two parameters have the same object.
            if Self::name(a).is_some() && given[..i].iter().any(|(b, _)| Self::name(a) == Self::name(b)) {
                self.bad.extend(self.class(&a.ty));
            }
        }
        for (a, to) in given {
            self.gives.push(Give { of: Self::name(a), to, when: when.clone() });
        }
    }

    fn stmts(&mut self, body: &'a [Stmt]) {
        body.iter().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                init.iter().for_each(|e| self.expr(e, &How::Named(ty)));
                if let Some(c) = self.class(ty) {
                    let now = self.now.clone();
                    if self.names.insert(name, now).is_some() || init.is_none() {
                        self.bad.insert(c);
                    }
                }
            }
            StmtKind::Expr(e) => self.expr(e, &How::Alone),
            StmtKind::Return(Some(e)) if self.stays => self.expr(e, &How::Returned),
            StmtKind::Return(Some(e)) => {
                let before = self.now.leaves.replace(self.ends.len());
                self.ends.push(0);
                let i = self.ends.len() - 1;
                self.expr(e, &How::Returned);
                self.now.at += 1;
                self.ends[i] = self.now.at;
                self.now.leaves = before;
            }
            StmtKind::Yield(e) => {
                let here = self.yields.last().copied().unwrap_or(false);
                self.expr(e, if here { &How::Here } else { &How::Lost });
            }
            StmtKind::If { c, t, e } => {
                self.expr(c, &How::Here);
                let choice = self.number();
                for (i, body) in [t, e].into_iter().enumerate() {
                    self.now.ways.push((choice, i as u32));
                    self.stmts(body);
                    self.now.ways.pop();
                }
            }
            StmtKind::Loop { .. } | StmtKind::Each { .. } => {
                let number = self.number();
                if let StmtKind::Each { over, body, ty, .. } = &s.kind {
                    self.bad.extend(self.class(ty));
                    self.expr(over, &How::Here);
                    self.now.loops.push(number);
                    self.stmts(body);
                } else {
                    self.now.loops.push(number);
                    self.parts(s);
                }
                self.now.loops.pop();
            }
            StmtKind::Try { .. } => {
                let before = std::mem::replace(&mut self.stays, true);
                self.parts(s);
                self.stays = before;
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                let key = (c.clone(), ctor.clone());
                let to = if self.p.methods.contains_key(&key) { vec![key] } else { Vec::new() };
                self.call(&to, None, args);
            }
            _ => self.parts(s),
        }
    }

    fn parts(&mut self, s: &'a Stmt) {
        stmt_parts(s, &mut |p| match p {
            Part::Expr(e) => self.expr(e, &How::Here),
            Part::Stmt(s) => self.stmt(s),
        });
    }
}
