//! An empty list that stands for none: `NONE = List.of()`, and `found != NONE` where it matters that
//! it is that very list, and not another one with nothing in it.
//!
//! What a list is by where it is, a Rust program does not say: it says that there is none. So the
//! places that such a list comes to, and that are asked about it, may hold nothing instead, and what
//! works with the elements takes none for no elements. Where nobody asks, each place gets an empty
//! list of its own: that there was one for all shows nowhere, as nothing can be put into it.

use crate::dissolve::Numbers;
use crate::infer::{Facts, fresh_empty, narrows};
use crate::ir::*;
use crate::passed::{groups, known_name};
use crate::simplify::leaves;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// What holds a value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Local(MethodKey, String),
    /// A parameter of the methods that can run in each other's place, by the one that stands for them.
    Param(MethodKey, usize),
    /// A field, or a static.
    Field(String, String),
    Result(MethodKey),
}

/// The field or the static that has such a list.
type Mark = (String, String);

/// Where a value goes.
#[derive(Clone)]
enum Way {
    To(Place),
    /// To what only looks at it.
    Read,
    /// Somewhere that is not followed.
    Away,
}

/// Where a value comes from.
enum From {
    Mark(Mark),
    Place(Place),
    /// It is a list that nothing else has yet.
    New,
    Unknown,
}

/// The program that says none where it means it, or `None` where it always does.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let (marks, plain) = marks(p);
    let own = own_lists(p, &plain);
    let with = if marks.is_empty() { None } else { with_none(own.as_ref().unwrap_or(p), f, &marks) };
    let mut out = with.or(own)?;
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// The program that has nothing where it had one of the marks, if there are such places.
fn with_none(p: &Closed, f: &Facts, marks: &BTreeMap<Mark, Expr>) -> Option<Closed> {
    let names = Names::new(p);
    let flow = Flow::new(p, &names, marks);
    let mut places: HashMap<Place, Mark> = HashMap::new();
    for mark in marks.keys() {
        if let Some(found) = flow.places(f, mark)
            && found.iter().all(|p| !places.contains_key(p))
        {
            places.extend(found.into_iter().map(|p| (p, mark.clone())));
        }
    }
    while !places.is_empty() {
        match written(p, &names, &places, marks) {
            Ok(out) => return Some(out),
            Err(failed) => places.retain(|_, mark| !failed.contains(mark)),
        }
    }
    None
}

/// The program with nothing in the places instead of the marks, or those that are needed as they are.
fn written(
    p: &Closed,
    names: &Names,
    places: &HashMap<Place, Mark>,
    marks: &BTreeMap<Mark, Expr>,
) -> Result<Closed, HashSet<Mark>> {
    let mut out = p.clone();
    let mut w = Writer {
        names,
        places,
        done: marks.iter().filter(|(m, _)| places.values().any(|x| x == *m)).collect(),
        numbers: Numbers::take(&mut out),
        method: MethodKey::default(),
        known: Vec::new(),
        inner: false,
        failed: HashSet::new(),
    };
    for (k, m) in &mut out.methods {
        w.method.clone_from(k);
        w.stmts(m.body.as_deref_mut().unwrap_or_default());
    }
    if !w.failed.is_empty() {
        return Err(w.failed);
    }
    w.numbers.give_back(&mut out);
    Ok(out)
}

/// The program with an empty list of its own at each place that names one of the constants.
fn own_lists(p: &Closed, plain: &BTreeMap<Mark, Expr>) -> Option<Closed> {
    if plain.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    let mut found = false;
    let mut own = |e: &mut Expr| {
        if let Some(was) = named(e).and_then(|mark| plain.get(&mark))
            && holds(&e.ty)
        {
            e.kind = was.kind.clone();
            numbers.renew(e);
            found = true;
        }
    };
    for m in out.methods.values_mut() {
        if let Some(body) = &mut m.body {
            rewrite_stmts(body, &mut own);
        }
    }
    numbers.give_back(&mut out);
    found.then_some(out)
}

