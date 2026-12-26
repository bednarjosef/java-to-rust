//! How long what a method lends lasts: as long as what it was found in. Where the head of a function
//! does not say that by itself, the loans get a name: `fn longer<'a>(a: &'a str, b: &'a str) -> &'a str`.

use super::items::Parameter;
use super::*;
use crate::construct;
use crate::ir::Pat;
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Where something that a method gives can come from.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Source {
    This,
    Param(usize),
    World,
    /// A static, which is always there.
    Always,
    /// What the object holds a loan of.
    Held,
    /// What the object that a parameter gives holds a loan of.
    HeldBy(usize),
}

pub type Sources = BTreeSet<Source>;

impl Gen<'_> {
    /// Names the loans of `list`, the parameters as the head shows them, that the result of the
    /// methods can come from: gives what stands before the parameters, and the result.
    pub fn lasting(&self, keys: &[MethodKey], list: &mut [String], result: String) -> (&'static str, String) {
        let holds =
            matches!(self.f.shape(self.f.returns[&keys[0]]), Shape::Class(c) if self.plan.holds_loan(c));
        if !self.lends(&keys[0]) && !holds || elided(&result) == 0 {
            return ("", result);
        }
        if keys.iter().all(|k| self.gives_fixed(k)) {
            return ("", fixed(&result));
        }
        let instance = self.p.methods[&keys[0]].kind == MethodKind::Instance;
        let mut from = Sources::new();
        for key in keys {
            from.extend(self.sources(key));
        }
        // What the object only holds a loan of lasts longer than the object.
        let looks = instance && self.plan.holds_loan(&keys[0].0);
        if from.remove(&Source::Held) && from.iter().all(|s| *s == Source::Always) {
            return ("", all_named(&result));
        }
        // What is always there lasts as long as anything.
        if from.remove(&Source::Always) && from.is_empty() {
            return ("", fixed(&result));
        }
        let first = usize::from(instance);
        let params = self.p.methods[&keys[0]].params.len();
        let loans: Vec<usize> = (0..list.len()).filter(|i| elided(&list[*i]) > 0).collect();
        let place = |s: &Source| match s {
            Source::This => 0,
            Source::Param(i) | Source::HeldBy(i) => first + i,
            Source::World => first + params,
            Source::Always | Source::Held => unreachable!("it was taken out"),
        };
        let mut wanted: Vec<usize> = from.iter().map(place).filter(|i| loans.contains(i)).collect();
        let known = if instance && loans.contains(&0) {
            Some(0)
        } else {
            // One that says `'static` counts, too.
            let said: usize = list.iter().map(|p| p.matches('&').count() + p.matches("<'_>").count()).sum();
            loans.first().copied().filter(|_| said == 1)
        };
        if wanted.is_empty() && known.is_none() {
            wanted = loans;
        }
        if wanted.is_empty() || known.is_some_and(|k| wanted == [k]) {
            return ("", result);
        }
        for i in wanted {
            let by = i >= first && from.contains(&Source::HeldBy(i - first)) && list[i].contains("<'_>");
            list[i] = if by { held(&list[i]) } else { named(&list[i]) };
        }
        if looks {
            // The type has a loan of that name.
            list.iter_mut().for_each(|p| *p = p.replace("'a", "'b"));
            return ("<'b>", all_named(&result).replace("'a", "'b"));
        }
        ("<'a>", all_named(&result))
    }

    /// Has the parameters of a constructor last as long as the loans that the object is made with.
    pub fn last_as_objects(&self, key: &MethodKey, params: &mut [Parameter], plan: &construct::Plan) {
        let mut roots = Vec::new();
        for part in &plan.parts {
            let construct::Part::Field(name, e) = part else { continue };
            let lent = self.plan.lends(&key.0, name);
            let looks = || matches!(self.f.shape(self.f.of(e)), Shape::Class(c) if self.plan.holds_loan(c));
            if lent || looks() {
                roots.push((*e, !lent));
            }
        }
        for s in self.traced(key, roots, &mut |k: &MethodKey| self.sources(k)) {
            match s {
                Source::Param(i) => params[i].last(&named),
                Source::HeldBy(i) => params[i].last(&held),
                _ => {}
            }
        }
    }

    /// Whether all that the method gives is written out in it.
    fn gives_fixed(&self, key: &MethodKey) -> bool {
        let fixed = |e: &Expr| matches!(e.kind, ExprKind::Null) || self.is_fixed_list(e);
        let (mut all, mut some) = (true, false);
        let mut given = |e: &Expr| {
            all &= fixed(e);
            some |= !matches!(e.kind, ExprKind::Null);
        };
        walk(self.p.methods[key].body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Return(Some(e)) = &s.kind {
                self.ways(e, &mut given);
            }
        });
        all && some
    }

    /// Calls `f` with each of the values that `e` can be.
    fn ways(&self, e: &Expr, f: &mut dyn FnMut(&Expr)) {
        match &e.kind {
            ExprKind::Cond { t, e, .. } => {
                self.ways(t, f);
                self.ways(e, f);
            }
            ExprKind::Match { arms, .. } => {
                walk_yields(arms, &mut |e| self.ways(e, f));
            }
            _ => f(e),
        }
    }

    /// Where what the method gives comes from.
    fn sources(&self, key: &MethodKey) -> Sources {
        if let Some(known) = self.sources.borrow().get(key) {
            return known.clone();
        }
        // The methods that it gets it from, which can be itself: until nothing new comes of any.
        let mut found: HashMap<MethodKey, Sources> = HashMap::from([(key.clone(), Sources::new())]);
        let mut order = vec![key.clone()];
        loop {
            let mut changed = false;
            let mut i = 0;
            while i < order.len() {
                let mut asked = Vec::new();
                let out = self.sources_by(&order[i], &mut |k: &MethodKey| {
                    let known = self.sources.borrow().get(k).or_else(|| found.get(k)).cloned();
                    known.unwrap_or_else(|| {
                        asked.push(k.clone());
                        Sources::new()
                    })
                });
                for k in asked {
                    if !found.contains_key(&k) {
                        found.insert(k.clone(), Sources::new());
                        order.push(k);
                        changed = true;
                    }
                }
                let known = found.get_mut(&order[i]).expect("it is in the order");
                if *known != out {
                    *known = out;
                    changed = true;
                }
                i += 1;
            }
            if !changed {
                break;
            }
        }
        let out = found[key].clone();
        self.sources.borrow_mut().extend(found);
        out
    }

    /// The same, where `inner` says it of the methods that this one calls.
    fn sources_by(&self, key: &MethodKey, inner: &mut dyn FnMut(&MethodKey) -> Sources) -> Sources {
        let mut returned = Vec::new();
        walk(self.p.methods[key].body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Return(Some(e)) = &s.kind {
                let looks = matches!(self.f.shape(self.f.of(e)), Shape::Class(c) if self.plan.holds_loan(c));
                returned.push((e, looks));
            }
        });
        self.traced(key, returned, inner)
    }

    /// Where the values come from, each with whether that is asked of the loans in an object instead.
    fn traced<'e>(
        &'e self,
        key: &MethodKey,
        mut returned: Vec<(&'e Expr, bool)>,
        inner: &mut dyn FnMut(&MethodKey) -> Sources,
    ) -> Sources {
        let mut out = Sources::new();
        let Some(body) = self.p.methods[key].body.as_deref() else { return out };
        let values: RefCell<HashMap<&str, Vec<&Expr>>> = RefCell::new(HashMap::new());
        let given = |name, e| values.borrow_mut().entry(name).or_default().push(e);
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Assign { target, value } => {
                    if let ExprKind::Local(n) = &target.kind {
                        given(n, value);
                    }
                }
                ExprKind::Match { subject, arms } => {
                    for bound in arms.iter().flat_map(|a| &a.pats).flat_map(binds) {
                        given(bound, subject);
                    }
                }
                _ => {}
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, init: Some(init), .. } => given(name, init),
                StmtKind::Each { name, over, .. } => given(name, over),
                _ => {}
            },
        );
        let values = values.into_inner();
        let mut seen = HashSet::new();
        while let Some((e, held)) = returned.pop() {
            let mut local = |n: &str, held: bool| {
                if seen.insert((n.to_string(), held)) {
                    returned.extend(values.get(n).into_iter().flatten().map(|e| (*e, held)));
                }
            };
            if held {
                self.trace_held(key, e, inner, &mut out, &mut local);
            } else {
                self.trace(key, e, inner, &mut out, &mut local);
            }
        }
        out
    }

    /// The same for what the object that `e` gives holds a loan of.
    fn trace_held<'e>(
        &self,
        key: &MethodKey,
        e: &'e Expr,
        inner: &mut dyn FnMut(&MethodKey) -> Sources,
        out: &mut Sources,
        local: &mut dyn FnMut(&'e str, bool),
    ) {
        match &e.kind {
            ExprKind::This => _ = out.insert(Source::Held),
            ExprKind::Field { obj, .. } | ExprKind::Cast(obj) => self.trace_held(key, obj, inner, out, local),
            ExprKind::Local(n) => {
                if let Some(i) = self.p.methods[key].params.iter().position(|p| p.name == *n) {
                    out.insert(Source::HeldBy(i));
                }
                local(n, true);
            }
            ExprKind::Cond { t, e, .. } => {
                self.trace_held(key, t, inner, out, local);
                self.trace_held(key, e, inner, out, local);
            }
            ExprKind::New { ctor, args } => {
                let Type::Class(class, _) = &e.ty else { return };
                let ctor = (class.clone(), ctor.clone());
                // What is only a number holds no loan.
                let holds = |a: &Expr| !matches!(self.f.shape(self.f.of(a)), Shape::Prim(_));
                for (i, a) in args.iter().enumerate().filter(|(_, a)| holds(a)) {
                    match self
                        .f
                        .shape(self.f.locals[&(ctor.clone(), self.p.methods[&ctor].params[i].name.clone())])
                    {
                        Shape::Class(c) if self.plan.holds_loan(c) => {
                            self.trace_held(key, a, inner, out, local)
                        }
                        _ => self.trace(key, a, inner, out, local),
                    }
                }
            }
            ExprKind::Call { .. } => {
                let holds = |t: &MethodKey| matches!(self.f.shape(self.f.returns[t]), Shape::Class(c) if self.plan.holds_loan(c));
                self.trace_call(key, e, inner, out, local, &holds);
            }
            _ => {}
        }
    }

    fn trace<'e>(
        &self,
        key: &MethodKey,
        e: &'e Expr,
        inner: &mut dyn FnMut(&MethodKey) -> Sources,
        out: &mut Sources,
        local: &mut dyn FnMut(&'e str, bool),
    ) {
        let method = &self.p.methods[key];
        let group = self.group_of(key);
        let world = |out: &mut Sources| {
            out.insert(Source::World);
        };
        match &e.kind {
            ExprKind::Local(n) => {
                if let Some(i) = method.params.iter().position(|p| p.name == *n) {
                    let ty = self.f.locals[&(key.clone(), n.clone())];
                    if self.pooled_type(ty) && !self.lent_param(key, &group, i) {
                        world(out);
                    } else {
                        out.insert(Source::Param(i));
                    }
                }
                local(n, false);
            }
            ExprKind::This => {
                let place = self.pooled(&key.0) && !self.by_loan(&key.0, &group, None);
                out.insert(if place { Source::World } else { Source::This });
            }
            _ if self.pooled_type(self.f.of(e)) => world(out),
            ExprKind::Field { obj, class, name } if self.plan.lends(class, name) => {
                self.trace_held(key, obj, inner, out, local);
            }
            ExprKind::Field { obj: e, .. } | ExprKind::Index { array: e, .. } | ExprKind::Cast(e) => {
                self.trace(key, e, inner, out, local);
            }
            ExprKind::Static { class, name } => {
                if self.held_static(class, name).is_some() {
                    out.insert(Source::Always);
                } else if self.constant(class, name).is_none() {
                    world(out);
                }
            }
            ExprKind::Cond { t, e, .. } => {
                self.trace(key, t, inner, out, local);
                self.trace(key, e, inner, out, local);
            }
            ExprKind::Match { arms, .. } => {
                walk_yields(arms, &mut |e| self.trace(key, e, inner, out, local));
            }
            ExprKind::Op(op, args) => {
                // Nothing comes of a key but that something is found by it.
                let keyed = op.starts_with("map.");
                let given = args.iter().enumerate().filter(|(i, _)| !keyed || *i != 1).map(|(_, a)| a);
                for a in given.filter(|a| !self.is_copy(self.f.of(a))) {
                    self.trace(key, a, inner, out, local);
                }
            }
            ExprKind::Call { .. } => self.trace_call(key, e, inner, out, local, &|t| self.lends(t)),
            _ => {}
        }
    }

    /// The same for what a call gives, if `gives` says that the method gives such loans.
    fn trace_call<'e>(
        &self,
        key: &MethodKey,
        e: &'e Expr,
        inner: &mut dyn FnMut(&MethodKey) -> Sources,
        out: &mut Sources,
        local: &mut dyn FnMut(&'e str, bool),
        gives: &dyn Fn(&MethodKey) -> bool,
    ) {
        let ExprKind::Call { class, method, recv, args, direct, .. } = &e.kind else { return };
        let targets = if *direct {
            vec![(class.clone(), method.clone())]
        } else {
            let found = self.p.targets(class, method);
            found.into_iter().map(|t| (t.1, method.clone())).collect()
        };
        let mut from = Sources::new();
        for t in targets.iter().filter(|t| self.p.methods.contains_key(*t) && gives(t)) {
            from.extend(inner(t));
        }
        for s in from {
            match s {
                Source::World => _ = out.insert(Source::World),
                Source::Always => _ = out.insert(Source::Always),
                Source::This => {
                    if let Some(recv) = recv {
                        self.trace(key, recv, inner, out, local);
                    }
                }
                Source::Param(i) => {
                    if let Some(a) = args.get(i) {
                        self.trace(key, a, inner, out, local);
                    }
                }
                Source::Held => {
                    if let Some(recv) = recv {
                        self.trace_held(key, recv, inner, out, local);
                    }
                }
                Source::HeldBy(i) => {
                    if let Some(a) = args.get(i) {
                        self.trace_held(key, a, inner, out, local);
                    }
                }
            }
        }
    }

    /// Whether values of the type are places in a pool.
    fn pooled_type(&self, t: Ty) -> bool {
        matches!(self.f.shape(t), Shape::Class(c) if self.pooled(c)) || self.pooled_node(t)
    }
}

