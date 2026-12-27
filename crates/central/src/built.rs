//! Builders, which languages without named arguments have so that a call can say what it gives:
//! `Book.builder().title("Emma").price(3).build()`. Rust has a word for that, the struct itself:
//! `Book { title: "Emma", price: 3, .. }`.
//!
//! A chain of calls that starts with a new builder, sets some of its fields and ends with what is
//! built from them is one `new` of that, by a constructor that takes what the chain sets, in the
//! chain's order, and gives the rest what the builder starts with. The same goes for a chain that
//! starts with what a whole object has: `book.toBuilder().price(4).build()`.
//!
//! Where a builder does more than to set fields, or any other object gives itself back so that the next
//! call can follow, the chain is a step at a time, `builder.stop("Mill"); builder.fare(3);`, and there is
//! no second name for the object that would have to be told from the first.

use crate::dissolve::{Numbers, each_list};
use crate::generate::same_value;
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns, declared};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// Writes the chains as what they build, and says whether there was one.
pub fn build(p: &mut Closed) -> bool {
    let builders: HashSet<String> = p.classes.keys().filter(|c| is_builder(p, c)).cloned().collect();
    let mut numbers = Numbers::take(p);
    let mut ctors: BTreeMap<MethodKey, Ctor> = BTreeMap::new();
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    let mut changed = false;
    for k in keys {
        if builders.is_empty() || builders.contains(&k.0) {
            continue;
        }
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        rewrite_stmts(&mut body, &mut |e| {
            let mut made = Made { p, builders: &builders, numbers: &mut numbers, ctors: &mut ctors };
            if let Some(new) = made.whole(e) {
                *e = new;
                changed = true;
            }
        });
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    // A chain that is left is a step at a time, where there is a name for the builder.
    let fluent = fluent(p);
    for k in p.methods.keys().cloned().collect::<Vec<_>>() {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        each_list(&mut body, &mut |list| {
            let mut out = Vec::with_capacity(list.len());
            for s in std::mem::take(list) {
                changed |= stepwise(p, &fluent, &mut numbers, s, &mut out);
            }
            *list = out;
        });
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
    let mut statics = std::mem::take(&mut p.statics);
    for init in statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut |e| {
            let mut made = Made { p, builders: &builders, numbers: &mut numbers, ctors: &mut ctors };
            if let Some(new) = made.whole(e) {
                *e = new;
                changed = true;
            }
        });
    }
    p.statics = statics;
    numbers.give_back(p);
    p.methods.extend(ctors.into_iter().map(|(k, c)| (k, c.method)));
    changed
}

/// The methods that give back the object they are asked of, whatever they do; also by asking it
/// for another such method.
pub fn fluent(p: &Closed) -> HashSet<MethodKey> {
    let mut out: HashSet<MethodKey> = p
        .methods
        .iter()
        .filter(|(k, m)| {
            let last = m.body.as_deref().unwrap_or_default().last();
            m.kind == MethodKind::Instance
                && matches!(last, Some(Stmt { kind: StmtKind::Return(Some(_)), .. }))
                && p.targets(&k.0, &k.1).iter().all(|t| t.1 == k.0)
        })
        .map(|(k, _)| k.clone())
        .collect();
    loop {
        let itself = |k: &MethodKey| {
            let body = p.methods[k].body.as_deref().unwrap_or_default();
            let fits = |e: &Option<Expr>| e.as_ref().is_some_and(|e| gives_this(p, &out, e));
            body.iter().all(|s| returns(s, &fits))
        };
        let still: HashSet<MethodKey> = out.iter().filter(|k| itself(k)).cloned().collect();
        if still.len() == out.len() {
            return out;
        }
        out = still;
    }
}