/// Whether the expression reads a list that stands for none. Another one with nothing in it cannot be
/// told from it.
pub fn is_one(p: &Closed, e: &Expr) -> bool {
    named(e).is_some_and(|mark| marks(p).0.contains_key(&mark))
}

/// Whether the expression makes an empty list that nothing can be put into: it does not show how many
/// of them there are.
pub fn stands_alone(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, _) => name.ends_with(".of") && fresh_empty(e),
        ExprKind::Items(items) => items.is_empty() && matches!(e.ty, Type::Array(_)),
        ExprKind::NewArray(sizes) => matches!(sizes[..], [Expr { kind: ExprKind::Int(0), .. }]),
        _ => false,
    }
}

/// The fields and statics that only ever have an empty list: those that something is compared with,
/// and the statics that nothing is.
fn marks(p: &Closed) -> (BTreeMap<Mark, Expr>, BTreeMap<Mark, Expr>) {
    let mut compared: HashSet<Mark> = HashSet::new();
    let mut given: BTreeMap<Mark, Vec<&Expr>> = BTreeMap::new();
    let mut other: HashSet<Mark> = HashSet::new();
    for s in &p.statics {
        let mark = (s.class.clone(), s.name.clone());
        match &s.init {
            Some(e) => given.entry(mark).or_default().push(e),
            None => _ = other.insert(mark),
        }
    }
    for (k, m) in &p.methods {
        let mut see = |e| {
            let e: &Expr = e;
            match &e.kind {
                ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                    compared.extend([l, r].into_iter().filter(|e| holds(&e.ty)).filter_map(|e| named(e)));
                }
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } if holds(&target.ty) => {
                    let own = m.kind == MethodKind::Ctor && matches!(target.kind, ExprKind::Field { .. });
                    other.extend(named(target).filter(|mark| !own || mark.0 != k.0));
                }
                _ => {}
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    let one = |(mark, all): (&Mark, &Vec<&Expr>)| {
        let first = (*all.first()?).clone();
        all.iter().all(|e| stands_alone(e)).then(|| (mark.clone(), first))
    };
    given.retain(|mark, _| !other.contains(mark));
    let plain = given.iter().filter(|(mark, _)| !compared.contains(*mark)).filter_map(one).collect();
    compared.retain(|m| !other.contains(m));
    if compared.is_empty() {
        return (BTreeMap::new(), plain);
    }
    // What the constructors are called with.
    let args_of = std::cell::RefCell::new(HashMap::<(&str, &str), Vec<&[Expr]>>::new());
    let called = |c, ctor, args| args_of.borrow_mut().entry((c, ctor)).or_default().push(args);
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty) {
                    called(c, ctor, args);
                }
            },
            &mut |s| {
                if let StmtKind::Construct { on: Type::Class(c, _), ctor, args } = &s.kind {
                    called(c, ctor, args);
                }
            },
        );
    }
    let args_of = args_of.take();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let mut see = |e| {
            let e: &Expr = e;
            let ExprKind::Assign { target, value } = &e.kind else { return };
            let Some(mark) = named(target).filter(|mark| compared.contains(mark)) else { return };
            let given = given.entry(mark).or_default();
            let param = |n: &String| m.params.iter().position(|x| x.name == *n);
            match &value.kind {
                ExprKind::Local(n) if let Some(i) = param(n) => {
                    let calls = args_of.get(&(k.0.as_str(), k.1.as_str())).into_iter().flatten();
                    given.extend(calls.map(|args| &args[i]));
                }
                _ => given.push(value),
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    given.retain(|mark, _| compared.contains(mark));
    (given.iter().filter_map(one).collect(), plain)
}

/// Whether values of the type are lists, or something else with elements.
fn holds(ty: &Type) -> bool {
    matches!(ty, Type::Array(_) | Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..))
}

/// Whether what is of the type can have a value of the other one in it.
fn has(ty: &Type, inner: &Type) -> bool {
    let alike = |t: &Type| std::mem::discriminant(t) == std::mem::discriminant(inner);
    ty.parts().iter().any(|t| alike(t) || matches!(t, Type::Any) || has(t, inner))
}