/// The type of loans of what is always there.
fn fixed(text: &str) -> String {
    text.replace('&', "&'static ").replace("'static 'static", "'static").replace("<'_>", "<'static>")
}

/// How many loans of the type have no name.
fn elided(text: &str) -> usize {
    named(text).matches("&'a ").count() + text.matches("<'_>").count() - text.matches("&'a ").count()
}

/// The type with a name for the loans that its objects hold.
fn held(text: &str) -> String {
    text.replace("<'_>", "<'a>")
}

/// The type with a name for all of its loans.
fn all_named(text: &str) -> String {
    held(&named(text))
}

/// The type with a name for its loans.
pub fn named(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 6);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        out.push('&');
        // What a function is given lasts as long as its call.
        let given = out.rfind("Fn(").is_some_and(|i| !out[i..].contains(')'));
        if !after.starts_with('\'') && !given {
            out.push_str("'a ");
        }
        rest = after;
    }
    out + rest
}

/// Calls `f` with what the arms give, and not with what a match within them does.
fn walk_yields<'e>(arms: &'e [Arm], f: &mut dyn FnMut(&'e Expr)) {
    fn within<'e>(s: &'e Stmt, f: &mut dyn FnMut(&'e Expr)) {
        match &s.kind {
            StmtKind::Yield(e) => f(e),
            StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, ty: Type::Void, .. }) => {
                walk_yields(arms, f);
            }
            _ => stmt_children(s, &mut |_| {}, &mut |s| within(s, f)),
        }
    }
    arms.iter().flat_map(|a| &a.body).for_each(|s| within(s, f));
}

fn binds(p: &Pat) -> Vec<&str> {
    match p {
        Pat::Type { bind, .. } => bind.iter().map(String::as_str).collect(),
        Pat::Record { subs, .. } => subs.iter().flat_map(binds).collect(),
        _ => Vec::new(),
    }
}