/// Whether all that the method returns in the statement fits; what its functions return is theirs.
fn returns(s: &Stmt, fits: &dyn Fn(&Option<Expr>) -> bool) -> bool {
    fn within(e: &Expr, fits: &dyn Fn(&Option<Expr>) -> bool) -> bool {
        let mut all = true;
        if !matches!(e.kind, ExprKind::Lambda { .. }) {
            parts(e, &mut |x| match x {
                Part::Expr(e) => all &= within(e, fits),
                Part::Stmt(s) => all &= returns(s, fits),
            });
        }
        all
    }
    let mut all = if let StmtKind::Return(e) = &s.kind { fits(e) } else { true };
    stmt_parts(s, &mut |x| match x {
        Part::Expr(e) => all &= within(e, fits),
        Part::Stmt(s) => all &= returns(s, fits),
    });
    all
}

/// Whether the expression is the object itself, with methods that give it back asked of it.
fn gives_this(p: &Closed, fluent: &HashSet<MethodKey>, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::This => true,
        ExprKind::Cast(e) => gives_this(p, fluent, e),
        ExprKind::Call { class, method, recv: Some(recv), .. } => {
            gives_this(p, fluent, recv)
                && p.implementation(class, method).is_some_and(|c| fluent.contains(&(c, method.clone())))
        }
        _ => false,
    }
}

/// Puts the statement into `out`, with the calls of a chain in it before it: `b.name(n).cost(c)` as
/// `b.name(n); b.cost(c)`.
fn stepwise(
    p: &Closed,
    fluent: &HashSet<MethodKey>,
    numbers: &mut Numbers,
    mut s: Stmt,
    out: &mut Vec<Stmt>,
) -> bool {
    let line = s.line;
    let alone = matches!(&s.kind, StmtKind::Expr(e) if !matches!(e.kind, ExprKind::Assign { .. }));
    let named = match &s.kind {
        StmtKind::Let { name, ty: Type::Class(..), .. } => Some(name.clone()),
        _ => None,
    };
    let chain = match &mut s.kind {
        StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => e,
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if pure(target) => value,
        StmtKind::Expr(e)
        | StmtKind::Throw(e)
        | StmtKind::If { c: e, .. }
        | StmtKind::Each { over: e, .. } => e,
        _ => {
            out.push(s);
            return false;
        }
    };
    let gives = |e: &Expr| {
        let ExprKind::Call { class, method, recv: Some(_), .. } = &e.kind else { return false };
        p.implementation(class, method).is_some_and(|c| fluent.contains(&(c, method.clone())))
    };
    let asked = |e: &Expr| matches!(&e.kind, ExprKind::Call { recv: Some(recv), .. } if gives(recv));
    let mut chain = chain;
    let mut nested = false;
    while !gives(chain) && !asked(chain) && first_part(chain).is_some() {
        chain = first_part(chain).expect("it was there");
        nested = true;
    }
    // The object is asked for something else in the end, or is what the chain is for.
    let whole = gives(chain);
    let (alone, named) = (alone && !nested, named.filter(|_| whole && !nested));
    let at = match &mut chain.kind {
        ExprKind::Call { recv: Some(recv), .. } if !whole => &mut **recv,
        _ => chain,
    };
    let mut calls = Vec::new();
    let mut base = at.clone();
    while gives(&base) {
        let ExprKind::Call { recv, .. } = &mut base.kind else { unreachable!("it gives an object") };
        let next = std::mem::replace(
            &mut **recv.as_mut().expect("an object"),
            Expr { kind: ExprKind::Null, ..at.clone() },
        );
        calls.push(std::mem::replace(&mut base, next));
    }
    calls.reverse();
    if calls.is_empty() || alone && whole && calls.len() == 1 {
        out.push(s);
        return false;
    }
    let new = matches!(base.kind, ExprKind::New { .. } | ExprKind::Call { .. });
    let object = match &base.kind {
        ExprKind::Local(_) | ExprKind::This => base.clone(),
        _ if new => {
            let Type::Class(class, _) = &base.ty else {
                out.push(s);
                return false;
            };
            // What the statement gives a name to anyway needs no other one.
            let short = crate::generate::snake(&p.classes[class].short);
            let name = named.clone().unwrap_or_else(|| numbers.name(&short));
            Expr { kind: ExprKind::Local(name), ..base.clone() }
        }
        _ => {
            out.push(s);
            return false;
        }
    };
    let itself = |numbers: &mut Numbers| Expr { id: numbers.id(), ..object.clone() };
    if new {
        let ExprKind::Local(name) = &object.kind else { unreachable!("it was given a name") };
        let kind = StmtKind::Let { name: name.clone(), ty: base.ty.clone(), init: Some(base) };
        out.push(Stmt { line, kind });
    }
    if !(alone && whole) && !(new && named.is_some()) {
        *at = itself(numbers);
    }
    for mut call in calls {
        if let ExprKind::Call { recv, .. } = &mut call.kind {
            *recv = Some(Box::new(itself(numbers)));
        }
        out.push(Stmt { line: call.line, kind: StmtKind::Expr(call) });
    }
    // `b = b.name(n)`
    let same = |s: &Stmt| {
        matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if matches!((&target.kind, &value.kind), (ExprKind::Local(a), ExprKind::Local(b)) if a == b))
    };
    if !(alone && whole) && !(new && named.is_some()) && !same(&s) {
        out.push(s);
    }
    true
}