fn named(e: &Expr) -> Option<Mark> {
    match &e.kind {
        ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    }
}

/// What the methods that can run in each other's place are called, and which parameter a local is.
pub struct Names<'a> {
    p: &'a Closed,
    groups: BTreeMap<MethodKey, MethodKey>,
    params: HashMap<(MethodKey, String), usize>,
}

impl<'a> Names<'a> {
    pub fn new(p: &'a Closed) -> Names<'a> {
        let params = p.methods.iter().flat_map(|(k, m)| {
            m.params.iter().enumerate().map(move |(i, x)| ((k.clone(), x.name.clone()), i))
        });
        Names { p, groups: groups(p), params: params.collect() }
    }

    pub fn group(&self, k: &MethodKey) -> MethodKey {
        let known = self.groups.get(k).or_else(|| {
            let owner = self.p.implementation(&k.0, &k.1)?;
            self.groups.get(&(owner, k.1.clone()))
        });
        known.unwrap_or(k).clone()
    }

    pub fn local(&self, k: &MethodKey, name: &str) -> Place {
        match self.params.get(&(k.clone(), name.to_string())) {
            Some(i) => Place::Param(self.group(k), *i),
            None => Place::Local(k.clone(), name.to_string()),
        }
    }

    /// The place that an expression reads.
    pub fn place(&self, k: &MethodKey, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Local(n) => Some(self.local(k, n)),
            ExprKind::Call { class, method, .. } => {
                Some(Place::Result(self.group(&(class.clone(), method.clone()))))
            }
            ExprKind::Assign { target, .. } => self.place(k, target),
            _ => named(e).map(|(class, name)| Place::Field(class, name)),
        }
    }
}

