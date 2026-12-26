//! Objects that come in pairs. A unit has a view of its own, which is made with it and never replaced;
//! the grid lists the views, an aim is at a view, and a map leads from a view to its unit. Whoever
//! knows the view can know the unit instead, and asks that for its view: `units[at].view.x`. The view
//! has one holder then, the unit, and nobody needs a way from the one to the other any more.
//!
//! That is done where the part is also kept somewhere else, or handed on along with its owner. Each
//! value of the part's class has to be one that can be said in this way: `unit.view` is the unit, what
//! a field, a list or a parameter has that got it is the unit, too, and so on. A method of the part
//! that hands its own object on is one of the owner's then.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey, form};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

/// What says that objects are equal that are not the same.
const COMPARED: [&str; 3] = ["equals/1", "hashCode/0", "compareTo/1"];

/// A parameter: the constructor and the place in it.
type Place = (MethodKey, usize);

/// The program where the parts that others keep are known by their owners.
pub fn improve(p: &Closed) -> Option<Closed> {
    if crate::renewed::at_once(p) {
        return None;
    }
    let mut out: Option<Closed> = None;
    let mut tried: HashSet<Pair> = HashSet::new();
    loop {
        let now = out.as_ref().unwrap_or(p);
        let found = pairs(now).into_iter().filter(|pair| tried.insert(pair.clone()));
        let Some(with) = found.into_iter().find_map(|pair| joined(now, &pair)) else { return out };
        out = Some(with);
    }
}

/// A part, and the field of its owner that has it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
struct Pair {
    part: String,
    owner: String,
    field: String,
}

fn mentions(t: &Type, class: &str) -> bool {
    matches!(t, Type::Class(c, _) if c == class) || t.parts().iter().any(|t| mentions(t, class))
}

/// The pairs that are worth a try.
fn pairs(p: &Closed) -> Vec<Pair> {
    // Where each class is kept, by what the fields and statics say.
    let mut kept: HashMap<String, usize> = HashMap::new();
    let mut note = |t: &Type| {
        fn all(t: &Type, out: &mut HashSet<String>) {
            if let Type::Class(c, _) = t {
                out.insert(c.clone());
            }
            t.parts().iter().for_each(|t| all(t, out));
        }
        let mut found = HashSet::new();
        all(t, &mut found);
        found.into_iter().for_each(|c| *kept.entry(c).or_default() += 1);
    };
    p.classes.values().flat_map(|c| &c.fields).filter(|f| !f.is_static).for_each(|f| note(&f.ty));
    p.statics.iter().for_each(|s| note(&s.ty));
    let given = given_in_constructors(p);
    let together = together(p);
    let whole = crate::touches::seen_whole(p);
    let own = |c: &str, methods: &[&str]| {
        p.methods
            .keys()
            .any(|(of, m)| methods.contains(&m.as_str()) && (p.extends(c, of) || p.extends(of, c)))
    };
    let mut out: BTreeSet<Pair> = BTreeSet::new();
    for (owner, field) in given {
        let Some(k) =
            p.classes.get(&owner).filter(|k| matches!(k.kind, ClassKind::Class | ClassKind::Record))
        else {
            continue;
        };
        let Some(Type::Class(part, _)) = k.fields.iter().find(|f| f.name == field).map(|f| &f.ty) else {
            continue;
        };
        let Some(c) = p.classes.get(part) else { continue };
        let elsewhere =
            kept.get(part).is_some_and(|n| *n > 1) || together.contains(&(owner.clone(), field.clone()));
        // The owner has a place of its own, whoever it is that has it.
        let stays =
            p.classes.keys().any(|k| kept.contains_key(k) && (p.extends(&owner, k) || p.extends(k, &owner)));
        let fine = match c.kind {
            ClassKind::Class => !own(part, &COMPARED),
            ClassKind::Record => !own(part, &COMPARED) && !whole.contains(part),
            _ => false,
        };
        // A record is compared by what it has.
        let told = k.kind == ClassKind::Record && (whole.contains(&owner) || whole.contains(part));
        if elsewhere
            && stays
            && fine
            && !told
            && *part != owner
            && p.created.contains(part)
            && crate::dissolve::stands_alone(p, part)
            && !own(&owner, &COMPARED)
        {
            out.insert(Pair { part: part.clone(), owner, field });
        }
    }
    out.into_iter().collect()
}