/// The part of the expression that is worked out before all others that do or ask something.
fn first_part(e: &mut Expr) -> Option<&mut Expr> {
    let settled = |e: &Expr| matches!(e.kind, ExprKind::Local(_) | ExprKind::This) || constant(e);
    match &mut e.kind {
        ExprKind::Call { recv: Some(recv), .. } if !settled(recv) => Some(recv),
        ExprKind::Call { args, .. }
        | ExprKind::New { args, .. }
        | ExprKind::Op(_, args)
        | ExprKind::Concat(args)
        | ExprKind::NewArray(args)
        | ExprKind::Items(args) => args.iter_mut().find(|e| !settled(e)),
        ExprKind::Field { obj, .. } => Some(obj),
        ExprKind::Binary { l, r, .. } => Some(if settled(l) { r } else { l }),
        ExprKind::Logic { l, .. } => Some(l),
        ExprKind::Cond { c, .. } => Some(c),
        ExprKind::Cast(e) | ExprKind::Unary { e, .. } | ExprKind::Is { e, .. } => Some(e),
        _ => None,
    }
}

/// Whether objects of the class are only there to be asked for another: their own methods set
/// fields and give the object back.
fn is_builder(p: &Closed, class: &str) -> bool {
    let c = &p.classes[class];
    c.kind == ClassKind::Class
        && p.created.contains(class)
        && p.supers(class).all(|s| !p.classes.contains_key(s))
        && p.created.iter().filter(|c| p.extends(c, class)).count() == 1
        && p.methods.iter().any(|(k, m)| k.0 == class && setter(m).is_some())
}

/// What a method that gives its object back sets: the fields and their values.
fn setter(m: &Method) -> Option<Vec<(&str, &Expr)>> {
    let (last, sets) = m.body.as_deref()?.split_last()?;
    if m.kind != MethodKind::Instance
        || sets.is_empty()
        || !matches!(&last.kind, StmtKind::Return(Some(Expr { kind: ExprKind::This, .. })))
    {
        return None;
    }
    sets.iter().map(own_field).collect()
}

/// `this.name = value`, where the value has nothing to do with the object.
fn own_field(s: &Stmt) -> Option<(&str, &Expr)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    let ExprKind::Field { obj, name, .. } = &target.kind else { return None };
    (matches!(obj.kind, ExprKind::This) && !asks_this(value)).then_some((name, value))
}

fn asks_this(e: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= matches!(e.kind, ExprKind::This), &mut |_| {});
    found
}

/// What the fields of a builder have, after a part of a chain.
#[derive(Clone)]
struct State {
    class: String,
    /// What the fields have that nothing has set.
    first: HashMap<String, Expr>,
    /// The others, in the order in which they got their values.
    set: Vec<(String, Expr)>,
    /// The whole object that the chain starts with.
    base: Option<Expr>,
    /// The fields that have what a field of that object has, and which.
    kept: Vec<(String, String)>,
}