/// Where the lists of a program go.
struct Flow<'a> {
    p: &'a Closed,
    names: &'a Names<'a>,
    marks: &'a BTreeMap<Mark, Expr>,
    /// What each place gets.
    sources: HashMap<Place, Vec<(MethodKey, &'a Expr)>>,
    /// What is compared with each mark.
    compared: HashMap<Mark, Vec<(MethodKey, &'a Expr)>>,
    /// What is asked whether it is there.
    asked: Vec<(MethodKey, &'a Expr)>,
    away: Vec<(MethodKey, &'a Expr)>,
    /// Places that get something that is not seen here.
    open: HashSet<Place>,
}

impl<'a> Flow<'a> {
    fn new(p: &'a Closed, names: &'a Names<'a>, marks: &'a BTreeMap<Mark, Expr>) -> Flow<'a> {
        let mut flow = Flow {
            p,
            names,
            marks,
            sources: HashMap::new(),
            compared: HashMap::new(),
            asked: Vec::new(),
            away: Vec::new(),
            open: HashSet::new(),
        };
        flow.program();
        flow
    }

    fn program(&mut self) {
        let p = self.p;
        for (k, m) in &p.methods {
            if *k == p.entry || known_name(&k.1) {
                self.opens(k);
            }
            self.stmts(k, m.body.as_deref().unwrap_or_default(), false);
        }
        let nobody = MethodKey::default();
        for s in &p.statics {
            if let Some(e) = &s.init {
                let place = Place::Field(s.class.clone(), s.name.clone());
                self.goes(&nobody, e, Way::To(place));
            }
        }
        for (name, c) in &p.classes {
            for constant in &c.constants {
                self.opens(&(constant.class.as_ref().unwrap_or(name).clone(), constant.ctor.clone()));
                constant.args.iter().for_each(|a| self.goes(&nobody, a, Way::Away));
            }
        }
    }

    /// Something else calls the method, too.
    fn opens(&mut self, k: &MethodKey) {
        let group = self.names.group(k);
        let most = self.p.methods.iter().filter(|(m, _)| self.names.group(m) == group);
        let most = most.map(|(_, m)| m.params.len()).max().unwrap_or(0);
        self.open.extend((0..most).map(|i| Place::Param(group.clone(), i)));
        self.open.insert(Place::Result(group));
    }

    fn stmts(&mut self, k: &MethodKey, body: &'a [Stmt], inner: bool) {
        body.iter().for_each(|s| self.stmt(k, s, inner));
    }

    fn stmt(&mut self, k: &MethodKey, s: &'a Stmt, inner: bool) {
        match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => {
                self.goes(k, e, Way::To(self.names.local(k, name)));
            }
            StmtKind::Return(Some(e)) if !inner => {
                self.goes(k, e, Way::To(Place::Result(self.names.group(k))))
            }
            StmtKind::Return(Some(e)) | StmtKind::Yield(e) => self.goes(k, e, Way::Away),
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                self.given(k, &(c.clone(), ctor.clone()), args);
            }
            _ => {
                if let StmtKind::Each { name, .. } = &s.kind {
                    self.open.insert(self.names.local(k, name));
                }
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.goes(k, e, Way::Read));
                stmts.into_iter().for_each(|s| self.stmt(k, s, inner));
            }
        }
    }

    fn given(&mut self, k: &MethodKey, to: &MethodKey, args: &'a [Expr]) {
        let group = self.names.group(to);
        for (i, a) in args.iter().enumerate() {
            self.goes(k, a, Way::To(Place::Param(group.clone(), i)));
        }
    }

    fn goes(&mut self, k: &MethodKey, e: &'a Expr, way: Way) {
        match &e.kind {
            ExprKind::Cond { c, t, e } => {
                self.goes(k, c, Way::Read);
                self.goes(k, t, way.clone());
                return self.goes(k, e, way);
            }
            ExprKind::Cast(inner) if holds(&inner.ty) => return self.goes(k, inner, way),
            _ => {}
        }
        if holds(&e.ty) || matches!(e.kind, ExprKind::Null) {
            match way {
                Way::To(place) => self.sources.entry(place).or_default().push((k.clone(), e)),
                Way::Read => {}
                Way::Away => self.away.push((k.clone(), e)),
            }
        }
        match &e.kind {
            ExprKind::Assign { target, value } => {
                match self.names.place(k, target).filter(|_| !matches!(target.kind, ExprKind::Index { .. })) {
                    Some(place) => self.goes(k, value, Way::To(place)),
                    None => self.goes(k, value, Way::Away),
                }
                children(target, &mut |e| self.goes(k, e, Way::Read), &mut |_| {});
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if holds(&l.ty) || holds(&r.ty) => {
                for (a, b) in [(l, r), (r, l)] {
                    match named(b).filter(|m| self.marks.contains_key(m)) {
                        Some(mark) => self.compared.entry(mark).or_default().push((k.clone(), a)),
                        None if matches!(b.kind, ExprKind::Null) => self.asked.push((k.clone(), a)),
                        None => {}
                    }
                    self.goes(k, a, Way::Read);
                }
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                recv.iter().for_each(|r| self.goes(k, r, Way::Read));
                self.given(k, &(class.clone(), method.clone()), args);
            }
            ExprKind::New { ctor, args } => match &e.ty {
                Type::Class(c, _) => self.given(k, &(c.clone(), ctor.clone()), args),
                _ => args.iter().for_each(|a| self.goes(k, a, Way::Away)),
            },
            ExprKind::Op(name, args) => {
                for (i, a) in args.iter().enumerate() {
                    let others = args.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| &o.ty);
                    let kept = i == 0 && alike(&a.ty, &e.ty) && !makes_new(name)
                        || others.chain([&e.ty]).any(|t| has(t, &a.ty));
                    self.goes(k, a, if kept { Way::Away } else { Way::Read });
                }
            }
            ExprKind::Items(args) | ExprKind::NewArray(args) => {
                args.iter().for_each(|a| self.goes(k, a, Way::Away));
            }
            ExprKind::Match { subject, .. } => {
                self.goes(k, subject, Way::Away);
                let mut stmts = Vec::new();
                children(e, &mut |_| {}, &mut |s| stmts.push(s));
                stmts.into_iter().for_each(|s| self.stmt(k, s, false));
            }
            ExprKind::Lambda { params, body, method } => {
                self.open.extend(params.iter().map(|x| self.names.local(k, &x.name)));
                if let (Some(method), Type::Class(c, _)) = (method, &e.ty) {
                    self.opens(&(c.clone(), method.clone()));
                }
                self.stmts(k, body, true);
            }
            _ => {
                let mut exprs = Vec::new();
                children(e, &mut |e| exprs.push(e), &mut |_| {});
                exprs.into_iter().for_each(|e| self.goes(k, e, Way::Read));
            }
        }
    }

    fn from(&self, k: &MethodKey, e: &Expr, mark: &Mark) -> From {
        if let Some(m) = named(e).filter(|m| self.marks.contains_key(m)) {
            return From::Mark(m);
        }
        match &e.kind {
            // Java has one empty list for all of these.
            ExprKind::Op(..) if stands_alone(e) && matches!(self.marks[mark].kind, ExprKind::Op(..)) => {
                From::Mark(mark.clone())
            }
            ExprKind::Op(name, args)
                if args.iter().any(|a| has(&a.ty, &e.ty) || alike(&a.ty, &e.ty) && !makes_new(name)) =>
            {
                From::Unknown
            }
            ExprKind::Op(..) | ExprKind::Items(_) | ExprKind::NewArray(_) | ExprKind::Null => From::New,
            _ => self.names.place(k, e).map_or(From::Unknown, From::Place),
        }
    }

    /// The places that have the list which is the mark, or another one, and that are asked which;
    /// or `None` where that cannot be told of all.
    fn places(&self, f: &Facts, mark: &Mark) -> Option<HashSet<Place>> {
        let compared = self.compared.get(mark)?;
        let mut asked: HashSet<Place> = HashSet::new();
        let mut unknown = false;
        let mut work: Vec<Place> = Vec::new();
        for (k, e) in compared {
            let From::Place(place) = self.from(k, e, mark) else { return None };
            work.push(place);
        }
        while let Some(place) = work.pop() {
            if !asked.insert(place.clone()) {
                continue;
            }
            let sources = self.sources.get(&place);
            unknown |= sources.is_none() || self.open.contains(&place);
            for (k, e) in sources.into_iter().flatten() {
                match self.from(k, e, mark) {
                    From::Place(p) => work.push(p),
                    From::Unknown => unknown = true,
                    From::Mark(_) | From::New => {}
                }
            }
        }
        let mut found: HashSet<Place> = HashSet::new();
        loop {
            let more: Vec<Place> = self
                .sources
                .iter()
                .filter(|(p, _)| !found.contains(*p))
                .filter(|(_, all)| {
                    all.iter().any(|(k, e)| match self.from(k, e, mark) {
                        From::Mark(m) => m == *mark,
                        From::Place(p) => found.contains(&p),
                        _ => false,
                    })
                })
                .map(|(p, _)| p.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            found.extend(more);
        }
        let has_it = |k: &MethodKey, e: &Expr| match self.from(k, e, mark) {
            From::Mark(m) => m == *mark,
            From::Place(p) => found.contains(&p),
            _ => false,
        };
        // It could come back from there.
        if unknown && self.away.iter().any(|(k, e)| has_it(k, e)) {
            return None;
        }
        let both: HashSet<Place> = found.iter().filter(|p| asked.contains(*p)).cloned().collect();
        let fine = compared
            .iter()
            .all(|(k, e)| matches!(self.from(k, e, mark), From::Place(p) if both.contains(&p)))
            && both.iter().all(|p| !self.open.contains(p) && self.is_there(f, p))
            && !self.asked.iter().any(|(k, e)| self.names.place(k, e).is_some_and(|p| both.contains(&p)))
            && both
                .iter()
                .flat_map(|p| &self.sources[p])
                .all(|(k, e)| !matches!(self.from(k, e, mark), From::Mark(m) if m != *mark));
        fine.then_some(both)
    }

    /// Whether there is always a list in the place.
    fn is_there(&self, f: &Facts, place: &Place) -> bool {
        let group = |g: &MethodKey| {
            let g = g.clone();
            self.p.methods.iter().filter(move |(k, _)| self.names.group(k) == g)
        };
        let known = |t: Option<&crate::infer::Ty>| t.is_some_and(|t| !f.null(*t));
        match place {
            Place::Local(k, n) => known(f.locals.get(&(k.clone(), n.clone()))),
            Place::Param(g, i) => group(g).all(|(k, m)| {
                m.params.get(*i).is_some_and(|x| known(f.locals.get(&(k.clone(), x.name.clone()))))
            }),
            Place::Field(c, n) => {
                let key = (c.clone(), n.clone());
                known(f.fields.get(&key).or_else(|| f.statics.get(&key)))
            }
            Place::Result(g) => group(g).all(|(k, _)| known(f.returns.get(k))),
        }
    }
}

