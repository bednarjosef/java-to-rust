//! Places that hold values of unlike kinds: `Object[] things = {1, "two", point}`. Each group of
//! such places gets a family of its own, with a class for each kind of value that goes into them,
//! so that everything after this sees ordinary classes: `enum Thing { Int(i32), Text(String), .. }`.

use crate::among::{self, Among};
use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::left::Place;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashMap;
use std::collections::{BTreeMap, BTreeSet};

/// The field of a member that holds its value.
pub const VALUE: &str = "value";

/// The method of a family that tells whether another value is the same object.
const SAME: &str = "same/1";

/// The class of the family for one kind of value.
struct Member {
    class: String,
    of: Type,
}

struct Union {
    class: String,
    members: Vec<Member>,
}

struct Unions<'a> {
    p: &'a Closed,
    f: &'a Facts,
    /// The unions, and which one each group of places has.
    all: Vec<Union>,
    of: HashMap<u32, usize>,
    errors: Vec<Place>,
    method: MethodKey,
    returns: Vec<Type>,
    yields: Vec<Type>,
    /// The locals of the method at hand that are of a family.
    locals: HashMap<String, Type>,
    /// The places are those of the program's own interfaces, and only the constants of enums need a
    /// class; the names of the interfaces, each with its family.
    own: HashMap<String, usize>,
    /// The families of which two values are asked whether they are the same, each with the places that do.
    compared: BTreeMap<usize, Vec<(MethodKey, u32)>>,
    /// Those whose values are asked whether they are an object of a known class.
    met: BTreeSet<usize>,
    /// Those whose values are the same where they are equal, as far as the kinds are known, and those
    /// that have turned out to have a kind whose objects say themselves when two are equal.
    by_equals: BTreeSet<usize>,
    not_equals: BTreeSet<usize>,
    /// The classes for kinds of values that something is cast to, but that none of the family has.
    unmade: Vec<String>,
}

/// The program with families for the places that hold unlike values, or `None` where there are none.
pub fn make(p: &Closed, f: &Facts) -> Result<Option<Closed>, Vec<Place>> {
    let mut not_equals = BTreeSet::new();
    let (u, mut out) = loop {
        let mut u = Unions::new(p, f);
        u.name_places();
        if u.all.is_empty() {
            return Ok(None);
        }
        u.not_equals.clone_from(&not_equals);
        let (u, out) = u.done()?;
        let says = |i: &&usize| !u.all[**i].members.iter().all(|m| u.alone_equal(&m.of));
        let more: Vec<usize> = u.by_equals.iter().filter(says).copied().collect();
        if more.is_empty() {
            break (u, out);
        }
        not_equals.extend(more);
    };
    u.declare(&mut out);
    crate::simplify::simplify(&mut out);
    Ok(Some(out))
}

/// The program where the interfaces that enums share with classes have a class for the constants.
pub fn hold_constants(p: &Closed, f: &Facts, among: &Among) -> Result<Closed, Vec<Place>> {
    let mut u = Unions::new(p, f);
    let class = |e: &String| Type::Class(e.clone(), Vec::new());
    let members = among.enums.iter().map(|e| Member { class: among::holder(p, e), of: class(e) }).collect();
    u.all.push(Union { class: String::new(), members });
    u.own = among.interfaces.iter().map(|i| (i.clone(), 0)).collect();
    let (_, mut out) = u.done()?;
    among::declare(&mut out, among, VALUE, &|k| f.returns.get(k).is_some_and(|t| f.null(*t)));
    crate::simplify::simplify(&mut out);
    Ok(out)
}
fn bare(t: &Type) -> &Type {
    match t {
        Type::Boxed(t) => t,
        t => t,
    }
}

fn expr(ty: Type, line: u32, kind: ExprKind) -> Expr {
    Expr { id: 0, ty, line, kind }
}

fn nothing() -> Expr {
    expr(Type::Null, 0, ExprKind::Null)
}

/// What `f` makes of the value of `of`, or nothing where that is missing.
pub fn mapped(of: Expr, ty: Type, f: impl FnOnce(Expr) -> Expr) -> Expr {
    let line = of.line;
    let from = of.ty.clone();
    let name = match &of.kind {
        ExprKind::Local(n) => n.clone(),
        _ => "it".to_string(),
    };
    let name = format!("{}#there", name.split('#').next().unwrap_or("it"));
    let body = f(expr(from.clone(), line, ExprKind::Local(name.clone())));
    let to = body.ty.clone();
    let body = vec![Stmt { line, kind: StmtKind::Return(Some(body)) }];
    let params = vec![Param { name, ty: from.clone() }];
    let function = Type::Fn(vec![from], Box::new(to));
    let function = expr(function, line, ExprKind::Lambda { params, body, method: None });
    expr(ty, line, ExprKind::Op("null.map".into(), vec![of, function]))
}

/// Whether evaluating the expression twice is the same as once.
fn plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This => true,
        ExprKind::Field { obj, .. } => plain(obj),
        _ => false,
    }
}

/// What to call one of `things`, if the name says what they are and is one that Rust does not have
/// for itself: `char` is what something is, not which one.
pub fn one_of(things: &str) -> Option<String> {
    let one = singular(things);
    let known = one != things && one.len() > 2 && !one.ends_with(['a', 'i', 'u']) && one != "char";
    (known && syn::parse_str::<syn::Ident>(&one).is_ok()).then_some(one)
}

/// `things` holds each `Thing`.
pub fn singular(name: &str) -> String {
    match name {
        n if n.ends_with("ies") && n.len() > 4 => format!("{}y", &n[..n.len() - 3]),
        // `losses`, `boxes`, `dishes` and `matches`, but not `caches`.
        n if ["sses", "xes", "shes", "tches"].iter().any(|end| n.ends_with(end)) => {
            n[..n.len() - 2].to_string()
        }
        n if n.ends_with("us") || n.ends_with("is") => n.to_string(),
        n if n.ends_with('s') && !n.ends_with("ss") && n.len() > 3 => n[..n.len() - 1].to_string(),
        n => n.to_string(),
    }
}