type FieldKey = (String, String);

/// The fields of objects that only constructors give something, each exactly once.
fn given_in_constructors(p: &Closed) -> BTreeSet<FieldKey> {
    let mut off: HashSet<FieldKey> = HashSet::new();
    // What each constructor gives something, and which other one it begins with.
    let mut gives: HashMap<&MethodKey, HashSet<FieldKey>> = HashMap::new();
    let mut begins: HashMap<&MethodKey, MethodKey> = HashMap::new();
    for (k, m) in &p.methods {
        let ctor = m.kind == MethodKind::Ctor;
        let own = gives.entry(k).or_default();
        let mut first: HashSet<ExprId> = HashSet::new();
        for s in m.body.iter().flatten().filter(|_| ctor) {
            match &s.kind {
                StmtKind::Expr(e) => _ = first.insert(e.id),
                StmtKind::Construct { on: Type::Class(c, _), ctor, .. } => {
                    begins.insert(k, (c.clone(), ctor.clone()));
                }
                _ => {}
            }
        }
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                let (ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }) = &e.kind else {
                    return;
                };
                let ExprKind::Field { obj, class, name } = &target.kind else { return };
                let place = (class.clone(), name.clone());
                let here = matches!(obj.kind, ExprKind::This) && first.contains(&e.id);
                if !here || !own.insert(place.clone()) {
                    off.insert(place);
                }
            },
            &mut |_| {},
        );
    }
    let mut out: BTreeSet<FieldKey> = gives.values().flatten().cloned().collect();
    for (k, m) in &p.methods {
        if m.kind != MethodKind::Ctor || !p.created.contains(&k.0) {
            continue;
        }
        let mut all: HashSet<FieldKey> = HashSet::new();
        let mut at = Some(k);
        while let Some(k) = at {
            for place in gives.get(k).into_iter().flatten() {
                if !all.insert(place.clone()) {
                    off.insert(place.clone());
                }
            }
            at = begins.get(k);
        }
        for c in p.all_supers(&k.0) {
            let fields = p.classes.get(c).into_iter().flat_map(|c| &c.fields);
            let fields = fields.map(|f| (c.to_string(), f.name.clone()));
            off.extend(fields.filter(|f| !all.contains(f)));
        }
    }
    out.retain(|f| !off.contains(f));
    out
}

/// The fields that calls hand on along with the objects that have them.
fn together(p: &Closed) -> HashSet<FieldKey> {
    let mut out = HashSet::new();
    crate::dissolve::each_expr(p, &mut |e| {
        let (recv, args) = match &e.kind {
            ExprKind::Call { recv, args, .. } => (recv.as_deref(), args),
            ExprKind::New { args, .. } => (None, args),
            _ => return,
        };
        let all: Vec<&Expr> = recv.into_iter().chain(args).collect();
        for a in &all {
            if let ExprKind::Field { obj, class, name } = &a.kind
                && matches!(a.ty, Type::Class(..))
                && all.iter().any(|b| b.ty == obj.ty && form(b) == form(obj))
            {
                out.insert((class.clone(), name.clone()));
            }
        }
    });
    out
}

/// What a value of the part's class is wanted as.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// The part itself, to be asked for something.
    Part,
    /// The owner, which stands for it.
    Owner,
    /// A part that nobody has yet: it goes to its owner here.
    New,
}

/// Whose methods the method is one of.
#[derive(Clone, Copy, PartialEq)]
enum Own {
    Other,
    /// It is the part's, and stays so.
    Part,
    /// It has been the part's, and is the owner's now.
    Moved,
}

/// The value cannot be said in the other way.
struct Refused(&'static str);

struct Shift<'a> {
    p: &'a Closed,
    pair: &'a Pair,
    /// The parameters of constructors that go to the owner's field, and nowhere else before that.
    feeds: HashSet<Place>,
    /// The functions that make parts for the field.
    makers: HashSet<MethodKey>,
    /// The part's methods that hand their object on, with their new names.
    moved: RefCell<HashMap<String, String>>,
    ids: Cell<ExprId>,
    /// Values that stand for some that the program needs.
    needed: RefCell<Vec<ExprId>>,
}