/// A constructor for what a chain sets.
struct Ctor {
    method: Method,
    /// What it gives the parameters of the one it is made from that it does not have.
    fixed: Vec<(usize, Expr)>,
    /// What it takes from the object that it is given, as in [`State`].
    kept: Vec<(String, String)>,
}

struct Made<'a> {
    p: &'a Closed,
    builders: &'a HashSet<String>,
    numbers: &'a mut Numbers,
    ctors: &'a mut BTreeMap<MethodKey, Ctor>,
}

impl Made<'_> {
    /// The object that a whole chain makes.
    fn whole(&mut self, e: &Expr) -> Option<Expr> {
        let ExprKind::Call { class, method, recv: Some(recv), args, .. } = &e.kind else { return None };
        if !self.builders.contains(class) || !args.is_empty() {
            return None;
        }
        let key = (self.p.implementation(class, method)?, method.clone());
        let m = self.p.methods.get(&key)?;
        if setter(m).is_some() {
            return None;
        }
        let state = self.state(recv, 0)?;
        let made = self.given(m.body.as_deref()?, &state)?;
        let ExprKind::New { ctor, args } = &made.kind else { return None };
        let Type::Class(of, _) = &made.ty else { return None };
        let of = of.clone();
        self.construct(&of, ctor, args, &state, e)
    }

    /// What the fields have after the chain `e`.
    fn state(&mut self, e: &Expr, depth: u32) -> Option<State> {
        if depth > 200 {
            return None;
        }
        match &e.kind {
            ExprKind::New { ctor, args } if args.is_empty() => {
                let Type::Class(class, _) = &e.ty else { return None };
                if !self.builders.contains(class) {
                    return None;
                }
                let c = &self.p.classes[class];
                let mut first: HashMap<String, Expr> = HashMap::new();
                for f in &c.fields {
                    let value = match &f.init {
                        Some(v) if !f.is_static => v.clone(),
                        _ => empty(&f.ty, e.line, self.numbers.id()),
                    };
                    if !steady(&value) {
                        return None;
                    }
                    first.insert(f.name.clone(), value);
                }
                let body = self.p.methods.get(&(class.clone(), ctor.clone()))?.body.as_deref()?;
                for s in body {
                    match own_field(s) {
                        Some((f, v)) if steady(v) => {
                            first.insert(f.to_string(), v.clone());
                        }
                        None if matches!(s.kind, StmtKind::Return(None) | StmtKind::Fields) => {}
                        _ => return None,
                    }
                }
                Some(State { class: class.clone(), first, set: Vec::new(), base: None, kept: Vec::new() })
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                let key = (self.p.implementation(class, method)?, method.clone());
                let m = self.p.methods.get(&key)?;
                if self.builders.contains(class)
                    && let Some(recv) = recv
                {
                    let sets = setter(m)?;
                    let mut state = self.state(recv, depth + 1)?;
                    for (field, value) in sets {
                        let value = self.with(value, None, &m.params, args)?;
                        state.kept.retain(|(f, _)| f != field);
                        if let Some(i) = state.set.iter().position(|(f, _)| f == field) {
                            // What it had before was worked out for nothing.
                            if !pure(&state.set[i].1) {
                                return None;
                            }
                            state.set.remove(i);
                        }
                        state.set.push((field.to_string(), value));
                    }
                    return Some(state);
                }
                // A method that begins such a chain.
                if !matches!(&m.ret, Type::Class(c, _) if self.builders.contains(c)) {
                    return None;
                }
                if recv.is_some() && self.p.targets(class, method).iter().any(|t| t.1 != key.0) {
                    return None;
                }
                let [Stmt { kind: StmtKind::Return(Some(chain)), .. }] = m.body.as_deref()? else {
                    return None;
                };
                let mut state = self.state(chain, depth + 1)?;
                // What the object has that the chain is asked of stays with it.
                let own = |e: &Expr| match &e.kind {
                    ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
                        Some(name.clone())
                    }
                    _ => None,
                };
                if recv.is_some() && args.is_empty() && state.base.is_none() {
                    state.base = recv.as_deref().cloned();
                    let (kept, set) = state.set.into_iter().partition(|(_, v)| own(v).is_some());
                    state.set = set;
                    let kept: Vec<(String, Expr)> = kept;
                    state.kept = kept.into_iter().filter_map(|(f, v)| Some((f, own(&v)?))).collect();
                }
                for (_, value) in &mut state.set {
                    *value = self.with(value, recv.as_deref(), &m.params, args)?;
                }
                Some(state)
            }
            _ => None,
        }
    }

    /// The expression with the arguments in it, where that works each of them out once, as before.
    fn with(&mut self, e: &Expr, this: Option<&Expr>, params: &[Param], args: &[Expr]) -> Option<Expr> {
        let statics = &self.p.statics;
        let stays = |a: &Expr| match &a.kind {
            ExprKind::Local(_) | ExprKind::This => true,
            ExprKind::Static { class, name } => {
                statics.iter().any(|s| s.is_final && s.class == *class && s.name == *name)
            }
            _ => constant(a),
        };
        let given: HashMap<&str, &Expr> = params.iter().map(|q| q.name.as_str()).zip(args).collect();
        if let ExprKind::Local(n) = &e.kind
            && let Some(a) = given.get(n.as_str())
        {
            return Some((*a).clone());
        }
        let mut out = e.clone();
        let mut fits = true;
        self.numbers.renew(&mut out);
        let numbers = &mut *self.numbers;
        rewrite(&mut out, &mut |x| {
            let a = match &x.kind {
                ExprKind::This => this,
                ExprKind::Local(n) => given.get(n.as_str()).copied(),
                _ => return,
            };
            match a {
                Some(a) if stays(a) => {
                    let mut a = a.clone();
                    numbers.renew(&mut a);
                    *x = a;
                }
                _ => fits = false,
            }
        });
        fits.then_some(out)
    }

    /// What a method of the builder gives that has nothing to decide once the fields are known.
    fn given(&self, body: &[Stmt], state: &State) -> Option<Expr> {
        let mut locals: HashMap<String, Expr> = HashMap::new();
        for s in body {
            match &s.kind {
                StmtKind::Let { name, init: Some(e), .. } => {
                    let value = known(e, state, &locals)?;
                    locals.insert(name.clone(), value);
                }
                StmtKind::If { c, t, e } => {
                    let taken = match decided(&known(c, state, &locals)?, state)? {
                        true => t,
                        false => e,
                    };
                    for s in taken {
                        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
                        else {
                            return None;
                        };
                        let ExprKind::Local(n) = &target.kind else { return None };
                        let value = known(value, state, &locals)?;
                        locals.insert(n.clone(), value);
                    }
                }
                StmtKind::Return(Some(e)) => {
                    // Only what is given to the constructor is looked at: the rest is up to that.
                    let ExprKind::New { ctor, args } = &e.kind else { return None };
                    let args = args.iter().map(|a| known(a, state, &locals)).collect::<Option<_>>()?;
                    return Some(Expr { kind: ExprKind::New { ctor: ctor.clone(), args }, ..e.clone() });
                }
                _ => return None,
            }
        }
        None
    }

    /// A `new` that takes what the chain sets, in its order.
    fn construct(&mut self, of: &str, ctor: &str, args: &[Expr], state: &State, e: &Expr) -> Option<Expr> {
        let old = self.p.methods.get(&(of.to_string(), ctor.to_string()))?;
        let body = old.body.as_ref()?;
        if self.p.classes[of].kind == ClassKind::Exception || old.params.len() != args.len() {
            return None;
        }
        // What the constructor gives another value first has to be a local of it.
        let worked: HashSet<&str> =
            old.params.iter().map(|q| q.name.as_str()).filter(|n| assigns(body, n)).collect();
        // What each field of the builder is called in the constructor, and what each parameter is
        // that always gets the same.
        let mut given: HashMap<String, Param> = HashMap::new();
        let mut fixed: Vec<(usize, Expr)> = Vec::new();
        let mut asked: Option<String> = None;
        for (i, (a, q)) in args.iter().zip(&old.params).enumerate() {
            match &a.kind {
                ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
                    if given.insert(name.clone(), q.clone()).is_some() {
                        return None;
                    }
                }
                ExprKind::This if asked.is_none() => asked = Some(q.name.clone()),
                ExprKind::This => return None,
                _ => fixed.push((i, a.clone())),
            }
        }
        // A constructor that is given the builder itself asks it for the fields.
        if let Some(builder) = &asked {
            let (mut all, mut fields) = (0, Vec::new());
            walk(
                body,
                &mut |e| match &e.kind {
                    ExprKind::Local(n) if n == builder => all += 1,
                    ExprKind::Field { obj, name, .. } if matches!(&obj.kind, ExprKind::Local(n) if n == builder) =>
                    {
                        fields.push((name.clone(), e.ty.clone()));
                    }
                    _ => {}
                },
                &mut |_| {},
            );
            if all != fields.len() {
                return None;
            }
            for (name, ty) in fields {
                if state.set.iter().any(|(f, _)| *f == name) || state.kept.iter().any(|(f, _)| *f == name) {
                    if !given.contains_key(&name) {
                        let param = Param { name: own_name(&name, old), ty };
                        given.insert(name, param);
                    }
                } else {
                    let i = self.p.classes[&state.class].fields.iter().position(|f| f.name == name)?;
                    let i = args.len() + i;
                    if !fixed.iter().any(|x| x.0 == i) {
                        fixed.push((i, state.first.get(&name)?.clone()));
                    }
                }
            }
            fixed.sort_by_key(|x| x.0);
        }
        let (mut params, mut values) = (Vec::new(), Vec::new());
        let mut lets: Vec<(Param, Expr)> = Vec::new();
        let mut from_base: HashMap<String, Expr> = HashMap::new();
        if let Some(base) = &state.base {
            let param = Param { name: own_name("base", old), ty: base.ty.clone() };
            let Type::Class(class, _) = &base.ty else { return None };
            for (f, g) in &state.kept {
                let Some(q) = given.get(f) else { continue };
                let owner = self.p.declaring(class, g)?.to_string();
                let obj = Expr { id: 0, kind: ExprKind::Local(param.name.clone()), ..base.clone() };
                let kind = ExprKind::Field { obj: Box::new(obj), class: owner, name: g.clone() };
                let value = Expr { id: 0, ty: q.ty.clone(), line: e.line, kind };
                if worked.contains(q.name.as_str()) {
                    lets.push((q.clone(), value));
                } else {
                    from_base.insert(q.name.clone(), value);
                }
            }
            params.push(param);
            values.push(base.clone());
        }
        for (i, v) in &fixed {
            if let Some(q) = old.params.get(*i).filter(|q| worked.contains(q.name.as_str())) {
                lets.push((q.clone(), v.clone()));
            }
        }
        for (f, v) in &state.set {
            match given.get(f) {
                Some(q) => {
                    params.push(q.clone());
                    values.push(v.clone());
                }
                None if pure(v) => {}
                None => return None,
            }
        }
        let named: Vec<&str> = params.iter().map(|q| q.name.split('#').next().unwrap_or("")).collect();
        let mut name = format!("{ctor}:{}", named.join(","));
        let same = |c: &Ctor| {
            c.kept == state.kept
                && c.fixed.len() == fixed.len()
                && c.fixed.iter().zip(&fixed).all(|(a, b)| a.0 == b.0 && same_value(&a.1, &b.1))
        };
        while self.ctors.get(&(of.to_string(), name.clone())).is_some_and(|c| !same(c)) {
            name.push('\'');
        }
        let key = (of.to_string(), name.clone());
        if !self.ctors.contains_key(&key) {
            let mut method = old.clone();
            let numbers = &mut *self.numbers;
            let fields = &self.p.classes[&state.class].fields;
            let always = |i: usize| fixed.iter().find(|x| x.0 == i).map(|x| x.1.clone());
            let body = method.body.as_mut()?;
            rewrite_stmts(body, &mut |x| {
                match &x.kind {
                    ExprKind::Local(n) if worked.contains(n.as_str()) => {}
                    ExprKind::Local(n) => {
                        let i = old.params.iter().position(|q| q.name == *n);
                        if let Some(a) = from_base.get(n).cloned().or_else(|| i.and_then(always)) {
                            *x = a;
                        }
                    }
                    ExprKind::Field { obj, name, .. }
                        if asked.is_some()
                            && matches!(&obj.kind, ExprKind::Local(n) if Some(n) == asked.as_ref()) =>
                    {
                        match given.get(name) {
                            Some(q) => x.kind = ExprKind::Local(q.name.clone()),
                            None => {
                                let i = fields.iter().position(|f| f.name == *name);
                                *x = i.and_then(|i| always(args.len() + i)).expect("one of the fields");
                            }
                        }
                    }
                    _ => {}
                }
                let id = x.id;
                x.id = numbers.id();
                numbers.copy(id, x.id);
            });
            for (q, mut value) in lets.into_iter().rev() {
                rewrite(&mut value, &mut |x| x.id = numbers.id());
                let kind = StmtKind::Let { name: q.name, ty: q.ty, init: Some(value) };
                body.insert(0, Stmt { line: e.line, kind });
            }
            method.params = params;
            method.name = name.clone();
            self.ctors.insert(key, Ctor { method, fixed, kept: state.kept.clone() });
        }
        Some(Expr { kind: ExprKind::New { ctor: name, args: values }, id: self.numbers.id(), ..e.clone() })
    }
}