impl<'a> Unions<'a> {
    fn new(p: &'a Closed, f: &'a Facts) -> Unions<'a> {
        Unions {
            p,
            f,
            all: Vec::new(),
            of: HashMap::new(),
            errors: Vec::new(),
            method: MethodKey::default(),
            returns: Vec::new(),
            yields: Vec::new(),
            locals: HashMap::new(),
            own: HashMap::new(),
            compared: BTreeMap::new(),
            met: BTreeSet::new(),
            by_equals: BTreeSet::new(),
            not_equals: BTreeSet::new(),
            unmade: Vec::new(),
        }
    }

    /// The program with its values in the classes of the families, which are not declared yet.
    fn done(mut self) -> Result<(Unions<'a>, Closed), Vec<Place>> {
        let mut out = self.p.clone();
        self.program(&mut out);
        // What the families are made of is known now.
        let caught = crate::simplify::caught(self.p, "Cast");
        let mut fields = HashMap::new();
        for (name, c) in &out.classes {
            for f in &c.fields {
                if let Some(i) = self.union(&f.ty) {
                    fields.insert((name.clone(), f.name.clone()), i);
                }
            }
        }
        let mut tests = Tests { u: self, first: Vec::new(), fresh: 0, caught, fields };
        let mut called = std::mem::take(&mut out.called);
        for (k, m) in &mut out.methods {
            tests.u.method = k.clone();
            for Param { name, ty } in &m.tests {
                for u in 0..tests.u.all.len() {
                    if let [(class, ..)] = &tests.matching(u, ty)[..] {
                        called.entry((k.clone(), class.clone())).or_insert_with(|| name.clone());
                    }
                }
            }
            if let Some(body) = &mut m.body {
                for (class, name) in tests.names(body) {
                    called.entry((k.clone(), class)).or_insert(name);
                }
                tests.stmts(body);
            }
        }
        out.called = called;
        let u = tests.u;
        if u.errors.is_empty() { Ok((u, out)) } else { Err(u.errors) }
    }

    /// Finds the places without a type of their own that hold unlike values, and names a family
    /// after the first of each group: a field, else a local.
    fn name_places(&mut self) {
        let mut found: BTreeMap<u32, (u8, String)> = BTreeMap::new();
        let mut see = |rank: u8, name: &str, declared: &Type, t: Ty| {
            self.mixed_in(declared, t, &mut |root, inside| {
                let name = name.split('#').next().unwrap_or(name);
                let name = if inside { singular(name) } else { name.to_string() };
                let name = if name.len() < 3 { String::new() } else { name };
                let rank = if name.is_empty() { 9 } else { rank };
                match found.get(&root) {
                    Some((r, n)) if (*r, n) <= (rank, &name) => {}
                    _ => {
                        found.insert(root, (rank, name));
                    }
                }
            });
        };
        for (class, c) in &self.p.classes {
            for field in &c.fields {
                if let Some(t) = self.f.fields.get(&(class.clone(), field.name.clone())) {
                    see(0, &field.name, &field.ty, *t);
                }
            }
        }
        for s in &self.p.statics {
            see(0, &s.name.to_lowercase(), &s.ty, self.f.statics[&(s.class.clone(), s.name.clone())]);
        }
        for (k, m) in &self.p.methods {
            let mut local = |name: &str, ty: &Type| {
                if let Some(t) = self.f.locals.get(&(k.clone(), name.to_string())) {
                    see(1, name, ty, *t);
                }
            };
            for p in &m.params {
                local(&p.name, &p.ty);
            }
            let mut lets = Vec::new();
            let mut exprs = Vec::new();
            walk(m.body.as_deref().unwrap_or_default(), &mut |e| exprs.push(e), &mut |s| lets.push(s));
            for s in lets {
                match &s.kind {
                    StmtKind::Let { name, ty, .. } | StmtKind::Each { name, ty, .. } => local(name, ty),
                    _ => {}
                }
            }
            for e in exprs {
                if let Some(t) = self.f.exprs.get(e.id as usize).copied().flatten() {
                    see(2, "", &e.ty, t);
                }
            }
            see(2, "", &m.ret, self.f.returns[k]);
        }
        let mut taken: Vec<String> = self.p.classes.values().map(|c| c.short.clone()).collect();
        taken
            .extend(["World", "Error", "Option", "String", "Result", "Vec", "Box", "Some"].map(String::from));
        // What the program calls by one name is one family, wherever it is.
        let mut named: HashMap<String, usize> = HashMap::new();
        for (root, (_, name)) in found {
            let base = if name.is_empty() { "value".to_string() } else { name };
            let all = self.all.len();
            let u = *named.entry(base.clone()).or_insert(all);
            self.of.insert(root, u);
            if u < all {
                continue;
            }
            let mut class = crate::generate::camel(&base);
            while taken.contains(&class) {
                class.push_str("Value");
            }
            taken.push(class.clone());
            self.all.push(Union { class, members: Vec::new() });
        }
    }

    /// Calls `see` on each group of unlike values where the type `t` leaves open what there is;
    /// `true` for those inside of a container.
    fn mixed_in(&self, t: &Type, ty: Ty, see: &mut dyn FnMut(u32, bool)) {
        fn go(f: &Facts, t: &Type, ty: Ty, inside: bool, see: &mut dyn FnMut(u32, bool)) {
            if *t == Type::Any {
                if f.node(ty).mixed {
                    see(f.root(ty.node), inside);
                }
                return;
            }
            if !matches!(t, Type::Class(..) | Type::Boxed(_)) {
                for (t, ty) in parts(t).iter().zip(f.args_as(ty, t)) {
                    go(f, t, ty, true, see);
                }
            }
        }
        go(self.f, t, ty, false, see);
    }

    /// The type with the families in the places that need one.
    fn resolve(&self, t: &Type, ty: Ty) -> Type {
        match t {
            Type::Any => match self.of.get(&self.f.root(ty.node)) {
                Some(u) => Type::Class(self.all[*u].class.clone(), Vec::new()),
                None => Type::Any,
            },
            Type::Class(..) | Type::Boxed(_) => t.clone(),
            t => {
                let mut args = self.f.args_as(ty, t).into_iter();
                match t {
                    Type::Fn(p, r) => {
                        let mut one = |t: &Type| args.next().map_or(t.clone(), |a| self.resolve(t, a));
                        let p = p.iter().map(&mut one).collect();
                        Type::Fn(p, Box::new(one(r)))
                    }
                    t => t.map(&mut |t| args.next().map_or(t.clone(), |a| self.resolve(t, a))),
                }
            }
        }
    }

    fn local(&mut self, name: &str, t: &Type) -> Type {
        let ty = self.f.locals.get(&(self.method.clone(), name.to_string()));
        let t = ty.map_or(t.clone(), |ty| self.resolve(t, *ty));
        if self.union(&t).is_some() {
            self.locals.insert(name.to_string(), t.clone());
        }
        t
    }

    fn union(&self, t: &Type) -> Option<usize> {
        let Type::Class(c, _) = t else { return None };
        self.own.get(c).copied().or_else(|| self.all.iter().position(|u| u.class == *c))
    }

    /// Whether values of the type get a class when they go to a place of a family.
    fn held(&self, t: &Type) -> bool {
        self.own.is_empty() || self.all[0].members.iter().any(|m| self.covers(&m.of, bare(t)))
    }

    fn error(&mut self, line: u32, what: String) {
        let place = self.p.place_in(&self.method, line);
        self.errors.push(Place {
            text: format!("{place}: {what} (in {} {})", self.method.0, self.method.1),
            what,
            methods: vec![self.method.clone()],
            line,
            records: Vec::new(),
        });
    }

    // ---- what goes into the places

    fn program(&mut self, out: &mut Closed) {
        for (name, c) in &mut out.classes {
            for field in &mut c.fields {
                if let Some(t) = self.f.fields.get(&(name.clone(), field.name.clone())) {
                    field.ty = self.resolve(&field.ty, *t);
                }
            }
        }
        for (k, m) in &mut out.methods {
            self.method = k.clone();
            for p in &mut m.params {
                p.ty = self.local(&p.name, &p.ty);
            }
            m.ret = self.resolve(&m.ret, self.f.returns[k]);
        }
        // The types of the parameters, as every call sees them.
        let params: HashMap<MethodKey, Vec<Type>> = out
            .methods
            .iter()
            .map(|(k, m)| (k.clone(), m.params.iter().map(|p| p.ty.clone()).collect()))
            .collect();
        for s in &mut out.statics {
            s.ty = self.resolve(&s.ty, self.f.statics[&(s.class.clone(), s.name.clone())]);
            self.method = (s.class.clone(), format!("static {}", s.name));
            if let Some(e) = &mut s.init {
                self.expr(e, &params);
                self.coerce(e, &s.ty);
            }
        }
        for (name, c) in &mut out.classes {
            for constant in &mut c.constants {
                self.method = (name.clone(), format!("constant {}", constant.name));
                self.arguments(
                    &mut constant.args,
                    params.get(&(name.clone(), constant.ctor.clone())),
                    &params,
                );
            }
        }
        for (k, m) in &mut out.methods {
            self.method = k.clone();
            self.locals.clear();
            for p in &m.params {
                if self.union(&p.ty).is_some() {
                    self.locals.insert(p.name.clone(), p.ty.clone());
                }
            }
            self.returns.push(m.ret.clone());
            if let Some(body) = &mut m.body {
                self.stmts(body, &params);
            }
            self.returns.pop();
        }
    }

    fn arguments(
        &mut self,
        args: &mut [Expr],
        to: Option<&Vec<Type>>,
        params: &HashMap<MethodKey, Vec<Type>>,
    ) {
        for (i, a) in args.iter_mut().enumerate() {
            self.expr(a, params);
            if let Some(t) = to.and_then(|t| t.get(i)) {
                self.coerce(a, t);
            }
        }
    }

    fn stmts(&mut self, body: &mut [Stmt], params: &HashMap<MethodKey, Vec<Type>>) {
        for s in body {
            self.stmt(s, params);
        }
    }

    fn stmt(&mut self, s: &mut Stmt, params: &HashMap<MethodKey, Vec<Type>>) {
        let line = s.line;
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                *ty = self.local(name, ty);
                if let Some(e) = init {
                    self.expr(e, params);
                    self.coerce(e, ty);
                }
            }
            StmtKind::Each { name, ty, over, body, .. } => {
                *ty = self.local(name, ty);
                self.expr(over, params);
                self.stmts(body, params);
                let elem = over.ty.parts().first().cloned();
                if let Some(elem) = elem
                    && self.union(ty).is_some()
                    && elem != *ty
                    && self.held(&elem)
                {
                    // The elements are all of one kind; what they are held in here is not.
                    let one = format!("{name}#one");
                    let mut init = expr(elem.clone(), line, ExprKind::Local(one.clone()));
                    self.coerce(&mut init, ty);
                    let kind = StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(init) };
                    body.insert(0, Stmt { line, kind });
                    *name = one;
                    *ty = elem;
                }
            }
            StmtKind::Expr(e) | StmtKind::Throw(e) => self.expr(e, params),
            StmtKind::Yield(e) => {
                self.expr(e, params);
                if let Some(t) = self.yields.last().cloned() {
                    self.coerce(e, &t);
                }
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.expr(e, params);
                    if let Some(t) = self.returns.last().cloned() {
                        self.coerce(e, &t);
                    }
                }
            }
            StmtKind::If { c, t, e } => {
                self.expr(c, params);
                self.stmts(t, params);
                self.stmts(e, params);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                cond.iter_mut().for_each(|e| self.expr(e, params));
                self.stmts(body, params);
                self.stmts(update, params);
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.stmts(body, params),
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    self.expr(&mut r.init, params);
                    self.expr(&mut r.close, params);
                }
                self.stmts(body, params);
                for c in catches {
                    self.stmts(&mut c.body, params);
                }
                self.stmts(last, params);
            }
            StmtKind::Construct { on, ctor, args } => {
                let to =
                    if let Type::Class(c, _) = on { params.get(&(c.clone(), ctor.clone())) } else { None };
                self.arguments(args, to, params);
            }
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
        }
    }

    fn expr(&mut self, e: &mut Expr, params: &HashMap<MethodKey, Vec<Type>>) {
        if let Some(ty) = self.f.exprs.get(e.id as usize).copied().flatten() {
            e.ty = self.resolve(&e.ty, ty);
        }
        let own = e.ty.clone();
        match &mut e.kind {
            ExprKind::Local(n) => {
                if let Some(t) = self.locals.get(n)
                    && *t != own
                    && self.held(&own)
                {
                    // Known by a test to be of this kind.
                    let whole = Expr { ty: t.clone(), ..e.clone() };
                    *e = expr(own, e.line, ExprKind::Cast(Box::new(whole)));
                }
                return;
            }
            ExprKind::Field { class, name, .. } if !self.own.is_empty() && self.held(&own) => {
                let field = |f: &&Field| f.name == *name && f.ty != own;
                if let Some(f) = self.p.classes[class].fields.iter().find(field) {
                    let mut whole = Expr { ty: f.ty.clone(), ..e.clone() };
                    self.expr(&mut whole, params);
                    *e = expr(own, e.line, ExprKind::Cast(Box::new(whole)));
                    return;
                }
            }
            ExprKind::Lambda { params: names, body, .. } => {
                for p in names {
                    p.ty = self.local(&p.name, &p.ty);
                }
                let ret = if let Type::Fn(_, r) = &own { (**r).clone() } else { Type::Any };
                self.returns.push(ret);
                self.stmts(body, params);
                self.returns.pop();
                return;
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject, params);
                self.yields.push(own);
                for arm in arms {
                    arm.guard.iter_mut().for_each(|e| self.expr(e, params));
                    self.stmts(&mut arm.body, params);
                }
                self.yields.pop();
                return;
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                recv.iter_mut().for_each(|e| self.expr(e, params));
                let key = (class.clone(), method.clone());
                let to = params.get(&key).or_else(|| {
                    let owner = self.p.targets(class, method).into_iter().next()?.1;
                    params.get(&(owner, method.clone()))
                });
                self.arguments(args, to, params);
                return;
            }
            ExprKind::New { ctor, args } => {
                let to =
                    if let Type::Class(c, _) = &own { params.get(&(c.clone(), ctor.clone())) } else { None };
                self.arguments(args, to, params);
                return;
            }
            _ => {}
        }
        let mut parts: Vec<*mut Expr> = Vec::new();
        children_mut(e, &mut |e| parts.push(std::ptr::from_mut(e)), &mut |_| {});
        for x in parts {
            // SAFETY: the parts of `e` are apart from one another, and nothing else looks at them.
            self.expr(unsafe { &mut *x }, params);
        }
        match &mut e.kind {
            ExprKind::Cond { t, e, .. } => {
                self.coerce(t, &own);
                self.coerce(e, &own);
            }
            ExprKind::Assign { target, value } => {
                self.coerce(value, &target.ty);
                e.ty = target.ty.clone();
            }
            ExprKind::Items(items) => {
                if let Some(t) = own.parts().first() {
                    items.iter_mut().for_each(|i| self.coerce(i, t));
                }
            }
            ExprKind::Cast(inner) if self.union(&own).is_some() && self.held(&inner.ty) => {
                self.coerce(inner, &own);
                *e = std::mem::replace(inner, nothing());
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                let missing = matches!(l.kind, ExprKind::Null) || matches!(r.kind, ExprKind::Null);
                if !self.own.is_empty() {
                    if !missing {
                        self.same(e);
                    }
                } else if !missing && (self.union(&l.ty).is_some() || self.union(&r.ty).is_some()) {
                    self.same_of_any(e);
                }
            }
            ExprKind::Op(name, args) => {
                let name = name.clone();
                self.operands(&name, args, &own);
            }
            _ => {}
        }
    }

    /// The operands that an operation puts into a container, or looks for there.
    fn operands(&mut self, name: &str, args: &mut [Expr], own: &Type) {
        let inside = |t: &Type, i: usize| t.parts().get(i).cloned();
        let of = args.first().map_or(Type::Null, |a| a.ty.clone());
        let last = args.len().saturating_sub(1);
        match name {
            "list.of" | "set.of" | "stream.of_items" => {
                let Some(t) = inside(own, 0) else { return };
                let items = args.iter_mut().filter(|a| !matches!(a.kind, ExprKind::Items(_)));
                items.for_each(|a| self.coerce(a, &t));
            }
            "list.push" | "array.push" | "list.push_first" | "deque.offer" | "deque.push_back"
            | "deque.push_front" | "deque.offer_front" | "list.insert" | "list.set" | "has"
            | "list.index_of" | "list.last_index_of" | "list.position" | "list.rposition"
            | "list.frequency" | "list.remove" | "deque.remove" | "set.remove" | "array.fill"
            | "list.fill" | "list.push_value" | "set.add" | "opt.or_else" => {
                if let Some(t) = inside(&of, 0) {
                    self.coerce(&mut args[last], &t);
                }
            }
            "opt.some" | "opt.of_nullable" | "list.copies" => {
                if let Some(t) = inside(own, 0) {
                    self.coerce(&mut args[last], &t);
                }
            }
            "map.put" | "map.put_if_absent" | "map.merge" | "map.get_or" => {
                if let (Some(k), Some(v)) = (inside(&of, 0), inside(&of, 1)) {
                    self.coerce(&mut args[1], &k);
                    self.coerce(&mut args[2], &v);
                }
            }
            "map.get"
            | "map.has"
            | "map.remove"
            | "map.has_value"
            | "map.compute_if_absent"
            | "map.compute_if_present"
            | "map.compute" => {
                if let Some(t) = inside(&of, usize::from(name == "map.has_value")) {
                    self.coerce(&mut args[1], &t);
                }
            }
            "map.of" => {
                for (i, a) in args.iter_mut().enumerate() {
                    if let Some(t) = inside(own, i % 2) {
                        self.coerce(a, &t);
                    }
                }
            }
            "equals" => {
                let (a, b) = (args[0].ty.clone(), args[1].ty.clone());
                if self.union(&a).is_some() {
                    self.coerce(&mut args[1], &a);
                } else if self.union(&b).is_some() {
                    self.coerce(&mut args[0], &b);
                }
            }
            "same_value" | "non_null" => self.coerce(&mut args[0], own),
            _ => {}
        }
    }

    /// Makes `e` a value of the type `want`, where that is a family: with the class for its kind.
    fn coerce(&mut self, e: &mut Expr, want: &Type) {
        let Some(u) = self.union(want) else { return self.apart(e, want) };
        if e.ty == *want || !self.held(&e.ty) {
            return;
        }
        if matches!(e.kind, ExprKind::Null) || e.ty == Type::Null && plain(e) {
            *e = expr(want.clone(), e.line, ExprKind::Null);
            return;
        }
        if let Some(other) = self.union(&e.ty) {
            let message = format!("{} where {} goes", self.all[other].class, self.all[u].class);
            return self.error(e.line, message);
        }
        if matches!(e.ty, Type::Any | Type::Null | Type::Void) {
            return self
                .error(e.line, "a value of a kind that is not known, among values of any kind".into());
        }
        let class = self.member(u, &e.ty.clone());
        let of = std::mem::replace(e, nothing());
        let line = of.line;
        let ty = Type::Class(class, Vec::new());
        let missing = !bare(&of.ty).eq(&of.ty) || !of.ty.is_prim();
        let missing = missing
            && !self.f.narrowed.contains(&of.id)
            && self.f.exprs.get(of.id as usize).copied().flatten().is_some_and(|t| self.f.null(t));
        let new =
            |of: Expr| expr(ty.clone(), line, ExprKind::New { ctor: "<init>/1".into(), args: vec![of] });
        *e = if missing { mapped(of, want.clone(), new) } else { new(of) };
    }

    /// Containers have to be made for what they are used for: one that is made for the constants of
    /// an enum has no place for other objects of an interface.
    fn apart(&mut self, e: &Expr, want: &Type) {
        if self.own.is_empty() || e.ty == *want {
            return;
        }
        let mut open = vec![(e.ty.clone(), want.clone())];
        while let Some((is, want)) = open.pop() {
            if self.union(&want).is_some() && !matches!(is, Type::Null | Type::Any) && self.held(&is) {
                return self.error(e.line, "a container of constants where one of any objects goes".into());
            }
            open.extend(parts(&is).into_iter().zip(parts(&want)));
        }
    }

    /// Whether values of the type are equal exactly if they are the same: numbers, texts, and objects
    /// whose class does not say when two of them are equal.
    fn alone_equal(&self, t: &Type) -> bool {
        match t {
            Type::Class(c, _) => {
                let mut below = self.p.classes.keys().filter(|k| self.p.extends(k, c));
                let says = |k: &String| {
                    self.p.classes[k].kind == ClassKind::Record
                        || self.p.implementation(k, "equals/1").is_some()
                };
                self.p.classes.contains_key(c) && !below.any(says)
            }
            t => !object(t),
        }
    }

    /// `value == other` for values of any kind: the member of the family finds out.
    fn same_of_any(&mut self, e: &mut Expr) {
        let line = e.line;
        let ExprKind::Binary { op, l, r } = &e.kind else { return };
        let (op, l, r) = (*op, (**l).clone(), (**r).clone());
        let (any, one, u, after) = match (self.union(&l.ty), self.union(&r.ty)) {
            (Some(a), Some(b)) if a != b => {
                let message = format!("{} compared with {}", self.all[a].class, self.all[b].class);
                return self.error(line, message);
            }
            (Some(u), Some(_)) if looks(&l) && !looks(&r) => (r, l, u, false),
            (Some(u), _) => (l, r, u, true),
            (_, Some(u)) => (r, l, u, false),
            _ => return,
        };
        // Which of the two is evaluated once, before the other one is looked at: `get(key) == first`.
        let once = !looks(&any) && looks(&one);
        if !looks(&any) && !once || !looks(&one) || once && !after && !plain(&one) {
            return self.error(line, "whether an object that has no name is the same as another".into());
        }
        let test = |kind| expr(Type::Bool, line, kind);
        // The only constant of its enum is known by its kind.
        if let ExprKind::Enum { class, .. } = &one.kind
            && self.p.classes[class].constants.len() == 1
        {
            let is = test(ExprKind::Is { e: Box::new(any), class: one.ty.clone() });
            *e = match op {
                BinOp::Eq => is,
                _ => test(ExprKind::Unary { op: UnOp::Not, e: Box::new(is) }),
            };
            return;
        }
        let ty = Type::Class(self.all[u].class.clone(), Vec::new());
        if !self.not_equals.contains(&u) {
            self.by_equals.insert(u);
            let (mut any, mut one) = (any, one);
            self.coerce(&mut any, &ty);
            self.coerce(&mut one, &ty);
            let equal = test(ExprKind::Op("equals".into(), vec![any, one]));
            *e = match op {
                BinOp::Eq => equal,
                _ => test(ExprKind::Unary { op: UnOp::Not, e: Box::new(equal) }),
            };
            return;
        }
        // An object of a known class can only be one of its own kind.
        if object(&one.ty) && self.union(&one.ty).is_none() && one.ty != Type::Any {
            self.met.insert(u);
        } else {
            self.compared.entry(u).or_default().push((self.method.clone(), line));
        }
        let missing = |e: &Expr| {
            !self.f.narrowed.contains(&e.id)
                && self.f.exprs.get(e.id as usize).copied().flatten().is_none_or(|t| self.f.null(t))
        };
        let absent = |e: &Expr| {
            let (l, r) = (Box::new(e.clone()), Box::new(nothing()));
            test(ExprKind::Binary { op: BinOp::Eq, l, r })
        };
        let (gone, other) = (missing(&any), missing(&one));
        let (class, on) = (self.all[u].class.clone(), Some(ty.clone()));
        let subject = once.then(|| any.clone());
        let name = format!("{}#once", hint(&any));
        let any = if once { expr(ty.clone(), line, ExprKind::Local(name.clone())) } else { any };
        let (absent, absent_too) = (absent(&any), other.then(|| absent(&one)));
        let not = crate::tidy::opposite;
        let both = |l: Expr, r: Expr| test(ExprKind::Logic { and: true, l: Box::new(l), r: Box::new(r) });
        let mut given = one;
        self.coerce(&mut given, &ty);
        let same = test(ExprKind::Call {
            class,
            on,
            method: SAME.into(),
            recv: Some(Box::new(any)),
            args: vec![given],
            direct: false,
            targs: Vec::new(),
        });
        // Something that is there is never the same as nothing.
        let same = absent_too.as_ref().map_or(same.clone(), |t| both(not(t), same));
        let once = subject.map(|subject| {
            let arm = |pat, value| {
                let body = vec![Stmt { line, kind: StmtKind::Yield(value) }];
                Arm { pats: vec![pat], guard: None, body }
            };
            let none = absent_too.clone().unwrap_or_else(|| test(ExprKind::Bool(false)));
            let none = gone.then(|| arm(Pat::Null, none));
            let there = arm(Pat::Type { class: ty, bind: Some(name) }, same.clone());
            let arms = none.into_iter().chain([there]).collect();
            test(ExprKind::Match { subject: Box::new(subject), arms })
        });
        let found = match (gone, absent_too) {
            _ if once.is_some() => once.expect("asked for"),
            (true, Some(too)) => {
                test(ExprKind::Cond { c: Box::new(absent), t: Box::new(too), e: Box::new(same) })
            }
            (true, None) => both(not(&absent), same),
            _ => same,
        };
        *e =
            if op == BinOp::Eq { found } else { test(ExprKind::Unary { op: UnOp::Not, e: Box::new(found) }) };
    }

    /// `actor == Season.SPRING`, and `first == second` where both can be constants.
    fn same(&mut self, e: &mut Expr) {
        let line = e.line;
        let ExprKind::Binary { op, l, r } = &e.kind else { return };
        let (op, l, r) = (*op, (**l).clone(), (**r).clone());
        let (left, right) = (self.union(&l.ty).is_some(), self.union(&r.ty).is_some());
        let logic = |and: bool, l: Expr, r: Expr| {
            expr(Type::Bool, line, ExprKind::Logic { and, l: Box::new(l), r: Box::new(r) })
        };
        // Whether `e` is a constant of the enum for which `then` holds.
        let holds = |e: &Expr, class: &Type, name: &str, then: &dyn Fn(Expr) -> Expr| {
            let (e, class) = (Box::new(e.clone()), class.clone());
            if plain(&e) {
                let is = ExprKind::Is { e: e.clone(), class: class.clone() };
                let one = expr(class, line, ExprKind::Cast(e));
                return logic(true, expr(Type::Bool, line, is), then(one));
            }
            let arm = |pat, value| {
                let body = vec![Stmt { line, kind: StmtKind::Yield(value) }];
                Arm { pats: vec![pat], guard: None, body }
            };
            let one = then(expr(class.clone(), line, ExprKind::Local(name.into())));
            let found = arm(Pat::Type { class, bind: Some(name.into()) }, one);
            let other = arm(Pat::Default, expr(Type::Bool, line, ExprKind::Bool(false)));
            expr(Type::Bool, line, ExprKind::Match { subject: e, arms: vec![found, other] })
        };
        let equal = |l: Expr, r: Expr| {
            let kind = ExprKind::Binary { op: BinOp::Eq, l: Box::new(l), r: Box::new(r) };
            expr(Type::Bool, line, kind)
        };
        let found = if left && right {
            let of = self.union(&l.ty).expect("a family");
            let kinds: Vec<Type> = self.all[of].members.iter().map(|m| m.of.clone()).collect();
            let start = equal(l.clone(), r.clone());
            kinds.iter().fold(start, |all, k| {
                let both = holds(&l, k, "this#one", &|a| holds(&r, k, "other#one", &|b| equal(a.clone(), b)));
                logic(false, all, both)
            })
        } else {
            let (any, one) = if left { (&l, &r) } else { (&r, &l) };
            if !(left || right) || !self.held(&one.ty) {
                return;
            }
            holds(any, &one.ty, "one#one", &|e| equal(e, one.clone()))
        };
        if !looks(&l) || !looks(&r) {
            return self.error(line, "whether an object that has no name is the same as another".into());
        }
        *e = if op == BinOp::Eq {
            found
        } else {
            expr(Type::Bool, line, ExprKind::Unary { op: UnOp::Not, e: Box::new(found) })
        };
    }

    /// The class for values of type `t` in a family.
    fn member(&mut self, u: usize, t: &Type) -> String {
        let t = bare(t).clone();
        if let Some(m) = self.all[u].members.iter().find(|m| self.covers(&m.of, &t)) {
            return m.class.clone();
        }
        let mut of = t.clone();
        if let Type::Class(c, _) = &t {
            // One class of the program's own for objects of a family.
            let mut top = c.as_str();
            while let Some(s) = self.p.supers(top).find(|s| self.p.classes.contains_key(*s)) {
                top = self.p.classes.get_key_value(s).expect("asked for").0;
            }
            of = Type::Class(top.to_string(), Vec::new());
        }
        let short = match &of {
            Type::Class(c, _) => self.p.classes.get(c).map_or(c.clone(), |c| c.short.clone()),
            Type::Str => "Text".into(),
            Type::Bool => "Bool".into(),
            Type::Char => "Char".into(),
            Type::I8 | Type::U8 => "Byte".into(),
            Type::I16 => "Short".into(),
            Type::I32 => "Int".into(),
            Type::I64 => "Long".into(),
            Type::F32 => "Float".into(),
            Type::F64 => "Double".into(),
            Type::List(_) => "List".into(),
            Type::Map(..) => "Map".into(),
            Type::Set(_) => "Set".into(),
            Type::Array(_) => "Array".into(),
            other => format!("{other:?}").split('(').next().unwrap_or("Other").to_string(),
        };
        let taken = |s: &str| self.all[u].members.iter().any(|m| m.class.ends_with(&format!(".{s}")));
        let mut name = short.clone();
        let mut n = 2;
        while taken(&name) {
            name = format!("{short}{n}");
            n += 1;
        }
        let class = format!("{}.{name}", self.all[u].class);
        self.all[u].members.push(Member { class: class.clone(), of });
        class
    }

    /// Whether values of a member's type are what a test for `wanted` is after, which says nothing of
    /// what a function takes and gives and what an array holds that can be of any kind.
    fn like(&self, of: &Type, wanted: &Type) -> bool {
        let part = |of: &Type, wanted: &Type| *wanted == Type::Any && !of.is_prim() || self.like(of, wanted);
        match (of, wanted) {
            (Type::Fn(a, r), Type::Fn(b, s)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| part(a, b)) && part(r, s)
            }
            (Type::Array(a), Type::Array(b)) => part(a, b),
            (Type::Class(a, _), Type::Class(b, _)) => self.p.extends(a, b),
            (a, b) => a == b,
        }
    }

    /// Whether something of type `of` can have been made as one of the narrower type `wanted`.
    fn narrows(&self, of: &Type, wanted: &Type) -> bool {
        match (of, wanted) {
            (Type::Any, w) => !w.is_prim(),
            (Type::Array(a), Type::Array(b)) => self.narrows(a, b),
            (Type::Class(a, _), Type::Class(b, _)) => {
                self.p.extends(b, a)
                    || self.p.created.iter().any(|c| self.p.extends(c, a) && self.p.extends(c, b))
            }
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b) && !a.is_prim(),
        }
    }

    /// Whether every value of type `t` is one of type `of`.
    fn covers(&self, of: &Type, t: &Type) -> bool {
        match (of, t) {
            (Type::Class(a, _), Type::Class(b, _)) => self.p.extends(b, a),
            (a, b) => a == b,
        }
    }

    // ---- the classes of the families

    fn declare(&self, out: &mut Closed) {
        let mut place = out.classes.values().map(|c| c.place).max().unwrap_or(0);
        for u in &self.all {
            let mut class = |name: &str, short: &str, kind, supers, fields, source: String| {
                place += 1;
                let c = Class {
                    absent: false,
                    name: name.to_string(),
                    short: short.to_string(),
                    kind,
                    params: Vec::new(),
                    is_abstract: kind == ClassKind::Interface,
                    supers,
                    fields,
                    methods: Vec::new(),
                    constants: Vec::new(),
                    file: String::new(),
                    source: Some(source),
                    place,
                };
                out.classes.insert(name.to_string(), c);
                out.kinds.insert(name.to_string(), (name.to_string(), Vec::new()));
            };
            class(&u.class, &u.class, ClassKind::Interface, Vec::new(), Vec::new(), u.class.clone());
            for m in &u.members {
                let short = m.class.rsplit('.').next().unwrap_or(&m.class);
                let above = vec![Type::Class(u.class.clone(), Vec::new())];
                let field = Field {
                    name: VALUE.into(),
                    ty: m.of.clone(),
                    is_static: false,
                    is_final: true,
                    at: 0,
                    init: None,
                };
                class(&m.class, short, ClassKind::Record, above, vec![field], self.source(&m.of));
            }
            let method = |name: &str, kind, params, ret, body| Method {
                name: name.to_string(),
                short: name.split('/').next().unwrap_or(name).to_string(),
                kind,
                params,
                ret,
                body,
                tparams: Vec::new(),
                tests: Vec::new(),
                line: 0,
            };
            let text = "toString/0";
            let above = method(text, MethodKind::Instance, Vec::new(), Type::Str, None);
            out.methods.insert((u.class.clone(), text.to_string()), above);
            let compared = self.compared.keys().chain(&self.met).any(|c| std::ptr::eq(&self.all[*c], u));
            let whole = Type::Class(u.class.clone(), Vec::new());
            let other = || vec![Param { name: "other".into(), ty: whole.clone() }];
            if compared {
                let above = method(SAME, MethodKind::Instance, other(), Type::Bool, None);
                out.methods.insert((u.class.clone(), SAME.to_string()), above);
            }
            for m in &u.members {
                let own = Type::Class(m.class.clone(), Vec::new());
                let this = expr(own.clone(), 0, ExprKind::This);
                let kind =
                    ExprKind::Field { obj: Box::new(this), class: m.class.clone(), name: VALUE.into() };
                let field = expr(m.of.clone(), 0, kind);
                let stmt = |kind| Stmt { line: 0, kind };
                if compared {
                    let test = |kind| expr(Type::Bool, 0, kind);
                    let given = || Box::new(expr(whole.clone(), 0, ExprKind::Local("other".into())));
                    let is = test(ExprKind::Is { e: given(), class: own.clone() });
                    let cast = Box::new(expr(own.clone(), 0, ExprKind::Cast(given())));
                    let kind = ExprKind::Field { obj: cast, class: m.class.clone(), name: VALUE.into() };
                    let (l, r) = (Box::new(field.clone()), Box::new(expr(m.of.clone(), 0, kind)));
                    let same = test(ExprKind::Binary { op: BinOp::Eq, l, r });
                    let both = ExprKind::Logic { and: true, l: Box::new(is), r: Box::new(same) };
                    let body = Some(vec![stmt(StmtKind::Return(Some(test(both))))]);
                    let is = method(SAME, MethodKind::Instance, other(), Type::Bool, body);
                    out.methods.insert((m.class.clone(), SAME.to_string()), is);
                }
                let shown = expr(Type::Str, 0, ExprKind::Op("text".into(), vec![field.clone()]));
                let body = Some(vec![stmt(StmtKind::Return(Some(shown)))]);
                let shows = method(text, MethodKind::Instance, Vec::new(), Type::Str, body);
                out.methods.insert((m.class.clone(), text.to_string()), shows);
                let given = expr(m.of.clone(), 0, ExprKind::Local(VALUE.into()));
                let kind = ExprKind::Assign { target: Box::new(field), value: Box::new(given) };
                let set = expr(m.of.clone(), 0, kind);
                let body = Some(vec![stmt(StmtKind::Expr(set))]);
                let params = vec![Param { name: VALUE.into(), ty: m.of.clone() }];
                let ctor = method("<init>/1", MethodKind::Ctor, params, own, body);
                out.methods.insert((m.class.clone(), "<init>/1".to_string()), ctor);
                if !self.unmade.contains(&m.class) {
                    out.created.insert(m.class.clone());
                }
            }
        }
        out.settle();
    }

    /// What the program's own language calls the class of such values.
    fn source(&self, t: &Type) -> String {
        match t {
            Type::Class(c, _) => c.clone(),
            t => self.p.names.get(&format!("{t:?}")).cloned().unwrap_or_default(),
        }
    }
}