/// Whether the operation gives a list that nothing else has, and not the one that it is given.
fn makes_new(op: &str) -> bool {
    let what = op.split('.').next_back().unwrap_or_default();
    ["new", "of", "copy", "clone", "sub", "slice", "sorted", "reversed"].iter().any(|w| what.starts_with(w))
}

fn alike(a: &Type, b: &Type) -> bool {
    holds(a) && std::mem::discriminant(a) == std::mem::discriminant(b)
}

struct Writer<'a> {
    names: &'a Names<'a>,
    places: &'a HashMap<Place, Mark>,
    /// The marks that are none from now on, and what they were.
    done: HashMap<&'a Mark, &'a Expr>,
    numbers: Numbers,
    method: MethodKey,
    /// The locals that are there for sure.
    known: Vec<String>,
    /// Whether the statements are those of a function value.
    inner: bool,
    /// The marks that are needed as they are somewhere.
    failed: HashSet<Mark>,
}

impl Writer<'_> {
    fn stmts(&mut self, body: &mut [Stmt]) {
        let before = self.known.len();
        let never_set = |name: &str, body: &[Stmt]| {
            let mut set = false;
            walk(
                body,
                &mut |e| {
                    set |= matches!(&e.kind, ExprKind::Assign { target, .. }
                        if matches!(&target.kind, ExprKind::Local(n) if n == name));
                },
                &mut |_| {},
            );
            !set
        };
        for i in 0..body.len() {
            let (s, rest) = body[i..].split_first_mut().expect("there is one");
            self.stmt(s);
            // `if (found == NONE) return;`
            if let StmtKind::If { c, t, e } = &s.kind
                && e.is_empty()
                && leaves(t)
            {
                self.known.extend(narrows(c, false).into_iter().filter(|n| never_set(n, rest)));
            }
        }
        self.known.truncate(before);
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Let { name, init: Some(e), .. } => {
                let to = self.names.local(&self.method, name);
                self.goes(e, Some(&to));
            }
            StmtKind::Return(Some(e)) => {
                let to = Place::Result(self.names.group(&self.method));
                self.goes(e, (!self.inner).then_some(&to));
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                let to = (c.clone(), ctor.clone());
                self.given(&to, args);
            }
            StmtKind::Expr(e) => self.parts(e),
            StmtKind::If { c, t, e } => {
                self.goes(c, None);
                self.with(narrows(c, true), |w| w.stmts(t));
                self.with(narrows(c, false), |w| w.stmts(e));
            }
            _ => {
                own_exprs(s, &mut |e| self.goes(e, None));
                own_bodies(s, &mut |b| self.stmts(b));
            }
        }
    }

    fn with(&mut self, known: Vec<String>, f: impl FnOnce(&mut Self)) {
        let before = self.known.len();
        self.known.extend(known);
        f(self);
        self.known.truncate(before);
    }

    fn given(&mut self, to: &MethodKey, args: &mut [Expr]) {
        let group = self.names.group(to);
        for (i, a) in args.iter_mut().enumerate() {
            self.goes(a, Some(&Place::Param(group.clone(), i)));
        }
    }

    fn goes(&mut self, e: &mut Expr, to: Option<&Place>) {
        let none = to.and_then(|p| self.places.get(p));
        match &mut e.kind {
            ExprKind::Cond { c, t, e } => {
                self.goes(c, None);
                self.with(narrows(c, true), |w| w.goes(t, to));
                return self.with(narrows(c, false), |w| w.goes(e, to));
            }
            ExprKind::Cast(inner) if holds(&inner.ty) => return self.goes(inner, to),
            _ => {}
        }
        if let Some(mark) = named(e)
            && let Some(was) = self.done.get(&mark)
        {
            e.kind = if none.is_some() { ExprKind::Null } else { was.kind.clone() };
            return self.numbers.renew(e);
        }
        if none.is_some_and(|m| matches!(self.done[m].kind, ExprKind::Op(..))) && stands_alone(e) {
            e.kind = ExprKind::Null;
            return;
        }
        let from = self.names.place(&self.method, e).filter(|p| self.places.contains_key(p));
        let there = matches!(&e.kind, ExprKind::Local(n) if self.known.contains(n));
        self.parts(e);
        let Some(mark) = from.filter(|_| none.is_none() && !there).map(|p| &self.places[&p]) else { return };
        if !crate::infer::pure(e) {
            self.failed.insert(mark.clone());
            return;
        }
        let mut new = |kind: ExprKind, ty: Type| Expr { id: self.numbers.id(), ty, line: e.line, kind };
        let missing = ExprKind::Binary {
            op: BinOp::Eq,
            l: Box::new(new(e.kind.clone(), e.ty.clone())),
            r: Box::new(new(ExprKind::Null, e.ty.clone())),
        };
        let c = Box::new(new(missing, Type::Bool));
        let t = Box::new(new(self.done[mark].kind.clone(), e.ty.clone()));
        let there = Box::new(new(e.kind.clone(), e.ty.clone()));
        e.kind = ExprKind::Cond { c, t, e: there };
        self.numbers.renew(e);
    }

    /// What is in the expression, whatever happens to its value.
    fn parts(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Assign { target, value } => {
                let to = self.names.place(&self.method, target);
                self.goes(value, to.as_ref());
                self.parts(target);
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if holds(&l.ty) || holds(&r.ty) => {
                for e in [l, r] {
                    match named(e).filter(|m| self.done.contains_key(m)) {
                        Some(_) => e.kind = ExprKind::Null,
                        None => self.parts(e),
                    }
                }
            }
            // There is no element in an empty one: that fails, however it is said.
            ExprKind::Index { array, index } => {
                match named(array).filter(|m| self.done.contains_key(m)) {
                    Some(_) => self.goes(array, None),
                    None => self.parts(array),
                }
                self.goes(index, None);
            }
            ExprKind::Logic { and, l, r } => {
                self.goes(l, None);
                self.with(narrows(l, *and), |w| w.goes(r, None));
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                recv.iter_mut().for_each(|r| self.goes(r, None));
                let to = (class.clone(), method.clone());
                self.given(&to, args);
            }
            ExprKind::New { ctor, args } if matches!(e.ty, Type::Class(..)) => {
                let Type::Class(c, _) = &e.ty else { return };
                let to = (c.clone(), ctor.clone());
                self.given(&to, args);
            }
            ExprKind::Match { subject, arms } => {
                self.goes(subject, None);
                for arm in arms {
                    arm.guard.iter_mut().for_each(|g| self.goes(g, None));
                    self.stmts(&mut arm.body);
                }
            }
            ExprKind::Lambda { body, .. } => {
                let outer = std::mem::replace(&mut self.inner, true);
                self.stmts(body);
                self.inner = outer;
            }
            _ => children_mut(e, &mut |e| self.goes(e, None), &mut |_| {}),
        }
    }
}