/// What a local or a field stands for, or something that is the same everywhere. A field that the
/// chain sets stands for itself.
fn known(e: &Expr, state: &State, locals: &HashMap<String, Expr>) -> Option<Expr> {
    match &e.kind {
        ExprKind::This => Some(e.clone()),
        ExprKind::Local(n) => locals.get(n).cloned(),
        ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => {
            if state.set.iter().any(|(f, _)| f == name) || state.kept.iter().any(|(f, _)| f == name) {
                Some(e.clone())
            } else {
                state.first.get(name).cloned()
            }
        }
        ExprKind::Unary { op: UnOp::Not, e: of } => {
            let kind = ExprKind::Unary { op: UnOp::Not, e: Box::new(known(of, state, locals)?) };
            Some(Expr { kind, ..e.clone() })
        }
        ExprKind::Call { recv: None, args, .. } if args.is_empty() => Some(e.clone()),
        _ if steady(e) => Some(e.clone()),
        _ => None,
    }
}

/// Whether the condition holds, where the chain says so.
fn decided(e: &Expr, state: &State) -> Option<bool> {
    match &e.kind {
        ExprKind::Bool(b) => Some(*b),
        ExprKind::Unary { op: UnOp::Not, e } => decided(e, state).map(|b| !b),
        ExprKind::Field { name, .. } => decided(&state.set.iter().find(|(f, _)| f == name)?.1, state),
        _ => None,
    }
}