/// Whether the values of the type are objects of their own: numbers and texts are none here.
fn object(t: &Type) -> bool {
    !t.is_prim() && !matches!(t, Type::Str | Type::Boxed(_) | Type::Fn(..))
}

/// The types directly in `t`, as [`Facts`] has them.
fn parts(t: &Type) -> Vec<Type> {
    match t {
        Type::Fn(p, r) => p.iter().cloned().chain([(**r).clone()]).collect(),
        t => t.parts(),
    }
}

/// The shape that values of a container's type have.
pub fn shape_like(t: &Type, s: &Shape) -> bool {
    matches!(
        (t, s),
        (Type::Array(_), Shape::Array)
            | (Type::List(_) | Type::Deque(_), Shape::List | Shape::Deque)
            | (Type::Set(_), Shape::Set)
            | (Type::Map(..), Shape::Map)
            | (Type::Entry(..), Shape::Entry)
            | (Type::Opt(_), Shape::Opt)
            | (Type::Iter(_), Shape::Iter)
            | (Type::Stream(_), Shape::Stream)
            | (Type::Collector(..), Shape::Collector)
            | (Type::Fn(..), Shape::Fn)
    )
}

/// Rewrites the tests of what such a value is, and the uses of it as what it is.
struct Tests<'a> {
    u: Unions<'a>,
    /// Statements that go before the one at hand.
    first: Vec<Stmt>,
    fresh: u32,
    /// Something in the program catches the failure of a cast.
    caught: bool,
    /// The fields that are of a family.
    fields: HashMap<(String, String), usize>,
}

