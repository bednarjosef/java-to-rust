//! Numbers that are always the number of a character, as a program has them that goes over the code
//! points of a text: `int c = s.codePointAt(i)`. Rust's `char` is just that, so the variables, fields
//! and results that hold nothing else are of that type, and the number is made where one is needed.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

/// What can hold a number: a local or a parameter of a method, a field, and what a method gives.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Local((usize, usize), String),
    Field(String, String),
    Result((usize, usize)),
}

#[derive(Default)]
struct Found {
    /// All that a number is read from.
    places: HashSet<Place>,
    /// What gets a number that may be none of a character, or is used in a way not understood here.
    other: HashSet<Place>,
    /// What gets the number of a character, and what gets the number that another has.
    given: HashSet<Place>,
    ways: Vec<(Place, Place)>,
    /// How often the number is used as one of a character, less how often as a number.
    uses: HashMap<Place, i32>,
}

/// The methods that calls name, each the only one of its name.
struct Only<'a> {
    methods: HashMap<&'a str, (usize, usize)>,
    constructors: HashMap<(&'a str, &'a str), (usize, usize)>,
}

pub fn improve(p: &mut Program) {
    let good = found(p);
    if good.is_empty() {
        return;
    }
    let Only { methods, constructors } = Only::of(p);
    let methods: HashMap<String, (usize, usize)> =
        methods.into_iter().map(|(n, at)| (n.to_string(), at)).collect();
    let constructors: HashMap<(String, String), (usize, usize)> =
        constructors.into_iter().map(|((c, n), at)| ((c.to_string(), n.to_string()), at)).collect();
    let mut params: HashMap<(usize, usize), Vec<bool>> = HashMap::new();
    for (i, c) in p.classes.iter().enumerate() {
        for (j, m) in c.methods.iter().enumerate() {
            let of = |q: &Param| good.contains(&Place::Local((i, j), q.name.clone()));
            params.insert((i, j), m.params.iter().map(of).collect());
        }
    }
    let hand = |at: Option<&(usize, usize)>, args: &mut Vec<Expr>| {
        let Some(chars) = at.and_then(|at| params.get(at)) else { return };
        args.iter_mut().zip(chars).filter(|(_, char)| **char).for_each(|(a, _)| to_char(a));
    };
    let new = |ty: &Type, ctor: &String| match ty {
        Type::Class(c, _) => constructors.get(&(c.clone(), ctor.clone())),
        _ => None,
    };
    let change = |at: (usize, usize), e: &mut Expr| match &mut e.kind {
        ExprKind::Local(n) if good.contains(&Place::Local(at, n.clone())) => number_of(e),
        ExprKind::Field { class, name, .. } if good.contains(&Place::Field(class.clone(), name.clone())) => {
            number_of(e)
        }
        ExprKind::Assign { target, value } if matches!(&target.kind, ExprKind::Cast(c) if c.ty == Type::Char && good.contains(&place(at, c).expect("a place"))) =>
        {
            to_char(target);
            to_char(value);
            e.ty = Type::Char;
        }
        ExprKind::Call { method, args, .. } => {
            let to = methods.get(method);
            hand(to, args);
            if to.is_some_and(|to| good.contains(&Place::Result(*to))) {
                number_of(e);
            }
        }
        ExprKind::New { ctor, args } => hand(new(&e.ty, ctor), args),
        _ => {}
    };
    for (i, c) in p.classes.iter_mut().enumerate() {
        for f in &mut c.fields {
            f.init.iter_mut().for_each(|e| rewrite(e, &mut |e| change((i, usize::MAX), e)));
            if good.contains(&Place::Field(c.name.clone(), f.name.clone())) {
                f.ty = Type::Char;
                f.init.iter_mut().for_each(to_char);
            }
        }
        for k in &mut c.constants {
            k.args.iter_mut().for_each(|e| rewrite(e, &mut |e| change((i, usize::MAX), e)));
            hand(constructors.get(&(c.name.clone(), k.ctor.clone())), &mut k.args);
        }
        for (j, m) in c.methods.iter_mut().enumerate() {
            let at = (i, j);
            for (q, char) in m.params.iter_mut().zip(&params[&at]) {
                if *char {
                    q.ty = Type::Char;
                }
            }
            let result = good.contains(&Place::Result(at));
            if result {
                m.ret = Type::Char;
            }
            let Some(body) = &mut m.body else { continue };
            rewrite_stmts(body, &mut |e| change(at, e));
            every(body, &mut |s| match &mut s.kind {
                StmtKind::Let { name, ty, init, .. } if good.contains(&Place::Local(at, name.clone())) => {
                    *ty = Type::Char;
                    init.iter_mut().for_each(to_char);
                }
                StmtKind::Return(Some(e)) if result => to_char(e),
                StmtKind::Construct { on, ctor, args } => hand(new(on, ctor), args),
                _ => {}
            });
        }
    }
}

/// Calls `f` on each statement, also on those in the functions and switches of expressions.
fn every(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Stmt)) {
    for s in body {
        f(s);
        inner_bodies(s, &mut |b| every(b, f));
        own_bodies(s, &mut |b| every(b, f));
    }
}