/// What is known within one method.
struct Within<'s, 'a> {
    of: &'s Shift<'a>,
    own: Own,
    method: Option<(&'a MethodKey, &'a Method)>,
    /// The locals and parameters that have a new part, which goes to its owner later.
    new: HashSet<String>,
    /// Those of them whose part the object of this constructor has by now.
    there: HashSet<String>,
    /// What the function gives that is being looked at.
    result: Option<Type>,
    /// Whether what a `match` gives is a part.
    yields: Vec<bool>,
}

type Done = Result<(), Refused>;

/// The program where the part's owner stands for it, if that can be said everywhere.
fn joined(p: &Closed, pair: &Pair) -> Option<Closed> {
    let refused = |why: &str| crate::explained(&format!("{pair:?} stay two, since {why}"));
    let (feeds, makers) = (feeds(p, pair), makers(p, &pair.part));
    let shift = Shift {
        p,
        pair,
        feeds,
        makers,
        moved: RefCell::default(),
        ids: Cell::new(p.exprs),
        needed: RefCell::default(),
    };
    loop {
        let known = shift.moved.borrow().len();
        let mut methods: Vec<(MethodKey, Method)> = Vec::new();
        for (k, m) in &p.methods {
            match shift.method(k, m) {
                Ok(new) => methods.push(new),
                Err(Refused(why)) => {
                    refused(&format!("{why} in {}.{}", k.0, k.1));
                    return None;
                }
            }
        }
        if shift.moved.borrow().len() > known {
            continue;
        }
        let mut out = p.clone();
        let mut within = Within::new(&shift, Own::Other, None);
        for s in &mut out.statics {
            s.ty = shift.ty(&s.ty);
            if let Some(e) = &mut s.init
                && within.expr(e, Form::Owner).is_err()
            {
                refused("a static has it");
                return None;
            }
        }
        for c in out.classes.values_mut() {
            for e in c.constants.iter_mut().flat_map(|c| &mut c.args) {
                if within.expr(e, Form::Owner).is_err() {
                    refused("a constant has it");
                    return None;
                }
            }
            for f in &mut c.fields {
                if c.name != pair.owner || f.name != pair.field {
                    f.ty = shift.ty(&f.ty);
                }
            }
        }
        for (_, args) in out.kinds.values_mut() {
            args.iter_mut().for_each(|t| *t = shift.ty(t));
        }
        out.methods = methods.into_iter().collect();
        let moved = shift.moved.borrow();
        let new = |k: &MethodKey| match moved.get(&k.1).filter(|_| k.0 == pair.part) {
            Some(name) => (pair.owner.clone(), name.clone()),
            None => k.clone(),
        };
        out.declared.extend(moved.values().map(|m| (pair.owner.clone(), m.clone())));
        out.takes = out.takes.iter().map(new).collect();
        out.tied = out.tied.iter().map(|(k, i)| (new(k), *i)).collect();
        out.called = out.called.iter().map(|((k, n), to)| ((new(k), n.clone()), to.clone())).collect();
        out.moved = out.moved.iter().map(|(k, c)| (new(k), c.clone())).collect();
        out.exprs = shift.ids.get();
        out.needed.extend(shift.needed.borrow().iter().copied());
        crate::explained(&format!("{} is known by its {}", pair.part, pair.owner));
        return Some(out);
    }
}