impl Tests<'_> {
    /// `o instanceof Double d` gives the value a name of the kind it is found to be. The name goes,
    /// and what reads it reads the value in `o`, where nothing changes `o`. Gives the names that went,
    /// each with the class of the family for the kind.
    fn names(&mut self, body: &mut Vec<Stmt>) -> Vec<(String, String)> {
        let mut names: HashMap<String, (Expr, Type)> = HashMap::new();
        let mut others: Vec<String> = Vec::new();
        let u = &self.u;
        let named = |e: &Expr| -> Option<(String, Expr, Type)> {
            let ExprKind::Is { e: of, class } = &e.kind else { return None };
            let ExprKind::Assign { target, value } = &of.kind else { return None };
            let ExprKind::Local(n) = &target.kind else { return None };
            u.union(&value.ty).filter(|_| u.held(class))?;
            Some((n.clone(), (**value).clone(), class.clone()))
        };
        walk(
            body,
            &mut |e| {
                if let Some((n, value, class)) = named(e) {
                    let again = names.insert(n.clone(), (value.clone(), class)).is_some();
                    let steady = matches!(&value.kind, ExprKind::Local(o)
                        if !crate::specialize::assigns(body, o) || others.contains(o));
                    if again || !steady {
                        others.push(n);
                    }
                }
            },
            &mut |_| {},
        );
        names.retain(|n, _| !others.contains(n));
        if names.is_empty() {
            return Vec::new();
        }
        rewrite_stmts(body, &mut |e| match &mut e.kind {
            ExprKind::Is { e: of, .. } => {
                if let ExprKind::Assign { target, value } = &mut of.kind
                    && matches!(&target.kind, ExprKind::Cast(_))
                {
                    **of = std::mem::replace(&mut **value, nothing());
                }
            }
            ExprKind::Local(n) => {
                if let Some((of, class)) = names.get(n) {
                    let ty = if e.ty.is_prim() { e.ty.clone() } else { class.clone() };
                    *e = expr(ty, e.line, ExprKind::Cast(Box::new(of.clone())));
                }
            }
            _ => {}
        });
        fn unnamed(body: &mut Vec<Stmt>, names: &HashMap<String, (Expr, Type)>) {
            body.retain(|s| !matches!(&s.kind, StmtKind::Let { name, .. } if names.contains_key(name)));
            for s in body {
                match &mut s.kind {
                    StmtKind::If { t, e, .. } => {
                        unnamed(t, names);
                        unnamed(e, names);
                    }
                    StmtKind::Loop { body, .. }
                    | StmtKind::Each { body, .. }
                    | StmtKind::Block(body)
                    | StmtKind::Labeled { body, .. } => unnamed(body, names),
                    StmtKind::Try { body, catches, last, .. } => {
                        unnamed(body, names);
                        catches.iter_mut().for_each(|c| unnamed(&mut c.body, names));
                        unnamed(last, names);
                    }
                    _ => {}
                }
            }
        }
        unnamed(body, &names);
        let mut gone: Vec<_> = names.into_iter().collect();
        gone.sort_by(|(a, _), (b, _)| a.cmp(b));
        let class = |(name, (of, class)): (String, (Expr, Type))| {
            let family = self.u.union(&of.ty)?;
            Some((self.u.member(family, &class), name.split('#').next()?.to_string()))
        };
        gone.into_iter().filter_map(class).collect()
    }

    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        let mut out = Vec::with_capacity(body.len());
        for mut s in std::mem::take(body) {
            let outer = std::mem::take(&mut self.first);
            self.stmt(&mut s);
            out.extend(std::mem::replace(&mut self.first, outer));
            out.push(s);
        }
        *body = out;
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { init, .. } => init.iter_mut().for_each(|e| self.expr(e, true)),
            StmtKind::Return(e) => e.iter_mut().for_each(|e| self.expr(e, true)),
            StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => self.expr(e, true),
            StmtKind::If { c, t, e } => {
                self.expr(c, true);
                self.stmts(t);
                self.stmts(e);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                cond.iter_mut().for_each(|e| self.expr(e, false));
                self.stmts(body);
                self.stmts(update);
            }
            StmtKind::Each { over, body, .. } => {
                self.expr(over, true);
                self.stmts(body);
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.stmts(body),
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    self.expr(&mut r.init, false);
                    self.expr(&mut r.close, false);
                }
                self.stmts(body);
                catches.iter_mut().for_each(|c| self.stmts(&mut c.body));
                self.stmts(last);
            }
            StmtKind::Construct { args, .. } => args.iter_mut().for_each(|e| self.expr(e, false)),
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
        }
    }

    /// `first`: the expression is always evaluated, and nothing with an effect runs before it in
    /// its statement.
    fn expr(&mut self, e: &mut Expr, first: bool) {
        self.converted(e);
        match &mut e.kind {
            ExprKind::Logic { l, r, .. } => {
                self.expr(l, first);
                self.expr(r, false);
            }
            ExprKind::Cond { c, t, e } => {
                self.expr(c, first);
                self.expr(t, false);
                self.expr(e, false);
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject, first);
                for arm in arms {
                    let u = self.u.union(&subject.ty);
                    arm.pats.iter_mut().for_each(|p| self.pattern(p, u, subject.line));
                    arm.guard.iter_mut().for_each(|e| self.expr(e, false));
                    self.stmts(&mut arm.body);
                }
            }
            _ => {
                let mut parts: Vec<*mut Expr> = Vec::new();
                let mut bodies: Vec<*mut Vec<Stmt>> = Vec::new();
                children_mut(e, &mut |e| parts.push(std::ptr::from_mut(e)), &mut |b| {
                    bodies.push(std::ptr::from_mut(b))
                });
                let mut first = first;
                for x in parts {
                    // SAFETY: the parts of `e` are apart from one another, and nothing else looks at them.
                    let x = unsafe { &mut *x };
                    self.expr(x, first);
                    first &= calm(x);
                }
                for b in bodies {
                    // SAFETY: as above.
                    self.stmts(unsafe { &mut *b });
                }
            }
        }
        let line = e.line;
        match &mut e.kind {
            ExprKind::Is { e: of, class } => {
                let tested = if let ExprKind::Assign { value, .. } = &of.kind { &value.ty } else { &of.ty };
                if self.u.union(tested).is_some() && !self.u.held(class) {
                    return;
                }
                let mut named = None;
                if let ExprKind::Assign { target, value } = &mut of.kind
                    && self.u.union(&value.ty).is_some()
                {
                    // `x instanceof Integer n`, where something else gives `n` another value.
                    named = Some(std::mem::replace(&mut **target, nothing()));
                    **of = std::mem::replace(&mut **value, nothing());
                }
                let Some(u) = self.u.union(&of.ty) else { return };
                let class = class.clone();
                let mut of = std::mem::replace(&mut **of, nothing());
                let mut found = None;
                if named.is_some() && !plain(&of) {
                    // What is tested and then named is looked for once.
                    let local = self.local(&of);
                    let ExprKind::Local(name) = &local.kind else { return };
                    let (name, ty) = (name.clone(), of.ty.clone());
                    let value = std::mem::replace(&mut of, local.clone());
                    let mut init = Some(value);
                    if !first {
                        let set = ExprKind::Assign {
                            target: Box::new(local),
                            value: Box::new(init.take().unwrap_or_else(nothing)),
                        };
                        let set = vec![expr(ty.clone(), line, set)];
                        found = Some(expr(Type::Bool, line, ExprKind::Op("done".into(), set)));
                    }
                    self.first.push(Stmt { line, kind: StmtKind::Let { name, ty, init } });
                }
                let value = named.is_some().then(|| of.clone());
                e.kind = self.is(of, u, &class, line);
                if let (Some(target), Some(value)) = (named, value) {
                    let ty = target.ty.clone();
                    let mut there = expr(ty.clone(), line, ExprKind::Null);
                    self.cast(&mut there, value, u, None);
                    let set = ExprKind::Assign { target: Box::new(target), value: Box::new(there) };
                    let done = ExprKind::Op("done".into(), vec![expr(ty, line, set)]);
                    let test = expr(Type::Bool, line, std::mem::replace(&mut e.kind, ExprKind::Null));
                    let done = expr(Type::Bool, line, done);
                    e.kind = ExprKind::Logic { and: true, l: Box::new(test), r: Box::new(done) };
                }
                if let Some(found) = found {
                    let test = expr(Type::Bool, line, std::mem::replace(&mut e.kind, ExprKind::Null));
                    e.kind = ExprKind::Logic { and: true, l: Box::new(found), r: Box::new(test) };
                }
            }
            // `(int) value`: what is missing fails here.
            ExprKind::Cast(of)
                if e.ty.is_prim() && matches!(&of.kind, ExprKind::Op(n, _) if n == "null.map") =>
            {
                let ExprKind::Op(_, args) = &mut of.kind else { return };
                let (Some(function), Some(value)) = (args.pop(), args.pop()) else { return };
                let ExprKind::Lambda { params, mut body, .. } = function.kind else { return };
                let there = expr(value.ty.clone(), line, ExprKind::Op("non_null".into(), vec![value]));
                let Some(Stmt { kind: StmtKind::Return(Some(mut inside)), .. }) = body.pop() else { return };
                let mut there = Some(there);
                rewrite(&mut inside, &mut |x| {
                    if matches!(&x.kind, ExprKind::Local(n) if *n == params[0].name)
                        && let Some(t) = there.take()
                    {
                        *x = t;
                    }
                });
                **of = inside;
            }
            ExprKind::Cast(of) => {
                let Some(u) = self.u.union(&of.ty) else { return };
                if of.ty != e.ty && !self.u.held(&e.ty) {
                    return;
                }
                if of.ty == e.ty {
                    *e = std::mem::replace(&mut **of, nothing());
                    return;
                }
                let of = std::mem::replace(&mut **of, nothing());
                self.cast(e, of, u, Some(first));
            }
            _ => {}
        }
    }

    /// `number.intValue()` of a value of any kind: what each kind of number makes of it.
    fn converted(&self, e: &mut Expr) {
        let ExprKind::Op(op, args) = &mut e.kind else { return };
        let ("num.to_i8" | "num.to_i16" | "num.to_i32" | "num.to_i64" | "num.to_f32" | "num.to_f64", [of]) =
            (op.as_str(), &mut args[..])
        else {
            return;
        };
        let Some(u) = self.u.union(&of.ty) else { return };
        let line = e.line;
        let numbers = Type::Class("Number".into(), Vec::new());
        let arms = self.matching(u, &numbers).into_iter().map(|(_, class, _)| {
            let value = expr(class.clone(), line, ExprKind::Local("number#one".into()));
            let value = expr(e.ty.clone(), line, ExprKind::Op(op.clone(), vec![value]));
            let body = vec![Stmt { line, kind: StmtKind::Yield(value) }];
            Arm { pats: vec![Pat::Type { class, bind: Some("number#one".into()) }], guard: None, body }
        });
        let arms = arms.collect();
        e.kind = ExprKind::Match { subject: Box::new(std::mem::replace(of, nothing())), arms };
    }

    /// The members of a family that `class` says something of, and whether it is all of the member.
    fn matching(&self, u: usize, class: &Type) -> Vec<(String, Type, bool)> {
        let class = bare(class);
        let members = self.u.all[u].members.iter();
        members
            .filter_map(|m| {
                let whole = match (&m.of, class) {
                    (a, b) if b.tests_numbers() => {
                        if !bare(a).is_number() {
                            return None;
                        }
                        true
                    }
                    (Type::Class(a, _), Type::Class(b, _)) => {
                        if self.u.p.extends(a, b) {
                            true
                        } else if self.u.p.made(a).any(|c| self.u.p.extends(c, b)) {
                            false
                        } else {
                            return None;
                        }
                    }
                    (a, b) if self.u.like(a, b) => true,
                    (Type::List(_), Type::List(_))
                    | (Type::Deque(_), Type::Deque(_))
                    | (Type::Set(_), Type::Set(_))
                    | (Type::Map(..), Type::Map(..)) => true,
                    _ => return None,
                };
                Some((m.class.clone(), m.of.clone(), whole))
            })
            .collect()
    }

    fn is(&mut self, of: Expr, u: usize, class: &Type, line: u32) -> ExprKind {
        if *class == Type::Any {
            self.u.error(line, "a test for a class that has values of many kinds".into());
        }
        let found = self.matching(u, class);
        let narrows = |m: &Member| {
            matches!((&m.of, class), (Type::Array(_), Type::Array(_)))
                && !found.iter().any(|(class, ..)| *class == m.class)
                && self.u.narrows(&m.of, class)
        };
        if self.u.all[u].members.iter().any(narrows) {
            let what = "whether an array was made for elements of a narrower kind";
            self.u.error(line, what.into());
        }
        if !plain(&of) && !matches!(&found[..], [(_, _, true)]) {
            let answer = |pats, is| {
                let value = expr(Type::Bool, line, ExprKind::Bool(is));
                Arm { pats, guard: None, body: vec![Stmt { line, kind: StmtKind::Yield(value) }] }
            };
            let kinds = found.into_iter().map(|(member, _, whole)| {
                let ty = Type::Class(member, Vec::new());
                if whole {
                    return Pat::Type { class: ty, bind: None };
                }
                let inside = Pat::Type { class: class.clone(), bind: None };
                Pat::Record { class: ty, fields: vec![VALUE.into()], subs: vec![inside] }
            });
            let kinds: Vec<Pat> = kinds.collect();
            let mut arms = Vec::new();
            if !kinds.is_empty() {
                arms.push(answer(kinds, true));
            }
            arms.push(answer(vec![Pat::Null, Pat::Default], false));
            return ExprKind::Match { subject: Box::new(of), arms };
        }
        let one = |of: Expr, (member, inner, whole): (String, Type, bool)| {
            let ty = Type::Class(member.clone(), Vec::new());
            let is = |e: Expr, class: Type| expr(Type::Bool, line, ExprKind::Is { e: Box::new(e), class });
            let test = is(of.clone(), ty.clone());
            if whole {
                return test;
            }
            let cast = expr(ty, line, ExprKind::Cast(Box::new(of)));
            let kind = ExprKind::Field { obj: Box::new(cast), class: member, name: VALUE.into() };
            let more = is(expr(inner, line, kind), class.clone());
            expr(Type::Bool, line, ExprKind::Logic { and: true, l: Box::new(test), r: Box::new(more) })
        };
        let tests = found.into_iter().map(|m| one(of.clone(), m));
        let any = tests.reduce(|l, r| {
            expr(Type::Bool, line, ExprKind::Logic { and: false, l: Box::new(l), r: Box::new(r) })
        });
        any.map_or(ExprKind::Bool(false), |e| e.kind)
    }

    /// A new local for a value that is needed twice.
    fn local(&mut self, of: &Expr) -> Expr {
        self.fresh += 1;
        let name = format!("{}#cast{}", hint(of), self.fresh);
        expr(of.ty.clone(), of.line, ExprKind::Local(name))
    }

    /// Makes `e` the value in `of` as one of the type that `e` has. `first` says whether nothing with an
    /// effect runs before it in its statement; it is `None` for a value that was tested to be one.
    fn cast(&mut self, e: &mut Expr, mut of: Expr, u: usize, first: Option<bool>) {
        let line = e.line;
        let mut found = self.matching(u, &e.ty);
        if found.is_empty() {
            // No value of the family is one: it is missing, or the cast fails.
            let class = self.u.member(u, &e.ty.clone());
            self.u.unmade.push(class);
            found = self.matching(u, &e.ty);
        }
        let missing = first.is_some()
            && !self.u.f.narrowed.contains(&of.id)
            && self.u.f.exprs.get(of.id as usize).copied().flatten().is_none_or(|t| self.u.f.null(t));
        let twice = self.caught && missing && !e.ty.is_prim() && !plain(&of);
        if found.len() != 1 || twice && first != Some(true) {
            let to = e.ty.clone();
            let yields = |e: Expr| vec![Stmt { line, kind: StmtKind::Yield(e) }];
            let mut arms = Vec::new();
            if missing && !to.is_prim() {
                let null = expr(to.clone(), line, ExprKind::Null);
                arms.push(Arm { pats: vec![Pat::Null], guard: None, body: yields(null) });
            }
            for (i, (member, inner, whole)) in found.into_iter().enumerate() {
                let name = format!("{}#kind{i}", hint(&of));
                let class = Type::Class(member.clone(), Vec::new());
                let one = expr(class.clone(), line, ExprKind::Local(name.clone()));
                let kind = ExprKind::Field { obj: Box::new(one), class: member, name: VALUE.into() };
                let value = expr(inner, line, kind);
                let value =
                    if whole { value } else { expr(to.clone(), line, ExprKind::Cast(Box::new(value))) };
                let pats = vec![Pat::Type { class, bind: Some(name) }];
                arms.push(Arm { pats, guard: None, body: yields(value) });
            }
            *e = expr(to, line, ExprKind::Match { subject: Box::new(of), arms });
            return;
        }
        if twice {
            let local = self.local(&of);
            let ExprKind::Local(name) = &local.kind else { return };
            let (name, ty) = (name.clone(), of.ty.clone());
            let init = std::mem::replace(&mut of, local);
            self.first.push(Stmt { line, kind: StmtKind::Let { name, ty, init: Some(init) } });
        }
        let Some((member, inner, whole)) = found.pop() else { return };
        let to = e.ty.clone();
        let boxed = !to.is_prim();
        let value = |of: Expr| {
            let cast = expr(Type::Class(member.clone(), Vec::new()), line, ExprKind::Cast(Box::new(of)));
            let kind = ExprKind::Field { obj: Box::new(cast), class: member, name: VALUE.into() };
            let value = expr(inner, line, kind);
            if whole { value } else { expr(to.clone(), line, ExprKind::Cast(Box::new(value))) }
        };
        *e = if !(missing && boxed) {
            value(of)
        } else if self.caught {
            let null = |ty: Type| Box::new(expr(ty, line, ExprKind::Null));
            let kind = ExprKind::Binary { op: BinOp::Eq, l: Box::new(of.clone()), r: null(Type::Null) };
            let c = Box::new(expr(Type::Bool, line, kind));
            let kind = ExprKind::Cond { c, t: null(to.clone()), e: Box::new(value(of)) };
            expr(to.clone(), line, kind)
        } else {
            mapped(of, to.clone(), value)
        };
    }

    fn pattern(&mut self, p: &mut Pat, u: Option<usize>, line: u32) {
        if let Pat::Record { class: Type::Class(c, _), fields, subs } = p {
            for (f, sub) in fields.iter().zip(subs) {
                let owner = self.u.p.declaring(c, f).unwrap_or(c).to_string();
                self.pattern(sub, self.fields.get(&(owner, f.clone())).copied(), line);
            }
        }
        let Some(u) = u else { return };
        if let Pat::Type { class: class @ Type::Any, .. } = p {
            *class = Type::Class(self.u.all[u].class.clone(), Vec::new());
            return;
        }
        let class = match p {
            Pat::Default | Pat::Null => return,
            Pat::Type { class, .. } | Pat::Record { class, .. } => class.clone(),
            Pat::Const(e) => e.ty.clone(),
        };
        let found = self.matching(u, &class);
        let [(member, _, _)] = &found[..] else {
            // An arm for a kind that nothing gives the place stays, and is never taken.
            if found.is_empty() && class != Type::Any {
                return;
            }
            return self.u.error(line, format!("a pattern of the type {class:?} for a value of any kind"));
        };
        let member = Type::Class(member.clone(), Vec::new());
        let inner = std::mem::replace(p, Pat::Null);
        *p = Pat::Record { class: member, fields: vec![VALUE.into()], subs: vec![inner] };
    }
}