/// The number of the character that `e` is now.
fn number_of(e: &mut Expr) {
    let (line, ty) = (e.line, std::mem::replace(&mut e.ty, Type::Char));
    let inner = std::mem::replace(e, Expr { id: 0, ty, line, kind: ExprKind::Null });
    e.kind = ExprKind::Cast(Box::new(inner));
}

/// The character that `e` is the number of.
fn to_char(e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Cast(c) if c.ty == Type::Char => {
            let c = std::mem::replace(&mut c.kind, ExprKind::Null);
            (e.kind, e.ty) = (c, Type::Char);
        }
        ExprKind::Int(n) => (e.kind, e.ty) = (ExprKind::Char(*n as u32), Type::Char),
        ExprKind::Cond { t, e: other, .. } => {
            to_char(t);
            to_char(other);
            e.ty = Type::Char;
        }
        _ => unreachable!("not the number of a character"),
    }
}

/// The place that the expression reads, or that an assignment to it writes.
fn place(at: (usize, usize), e: &Expr) -> Option<Place> {
    match &e.kind {
        ExprKind::Local(n) => Some(Place::Local(at, n.clone())),
        ExprKind::Field { class, name, .. } => Some(Place::Field(class.clone(), name.clone())),
        _ => None,
    }
}

impl<'a> Only<'a> {
    fn of(p: &'a Program) -> Self {
        let own: HashSet<&str> = p.classes.iter().map(|c| &*c.name).collect();
        let mut methods = HashMap::new();
        let mut several: HashSet<&str> = HashSet::new();
        let mut constructors = HashMap::new();
        for (i, c) in p.classes.iter().enumerate() {
            // The library calls the methods of what it asked for.
            let known = c.supers.iter().any(|s| !matches!(s, Type::Class(n, _) if own.contains(&**n)));
            for (j, m) in c.methods.iter().enumerate() {
                if m.kind == MethodKind::Ctor {
                    constructors.insert((&*c.name, &*m.name), (i, j));
                } else if m.body.is_none() || known || methods.insert(&*m.name, (i, j)).is_some() {
                    several.insert(&*m.name);
                }
            }
        }
        methods.retain(|n, _| !several.contains(n) && *n != p.entry.1);
        Self { methods, constructors }
    }
}

fn found(p: &Program) -> HashSet<Place> {
    let only = Only::of(p);
    let mut found = Found::default();
    for (i, c) in p.classes.iter().enumerate() {
        for f in c.fields.iter().filter(|f| !f.is_static) {
            let place = Place::Field(c.name.clone(), f.name.clone());
            if f.ty != Type::I32 {
                found.other.insert(place.clone());
            }
            if let Some(e) = &f.init {
                found.write((i, usize::MAX), &only, place, e);
            }
        }
        for f in c.fields.iter().filter(|f| f.is_static) {
            found.other.insert(Place::Field(c.name.clone(), f.name.clone()));
        }
        for e in c.fields.iter().filter_map(|f| f.init.as_ref()) {
            walk_expr(e, &mut |e| found.expr((i, usize::MAX), &only, p, e), &mut |_| {});
        }
        for k in &c.constants {
            found.hand((i, usize::MAX), &only, p, only.constructors.get(&(&*c.name, &*k.ctor)), &k.args);
            for e in &k.args {
                walk_expr(e, &mut |e| found.expr((i, usize::MAX), &only, p, e), &mut |_| {});
            }
        }
        for (j, m) in c.methods.iter().enumerate() {
            found.method(p, &only, (i, j), m);
        }
    }
    found.good()
}