/// The parameters of constructors whose value is what the owner's field gets.
fn feeds(p: &Closed, pair: &Pair) -> HashSet<Place> {
    let mut out: HashSet<Place> = HashSet::new();
    loop {
        let mut again = false;
        for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
            let place = |n: &str| Some((k.clone(), m.params.iter().position(|q| q.name == n)?));
            for s in m.body.iter().flatten() {
                match &s.kind {
                    StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
                        if let ExprKind::Field { obj, class, name } = &target.kind
                            && matches!(obj.kind, ExprKind::This)
                            && *class == pair.owner
                            && *name == pair.field
                            && let ExprKind::Local(n) = &value.kind
                        {
                            again |= place(n).is_some_and(|q| out.insert(q));
                        }
                    }
                    StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                        let to = (c.clone(), ctor.clone());
                        for (i, a) in args.iter().enumerate() {
                            if let ExprKind::Local(n) = &a.kind
                                && out.contains(&(to.clone(), i))
                            {
                                again |= place(n).is_some_and(|q| out.insert(q));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if !again {
            return out;
        }
    }
}

/// The functions that only give parts that they have made.
fn makers(p: &Closed, part: &str) -> HashSet<MethodKey> {
    let gives = |m: &Method| matches!(&m.ret, Type::Class(c, _) if c == part) && m.kind == MethodKind::Static;
    let mut out: HashSet<MethodKey> =
        p.methods.iter().filter(|(_, m)| gives(m)).map(|(k, _)| k.clone()).collect();
    fn fresh(p: &Closed, makers: &HashSet<MethodKey>, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::New { .. } => true,
            ExprKind::Cond { t, e, .. } => fresh(p, makers, t) && fresh(p, makers, e),
            ExprKind::Call { .. } => {
                let all = targets(p, e);
                !all.is_empty() && all.iter().all(|k| makers.contains(k))
            }
            _ => false,
        }
    }
    loop {
        let known = out.len();
        let mut wrong: Vec<MethodKey> = Vec::new();
        for k in &out {
            let mut fine = true;
            crate::copies::returned(&p.methods[k], &mut |e| fine &= fresh(p, &out, e));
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

impl<'a> Shift<'a> {
    fn is_part(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c, _) if *c == self.pair.part)
    }

    fn ty(&self, t: &Type) -> Type {
        if self.is_part(t) { self.owner() } else { t.map(&mut |t| self.ty(t)) }
    }

    fn owner(&self) -> Type {
        Type::Class(self.pair.owner.clone(), Vec::new())
    }

    fn id(&self) -> ExprId {
        self.ids.set(self.ids.get() + 1);
        self.ids.get()
    }

    /// Whether a value of the one type can go where the other one is.
    fn flows(&self, from: &Type, to: &Type) -> Done {
        let has = |t: &Type| mentions(t, &self.pair.part);
        if from == to || *from == Type::Null || !has(from) && !has(to) {
            return Ok(());
        }
        Err(Refused("it goes by another type"))
    }

    /// The new name of a method of the part that is one of the owner's.
    fn move_out(&self, method: &str) -> String {
        if let Some(name) = self.moved.borrow().get(method) {
            return name.clone();
        }
        let kin = |c: &str| self.p.extends(c, &self.pair.owner) || self.p.extends(&self.pair.owner, c);
        let taken =
            |m: &str| self.p.declared.iter().chain(self.p.methods.keys()).any(|(c, n)| n == m && kin(c));
        let mut name = method.to_string();
        if taken(&name) {
            let mut letters = method.chars();
            let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
            name = format!("{}{first}{}", self.pair.field, letters.as_str());
        }
        while taken(&name) {
            name = format!("own{}{}", name[..1].to_uppercase(), &name[1..]);
        }
        self.moved.borrow_mut().insert(method.to_string(), name.clone());
        name
    }

    fn method(&self, k: &'a MethodKey, m: &'a Method) -> Result<(MethodKey, Method), Refused> {
        let part = k.0 == self.pair.part && m.kind != MethodKind::Static;
        let moved = self.moved.borrow().get(&k.1).cloned().filter(|_| part);
        let own = match (&moved, part) {
            (Some(_), _) => Own::Moved,
            (None, true) => Own::Part,
            (None, false) => Own::Other,
        };
        let mut out = m.clone();
        let mut within = Within::new(self, own, Some((k, m)));
        for (i, q) in out.params.iter_mut().enumerate() {
            if self.feeds.contains(&(k.clone(), i)) {
                within.new.insert(q.name.clone());
            } else if self.is_part(&q.ty) && within.new.contains(q.name.as_str()) {
                return Err(Refused("the owner is made with one that others have"));
            } else {
                q.ty = self.ty(&q.ty);
            }
        }
        if !self.makers.contains(k) {
            out.ret = self.ty(&m.ret);
        }
        for s in out.body.iter_mut().flatten() {
            within.stmt(s, true)?;
        }
        let Some(name) = moved else { return Ok((k.clone(), out)) };
        let plain = |n: &str| n.split('/').next().unwrap_or(n).to_string();
        if plain(&name) != plain(&k.1) {
            (out.name, out.short) = (name.clone(), plain(&name));
        }
        Ok(((self.pair.owner.clone(), name), out))
    }
}

impl<'s, 'a> Within<'s, 'a> {
    fn new(of: &'s Shift<'a>, own: Own, method: Option<(&'a MethodKey, &'a Method)>) -> Self {
        // What the owner's field gets, or a constructor that hands it to that.
        let new = RefCell::new(HashSet::new());
        let note = |e: &Expr| {
            if let ExprKind::Local(n) = &e.kind {
                new.borrow_mut().insert(n.clone());
            }
        };
        let fed = |class: &Type, ctor: &str, args: &[Expr]| {
            let Type::Class(c, _) = class else { return };
            args.iter().enumerate().filter(|(i, _)| of.is_fed(c, ctor, *i)).for_each(|(_, a)| note(a));
        };
        walk(
            method.and_then(|(_, m)| m.body.as_deref()).unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::Assign { target, value } if of.is_field(target) => note(value),
                ExprKind::New { ctor, args } => fed(&e.ty, ctor, args),
                _ => {}
            },
            &mut |s| {
                if let StmtKind::Construct { on, ctor, args } = &s.kind {
                    fed(on, ctor, args);
                }
            },
        );
        let new = new.into_inner();
        let result = method.map(|(_, m)| m.ret.clone());
        Within { of, own, method, new, there: HashSet::new(), result, yields: Vec::new() }
    }

    /// Whether the constructor's object has the part by now that the local had.
    fn given(&mut self, value: &Expr, first: bool) {
        if first && let ExprKind::Local(n) = &value.kind {
            self.there.insert(n.clone());
        }
    }

    fn body(&mut self, body: &mut [Stmt]) -> Done {
        body.iter_mut().try_for_each(|s| self.stmt(s, false))
    }

    /// `first`: the statement is right in the method.
    fn stmt(&mut self, s: &mut Stmt, first: bool) -> Done {
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                if self.of.is_part(ty) && self.new.contains(name.as_str()) {
                    let Some(e) = init else { return Err(Refused("a new one comes later")) };
                    return self.expr(e, Form::New);
                }
                if let Some(e) = init {
                    self.of.flows(&e.ty, ty)?;
                    self.expr(e, Form::Owner)?;
                }
                *ty = self.of.ty(ty);
            }
            StmtKind::Expr(e) => {
                let given = match &e.kind {
                    ExprKind::Assign { target, value } if self.of.is_field(target) => Some((**value).clone()),
                    _ => None,
                };
                self.expr(e, Form::Owner)?;
                given.iter().for_each(|value| self.given(value, first));
            }
            StmtKind::If { c, t, e } => {
                self.expr(c, Form::Owner)?;
                self.body(t)?;
                self.body(e)?;
            }
            StmtKind::Loop { cond, update, body, .. } => {
                cond.iter_mut().try_for_each(|c| self.expr(c, Form::Owner))?;
                self.body(body)?;
                self.body(update)?;
            }
            StmtKind::Each { ty, over, body, .. } => {
                let element = match &over.ty {
                    Type::Array(t)
                    | Type::List(t)
                    | Type::Deque(t)
                    | Type::Set(t)
                    | Type::Iter(t)
                    | Type::Stream(t) => Some((**t).clone()),
                    _ => None,
                };
                self.of.flows(&element.unwrap_or(Type::Any), ty)?;
                self.expr(over, Form::Owner)?;
                *ty = self.of.ty(ty);
                self.body(body)?;
            }
            StmtKind::Return(e) => {
                let Some(e) = e else { return Ok(()) };
                let makes = self.method.is_some_and(|(k, _)| self.of.makers.contains(k));
                if let Some(to) = &self.result {
                    self.of.flows(&e.ty, to)?;
                }
                let new =
                    makes && self.of.is_part(&e.ty) && self.result == self.method.map(|(_, m)| m.ret.clone());
                self.expr(e, if new { Form::New } else { Form::Owner })?;
            }
            StmtKind::Yield(e) => {
                if self
                    .yields
                    .last()
                    .is_some_and(|part| *part != self.of.is_part(&e.ty) && e.ty != Type::Null)
                {
                    return Err(Refused("a choice gives it by another type"));
                }
                self.expr(e, Form::Owner)?;
            }
            StmtKind::Throw(e) => self.expr(e, Form::Owner)?,
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.body(body)?,
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    if mentions(&r.ty, &self.of.pair.part) {
                        return Err(Refused("it is a resource"));
                    }
                    self.expr(&mut r.init, Form::Owner)?;
                    self.expr(&mut r.close, Form::Owner)?;
                }
                self.body(body)?;
                catches.iter_mut().try_for_each(|c| self.body(&mut c.body))?;
                self.body(last)?;
            }
            StmtKind::Construct { on, ctor, args } => {
                let Type::Class(c, _) = on else { return Err(Refused("nobody knows its constructor")) };
                let to = vec![(c.clone(), ctor.clone())];
                let before = args.clone();
                self.args(&to, args)?;
                for (i, a) in before.iter().enumerate() {
                    if self.of.is_fed(c, ctor, i) {
                        self.given(a, first);
                    }
                }
            }
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
        }
        Ok(())
    }

    /// The arguments of calls of the methods.
    fn args(&mut self, to: &[MethodKey], args: &mut [Expr]) -> Done {
        for (i, a) in args.iter_mut().enumerate() {
            let fed = to.iter().any(|(c, m)| self.of.is_fed(c, m, i));
            if mentions(&a.ty, &self.of.pair.part) && to.is_empty() {
                return Err(Refused("nobody knows who gets it"));
            }
            for k in to {
                let param = self.of.p.methods.get(k).and_then(|m| m.params.get(i));
                let Some(param) = param else { continue };
                self.of.flows(&a.ty, &param.ty)?;
            }
            self.expr(a, if fed { Form::New } else { Form::Owner })?;
        }
        Ok(())
    }

    /// What was a part is its owner from now on; where the part itself is wanted, it is asked for.
    fn carried(&self, e: &mut Expr, form: Form) -> Done {
        e.ty = self.of.owner();
        match form {
            Form::Owner => Ok(()),
            Form::Part => {
                self.wrap(e);
                Ok(())
            }
            Form::New => Err(Refused("the field gets one that others have")),
        }
    }

    fn wrap(&self, e: &mut Expr) {
        let pair = self.of.pair;
        let new = Expr { id: self.of.id(), ty: Type::Null, line: e.line, kind: ExprKind::Null };
        let obj = std::mem::replace(e, new);
        e.ty = Type::Class(pair.part.clone(), Vec::new());
        e.kind = ExprKind::Field { obj: Box::new(obj), class: pair.owner.clone(), name: pair.field.clone() };
    }

    fn expr(&mut self, e: &mut Expr, form: Form) -> Done {
        let part = self.of.is_part(&e.ty);
        let to = if matches!(e.kind, ExprKind::Call { .. }) { targets(self.of.p, e) } else { Vec::new() };
        match &mut e.kind {
            // What needs the part would no longer fail where only the owner is.
            ExprKind::Null if form == Form::New => return Err(Refused("an owner can be without one")),
            ExprKind::Null if part => e.ty = self.of.owner(),
            ExprKind::Local(n) if part => {
                if self.there.contains(n.as_str()) {
                    let (k, _) = self.method.ok_or(Refused("a local outside of a method"))?;
                    e.kind = ExprKind::This;
                    e.ty = Type::Class(k.0.clone(), Vec::new());
                    if form == Form::Part {
                        self.wrap(e);
                    }
                    return if form == Form::New { Err(Refused("it goes to two")) } else { Ok(()) };
                }
                if self.new.contains(n.as_str()) {
                    return if form == Form::New { Ok(()) } else { Err(Refused("a new one is used before")) };
                }
                return self.carried(e, form);
            }
            ExprKind::This if part => match (self.own, form) {
                (_, Form::New) => return Err(Refused("the field gets its own object")),
                (Own::Part, Form::Part) => {}
                (Own::Moved, _) => return self.carried(e, form),
                (Own::Part, Form::Owner) => {
                    let Some((k, _)) = self.method.filter(|(_, m)| m.kind == MethodKind::Instance) else {
                        return Err(Refused("its constructor hands it on"));
                    };
                    self.of.move_out(&k.1);
                }
                (Own::Other, _) => return Err(Refused("an object is of two classes")),
            },
            ExprKind::Field { obj, class, name } => {
                let own = *class == self.of.pair.owner && *name == self.of.pair.field;
                let of_part = self.of.is_part(&obj.ty);
                self.expr(obj, if of_part { Form::Part } else { Form::Owner })?;
                if own && part {
                    return match form {
                        Form::Part => Ok(()),
                        Form::New => Err(Refused("the field gets that of another")),
                        Form::Owner => {
                            if self.of.p.needed.contains(&e.id) {
                                self.of.needed.borrow_mut().push(obj.id);
                            }
                            let new = Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null };
                            let obj = std::mem::replace(&mut **obj, new);
                            *e = obj;
                            Ok(())
                        }
                    };
                }
                if part {
                    return self.carried(e, form);
                }
            }
            ExprKind::Static { .. } | ExprKind::Enum { .. } if part => return self.carried(e, form),
            ExprKind::Index { array, index } => {
                self.expr(array, Form::Owner)?;
                self.expr(index, Form::Owner)?;
                if part {
                    return self.carried(e, form);
                }
            }
            ExprKind::Assign { target, value } => {
                if self.of.is_field(target) {
                    self.of.flows(&value.ty, &target.ty)?;
                    if form == Form::Part {
                        return Err(Refused("the field is given one within something else"));
                    }
                    let ExprKind::Field { obj, .. } = &mut target.kind else {
                        return Err(Refused("no field"));
                    };
                    self.expr(obj, Form::Owner)?;
                    self.expr(value, Form::New)?;
                    return Ok(());
                }
                self.of.flows(&value.ty, &target.ty)?;
                self.expr(target, Form::Owner)?;
                self.expr(value, Form::Owner)?;
                if part {
                    return self.carried(e, form);
                }
            }
            ExprKind::Binary { op, l, r } => {
                let null = |e: &Expr| matches!(e.kind, ExprKind::Null);
                if matches!(op, BinOp::Eq | BinOp::Ne) && (self.of.is_part(&l.ty) || self.of.is_part(&r.ty)) {
                    self.of.flows(&l.ty, &r.ty).or_else(|_| self.of.flows(&r.ty, &l.ty))?;
                    let tested = null(l) || null(r);
                    for e in [l, r] {
                        // Whether the owner has one is asked as before.
                        let own = tested && self.of.is_field(e);
                        self.expr(e, if own { Form::Part } else { Form::Owner })?;
                    }
                } else {
                    self.expr(l, Form::Owner)?;
                    self.expr(r, Form::Owner)?;
                }
            }
            ExprKind::Is { e: of, class } => {
                if self.of.is_part(&of.ty) || mentions(class, &self.of.pair.part) {
                    return Err(Refused("something asks what it is"));
                }
                self.expr(of, Form::Owner)?;
            }
            ExprKind::Cast(of) => {
                self.of.flows(&of.ty, &e.ty)?;
                if part {
                    self.expr(of, Form::Owner)?;
                    return self.carried(e, form);
                }
                self.expr(of, Form::Owner)?;
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c, Form::Owner)?;
                let to = if part && form == Form::New { Form::New } else { Form::Owner };
                for e in [t, other] {
                    if part && !self.of.is_part(&e.ty) && e.ty != Type::Null {
                        return Err(Refused("a choice gives it by another type"));
                    }
                    self.expr(e, to)?;
                }
                if part && to != Form::New {
                    return self.carried(e, form);
                }
            }
            ExprKind::Call { class, on, method, recv, args, .. } => {
                let makes = to.iter().filter(|k| self.of.makers.contains(*k)).count();
                if let Some(recv) = recv {
                    if self.of.is_part(&recv.ty) {
                        if *class != self.of.pair.part {
                            return Err(Refused("it is asked by another type"));
                        }
                        let moved = self.of.moved.borrow().get(method).cloned();
                        self.expr(recv, if moved.is_some() { Form::Owner } else { Form::Part })?;
                        if let Some(name) = moved {
                            (*class, *method) = (self.of.pair.owner.clone(), name);
                            *on = on.as_ref().map(|_| self.of.owner());
                        }
                    } else {
                        self.expr(recv, Form::Owner)?;
                    }
                }
                self.args(&to, args)?;
                if part {
                    return match (makes, form) {
                        (0, _) => self.carried(e, form),
                        (n, Form::New) if n == to.len() => Ok(()),
                        _ => Err(Refused("one is made for nobody")),
                    };
                }
            }
            ExprKind::New { ctor, args } => {
                let Type::Class(c, _) = &e.ty else { return Err(Refused("nobody knows its class")) };
                self.args(&[(c.clone(), ctor.clone())], args)?;
                if part {
                    return if form == Form::New { Ok(()) } else { Err(Refused("one is made for nobody")) };
                }
            }
            ExprKind::Lambda { params, body, .. } => {
                params.iter_mut().for_each(|q| q.ty = self.of.ty(&q.ty));
                let result = if let Type::Fn(_, r) = &e.ty { Some((**r).clone()) } else { None };
                let around = std::mem::replace(&mut self.result, result);
                let method = self.method;
                let done = body.iter_mut().try_for_each(|s| self.stmt(s, false));
                (self.result, self.method) = (around, method);
                done?;
            }
            ExprKind::Match { subject, arms } => {
                self.expr(subject, Form::Owner)?;
                self.yields.push(part);
                for arm in arms {
                    if arm.pats.iter().any(|q| in_pattern(q, &self.of.pair.part)) {
                        return Err(Refused("a pattern asks what it is"));
                    }
                    if let Some(g) = &mut arm.guard {
                        self.expr(g, Form::Owner)?;
                    }
                    self.body(&mut arm.body)?;
                }
                self.yields.pop();
                if part {
                    return self.carried(e, form);
                }
            }
            ExprKind::Op(name, args) => {
                let all: Vec<&Type> = args.iter().map(|a| &a.ty).chain([&e.ty]).collect();
                let has = |t: &Type| mentions(t, &self.of.pair.part);
                if all.iter().any(|t| has(t)) && all.iter().any(|t| self.of.is_wider(t)) {
                    return Err(Refused("the library has it by another type"));
                }
                let tells = ["out.", "err.", "str.", "sb.", "identity"].iter().any(|of| name.starts_with(of));
                if tells && args.iter().any(|a| has(&a.ty)) {
                    return Err(Refused("it is told whole"));
                }
                args.iter_mut().try_for_each(|a| self.expr(a, Form::Owner))?;
                if part {
                    return self.carried(e, form);
                }
            }
            ExprKind::Concat(all) | ExprKind::NewArray(all) | ExprKind::Items(all) => {
                if all.iter().any(|a| self.of.is_part(&a.ty)) && !mentions(&e.ty, &self.of.pair.part) {
                    return Err(Refused("it is told whole"));
                }
                all.iter_mut().try_for_each(|a| self.expr(a, Form::Owner))?;
            }
            ExprKind::Update { target, value, .. } => {
                self.expr(target, Form::Owner)?;
                self.expr(value, Form::Owner)?;
            }
            ExprKind::Logic { l, r, .. } => {
                self.expr(l, Form::Owner)?;
                self.expr(r, Form::Owner)?;
            }
            ExprKind::Unary { e, .. } => self.expr(e, Form::Owner)?,
            _ => {}
        }
        if !part {
            e.ty = self.of.ty(&e.ty);
        }
        Ok(())
    }
}

fn in_pattern(q: &Pat, part: &str) -> bool {
    match q {
        Pat::Type { class, .. } => mentions(class, part),
        Pat::Record { class, subs, .. } => mentions(class, part) || subs.iter().any(|q| in_pattern(q, part)),
        _ => false,
    }
}

impl Shift<'_> {
    /// Whether that is the field of the owner that has the part.
    fn is_field(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Field { class, name, .. } if *class == self.pair.owner && *name == self.pair.field)
    }

    fn is_fed(&self, class: &str, ctor: &str, i: usize) -> bool {
        self.feeds.iter().any(|((c, m), at)| *at == i && c == class && m == ctor)
    }

    /// Whether a value of the type can be a part that the type does not say.
    fn is_wider(&self, t: &Type) -> bool {
        match t {
            Type::Any | Type::Var(_) => true,
            Type::Class(c, _) => *c != self.pair.part && self.p.extends(&self.pair.part, c),
            t => t.parts().iter().any(|t| self.is_wider(t)),
        }
    }
}