/// What a constructor can call a parameter for the field.
fn own_name(field: &str, m: &Method) -> String {
    let taken = declared(m.body.as_deref().unwrap_or_default());
    let mut name = field.to_string();
    while taken.contains(&name) || m.params.iter().any(|q| q.name == name) {
        name.push('_');
    }
    name
}

/// Whether it is the same everywhere.
fn constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Unary { op: UnOp::Neg, e } => constant(e),
        _ => false,
    }
}

/// Whether it is the same everywhere, or a new container each time.
fn steady(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(op, args) => args.is_empty() && (op.ends_with(".new") || op.ends_with(".of")),
        ExprKind::NewArray(sizes) => sizes.iter().all(constant),
        _ => constant(e),
    }
}

/// What a field has before anything gives it a value.
fn empty(ty: &Type, line: u32, id: ExprId) -> Expr {
    let kind = match ty {
        Type::Bool => ExprKind::Bool(false),
        Type::Char => ExprKind::Char(0),
        Type::F32 | Type::F64 => ExprKind::Float("0.0".into()),
        t if t.is_prim() => ExprKind::Int(0),
        _ => ExprKind::Null,
    };
    Expr { id, ty: if matches!(kind, ExprKind::Null) { Type::Null } else { ty.clone() }, line, kind }
}