impl Found {
    fn method(&mut self, p: &Program, only: &Only, at: (usize, usize), m: &Method) {
        let called = m.kind == MethodKind::Ctor || only.methods.get(&*m.name) == Some(&at);
        for q in &m.params {
            if q.ty != Type::I32 || !called {
                self.other.insert(Place::Local(at, q.name.clone()));
            }
        }
        let body = m.body.as_deref().unwrap_or_default();
        let mut functions = false;
        let mut whole: HashSet<*const Expr> = HashSet::new();
        let mut assigned = Vec::new();
        let cell = std::cell::RefCell::new(&mut *self);
        walk(
            body,
            &mut |e| {
                match &e.kind {
                    ExprKind::Lambda { params, .. } => {
                        functions = true;
                        for q in params {
                            cell.borrow_mut().other.insert(Place::Local(at, q.name.clone()));
                        }
                    }
                    ExprKind::Assign { .. } => assigned.push(e),
                    _ => {}
                }
                cell.borrow_mut().expr(at, only, p, e);
            },
            &mut |s| {
                let mut found = cell.borrow_mut();
                match &s.kind {
                    StmtKind::Let { name, ty, init, .. } => {
                        let place = Place::Local(at, name.clone());
                        if *ty != Type::I32 {
                            found.other.insert(place);
                        } else if let Some(e) = init {
                            found.write(at, only, place, e);
                        }
                    }
                    StmtKind::Expr(e) => {
                        whole.insert(e);
                    }
                    StmtKind::Each { name, .. } => {
                        found.other.insert(Place::Local(at, name.clone()));
                    }
                    StmtKind::Return(Some(e)) => found.write(at, only, Place::Result(at), e),
                    StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                        found.hand(at, only, p, only.constructors.get(&(&**c, &**ctor)), args);
                    }
                    _ => {}
                }
            },
        );
        for e in assigned.into_iter().filter(|e| !whole.contains(&std::ptr::from_ref(*e))) {
            if let ExprKind::Assign { target, .. } = &e.kind {
                self.other.extend(place(at, target));
            }
        }
        if functions || m.ret != Type::I32 || !called {
            self.other.insert(Place::Result(at));
        }
    }

    /// `e` gives its number to the place.
    fn write(&mut self, at: (usize, usize), only: &Only, to: Place, e: &Expr) {
        match &e.kind {
            ExprKind::Cast(c) if c.ty == Type::Char && e.ty == Type::I32 => {
                self.given.insert(to);
            }
            ExprKind::Int(n)
                if e.ty == Type::I32 && u32::try_from(*n).is_ok_and(|n| char::from_u32(n).is_some()) => {}
            ExprKind::Cond { t, e, .. } => {
                self.write(at, only, to.clone(), t);
                self.write(at, only, to, e);
            }
            _ => match self.read(at, only, e) {
                Some(from) if e.ty == Type::I32 => {
                    *self.uses.entry(from.clone()).or_default() += 1;
                    self.ways.push((from, to));
                }
                _ => {
                    self.other.insert(to);
                }
            },
        }
    }

    fn read(&self, at: (usize, usize), only: &Only, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Call { method, .. } => only.methods.get(&**method).map(|to| Place::Result(*to)),
            _ => place(at, e),
        }
    }

    fn hand(
        &mut self,
        at: (usize, usize),
        only: &Only,
        p: &Program,
        to: Option<&(usize, usize)>,
        args: &[Expr],
    ) {
        let Some(&(i, j)) = to else { return };
        for (a, q) in args.iter().zip(&p.classes[i].methods[j].params) {
            if q.ty == Type::I32 {
                self.write(at, only, Place::Local((i, j), q.name.clone()), a);
            }
        }
    }

    fn expr(&mut self, at: (usize, usize), only: &Only, p: &Program, e: &Expr) {
        if let Some(from) = self.read(at, only, e).filter(|_| e.ty == Type::I32) {
            *self.uses.entry(from.clone()).or_default() -= 1;
            self.places.insert(from);
        }
        let char = |found: &mut Self, e: &Expr, n: i32| {
            if let Some(from) = found.read(at, only, e) {
                *found.uses.entry(from).or_default() += n;
            }
        };
        match &e.kind {
            ExprKind::Cast(c) if e.ty == Type::Char => char(self, c, 2),
            ExprKind::Op(name, args) if name == "char.of_code" => char(self, &args[0], 2),
            ExprKind::Binary { op, l, r } if op.of(0, 0).is_some() => {
                let letter = |e: &Expr| match &e.kind {
                    ExprKind::Cast(c) => c.ty == Type::Char,
                    ExprKind::Int(n) => (0..0xd800).contains(n),
                    _ => self.read(at, only, e).is_some(),
                };
                let (left, right) = (letter(l), letter(r));
                if left && right {
                    char(self, l, 1);
                    char(self, r, 1);
                }
            }
            ExprKind::Assign { target, value } => {
                if let Some(to) = place(at, target) {
                    *self.uses.entry(to.clone()).or_default() += 1;
                    self.write(at, only, to, value);
                }
            }
            ExprKind::Update { target, .. } => self.other.extend(place(at, target)),
            ExprKind::Call { method, args, .. } => {
                self.hand(at, only, p, only.methods.get(&**method), args);
            }
            ExprKind::New { ctor, args } => {
                if let Type::Class(c, _) = &e.ty {
                    self.hand(at, only, p, only.constructors.get(&(&**c, &**ctor)), args);
                }
            }
            _ => {}
        }
    }

    /// The places that hold nothing but numbers of characters, and are used as those.
    fn good(self) -> HashSet<Place> {
        let mut good: HashSet<Place> =
            self.places.into_iter().filter(|q| !self.other.contains(q) && self.uses[q] >= 0).collect();
        loop {
            let before = good.len();
            let mut given: HashSet<&Place> = self.given.iter().filter(|q| good.contains(*q)).collect();
            loop {
                let known = given.len();
                let more = self.ways.iter().filter(|(from, to)| given.contains(from) && good.contains(to));
                given.extend(more.map(|(_, to)| to).collect::<Vec<_>>());
                if given.len() == known {
                    break;
                }
            }
            let bad: HashSet<Place> = good
                .iter()
                .filter(|q| {
                    !given.contains(q) || self.ways.iter().any(|(from, to)| to == *q && !good.contains(from))
                })
                .cloned()
                .collect();
            good.retain(|q| !bad.contains(q));
            if good.len() == before {
                return good;
            }
        }
    }
}