/// A name for a value that has none.
fn hint(e: &Expr) -> &'static str {
    match &e.kind {
        ExprKind::Op(name, _) if name.starts_with("map.") => "found",
        _ => "it",
    }
}

/// Whether the expression only looks something up, so that it is the same the second time.
fn looks(e: &Expr) -> bool {
    let mut found = true;
    let mut see = |e: &Expr| {
        found &= match &e.kind {
            ExprKind::Index { .. } | ExprKind::Cast(_) => true,
            ExprKind::Op(name, _) => matches!(name.as_str(), "list.get" | "map.get" | "len" | "array.len"),
            ExprKind::Field { .. } => true,
            _ => crate::infer::pure(e),
        }
    };
    walk_expr(e, &mut see, &mut |_| {});
    found
}

/// Whether the expression has no effect and cannot fail.
fn calm(e: &Expr) -> bool {
    let mut calm = true;
    walk_expr(
        e,
        &mut |e| {
            calm &= match &e.kind {
                ExprKind::Null
                | ExprKind::Bool(_)
                | ExprKind::Int(_)
                | ExprKind::Float(_)
                | ExprKind::Char(_)
                | ExprKind::Str(_)
                | ExprKind::Local(_)
                | ExprKind::This
                | ExprKind::Static { .. }
                | ExprKind::Enum { .. }
                | ExprKind::Lambda { .. } => true,
                ExprKind::Op(name, _) => matches!(name.as_str(), "map.get" | "map.has" | "len" | "is_empty"),
                _ => false,
            }
        },
        &mut |_| {},
    );
    calm
}
