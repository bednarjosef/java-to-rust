//! Objects that know whose they are. A parser keeps the state that it is in, and each state has a
//! field that leads back to the parser: `state.produce()` reads `this.parser.scanner`. Whoever asks a
//! state for something got it from the parser, though, so the parser is at hand there. It goes along,
//! `state.produce(parser)`, and the state has no field for it. The parser can own its states then, and
//! one that has nothing else is only a name.
//!
//! To know that, each value that can be such an object is followed through its method: what a parser's
//! field holds belongs to that parser, what a state's field holds belongs to whom the state belongs to,
//! what a method is given and gives belongs to whom its object does, and so on. Where a value comes
//! from two of them, or goes where nobody can tell any more, its classes keep their fields.

use crate::dissolve::Numbers;
use crate::infer::pure;
use crate::ir::*;
use crate::passed::{groups, known_name};
use crate::specialize::{Closed, MethodKey, form};
use hashbrown::{HashMap, HashSet};
use std::cell::OnceCell;
use std::collections::BTreeSet;

type FieldKey = (String, String);

/// The program without such fields, or `None` where it has none.
pub fn improve(p: &Closed) -> Option<Closed> {
    // What a thread locks, it finds by the fields that lead there.
    if crate::renewed::at_once(p) {
        return None;
    }
    let mut out: Option<Closed> = None;
    let mut known = Known::default();
    // A team can be the company's once its people do not lead back to it.
    loop {
        let mut again = false;
        for of in owners(out.as_ref().unwrap_or(p)) {
            if let Some(with) = without(out.as_ref().unwrap_or(p), &of, &known) {
                (out, again) = (Some(with), true);
                known = Known::default();
            }
        }
        if !again {
            return out;
        }
    }
}

/// What is asked of a program for each class.
#[derive(Default)]
struct Known {
    /// The fields that get a value outside of constructors.
    changed: OnceCell<HashSet<FieldKey>>,
    /// The methods that a call cannot tell apart, by the one that stands for them.
    groups: OnceCell<HashMap<MethodKey, MethodKey>>,
    /// Where the objects of each class are made.
    makers: OnceCell<HashMap<String, Makers>>,
}

/// The classes that a field leads back to from an object that they hold.
fn owners(p: &Closed) -> Vec<String> {
    let mut all: BTreeSet<&str> = BTreeSet::new();
    for f in p.classes.values().flat_map(|c| &c.fields).filter(|f| !f.is_static) {
        if let Type::Class(c, _) = &f.ty
            && p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Class)
            && !p.lone.contains(c)
        {
            all.insert(c);
        }
    }
    all.into_iter().map(str::to_string).collect()
}

/// Whose an object is, in the words of the method that has it.
#[derive(Clone, PartialEq, Debug)]
enum Owner {
    /// The method's own object, or that which its object, and all that it is given, belongs to.
    Own,
    /// What a local of the method has.
    Local(String),
    /// What a field has that keeps its value, by what it says and how it is found.
    Place(String, Box<Expr>),
}

/// How a method knows whose the objects are that it is given.
#[derive(Clone, PartialEq, Debug)]
enum Way {
    /// It is a method of the owner.
    This,
    /// This parameter has always been the owner.
    Param(String),
    /// It can be given the owner.
    New,
    /// It cannot.
    Never,
}

/// Something that needs to know the owner.
struct Ask {
    id: ExprId,
    /// Whose what it is about is.
    term: usize,
    /// The method that is called with it, or nothing for the field that is read.
    call: Option<MethodKey>,
    ty: Type,
}

/// What a method asks for: by the expression, and with the method that is called.
type Asked = Vec<(ExprId, Option<Owner>, Option<MethodKey>)>;

/// What is known of a class that others belong to.
struct Family<'a> {
    p: &'a Closed,
    of: &'a str,
    /// The fields that lead back.
    fields: BTreeSet<FieldKey>,
    /// The classes of the objects that have one.
    members: HashSet<&'a str>,
    /// What a variable can be of that holds a member.
    like: HashSet<&'a str>,
    /// The fields that get a value outside of constructors.
    changed: &'a HashSet<FieldKey>,
}

/// The program where the objects that belong to one of this class do not know which.
fn without(p: &Closed, of: &str, known: &Known) -> Option<Closed> {
    let changed = known.changed.get_or_init(|| changed(p));
    let mut fields: BTreeSet<FieldKey> = BTreeSet::new();
    for (name, c) in &p.classes {
        let kin = p.extends(name, of) || p.extends(of, name);
        let back = |f: &&Field| {
            !f.is_static
                && matches!(&f.ty, Type::Class(c, _) if c == of)
                && !changed.contains(&(name.clone(), f.name.clone()))
        };
        if !kin && matches!(c.kind, ClassKind::Class) {
            fields.extend(c.fields.iter().filter(back).map(|f| (name.clone(), f.name.clone())));
        }
    }
    while !fields.is_empty() {
        let family = Family::new(p, of, fields.clone(), changed, known.makers.get_or_init(|| makers(p)))?;
        let groups = known.groups.get_or_init(|| groups(p).into_iter().collect());
        match family.asked(groups) {
            Ok((asked, needing)) => return family.rewritten(groups, &asked, &needing),
            Err(bad) => {
                let before = fields.len();
                let gone: HashSet<&str> = bad.iter().flat_map(|c| p.all_supers(c)).collect();
                fields.retain(|(c, _)| !gone.contains(c.as_str()));
                if fields.len() == before {
                    return None;
                }
            }
        }
    }
    None
}

/// The fields that get a value somewhere else than in a constructor of their class.
fn changed(p: &Closed) -> HashSet<FieldKey> {
    let mut out = HashSet::new();
    for ((of, _), m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { obj, class, name } = &target.kind
                    && !(m.kind == MethodKind::Ctor
                        && matches!(obj.kind, ExprKind::This)
                        && p.extends(of, class))
                {
                    out.insert((class.clone(), name.clone()));
                }
            },
            &mut |_| {},
        );
    }
    out
}

/// Where the objects of a class are made.
#[derive(Default)]
struct Makers {
    /// By how many expressions.
    places: usize,
    /// The classes of the objects that make them and give themselves with that.
    own: BTreeSet<String>,
    /// Whether that is not so somewhere.
    others: bool,
}

fn makers(p: &Closed) -> HashMap<String, Makers> {
    let mut out: HashMap<String, Makers> = HashMap::new();
    let mut see = |of: &str, e: &Expr| {
        if let (ExprKind::New { args, .. }, Type::Class(c, _)) = (&e.kind, &e.ty) {
            let m = out.entry(c.clone()).or_default();
            m.places += 1;
            if args.iter().any(|a| matches!(a.kind, ExprKind::This)) {
                m.own.insert(of.to_string());
            } else {
                m.others = true;
            }
        }
    };
    for e in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(e, &mut |e| see("", e), &mut |_| {});
    }
    for ((of, _), m) in &p.methods {
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| see(of, e), &mut |_| {});
    }
    out
}

impl<'a> Family<'a> {
    fn new(
        p: &'a Closed,
        of: &'a str,
        fields: BTreeSet<FieldKey>,
        changed: &'a HashSet<FieldKey>,
        makers: &HashMap<String, Makers>,
    ) -> Option<Family<'a>> {
        let has = |c: &str| {
            p.all_supers(c)
                .iter()
                .any(|s| fields.range((s.to_string(), String::new())..).next().is_some_and(|f| f.0 == *s))
        };
        let members: HashSet<&str> = p.created.iter().map(String::as_str).filter(|c| has(c)).collect();
        let like: HashSet<&str> = members.iter().flat_map(|c| p.all_supers(c)).collect();
        let family = Family { p, of, fields, members, like, changed };
        // It is a way back only if there is one there.
        let holds = |(name, c): (&String, &Class)| {
            (family.is_owner(name) || family.members.contains(name.as_str()))
                && c.fields.iter().any(|f| !f.is_static && family.is_like(&f.ty))
        };
        // Or they are something passing that a list makes to walk it, and nobody keeps one.
        let kept = || {
            let fields = p.classes.values().flat_map(|c| c.fields.iter().map(|f| &f.ty));
            fields.chain(p.statics.iter().map(|s| &s.ty)).any(|t| family.is_like(t))
        };
        let passing = |c: &&str| {
            let by = makers.get(*c);
            by.is_some_and(|m| m.places > 1 || m.own.iter().all(|by| family.is_owner(by)) && !m.others)
        };
        let changes = || {
            p.all_supers(of).iter().any(|s| {
                p.classes[*s].fields.iter().any(|f| changed.contains(&(s.to_string(), f.name.clone())))
            })
        };
        (p.classes.iter().any(holds) || family.members.iter().all(passing) && changes() && !kept())
            .then_some(family)
    }

    fn is_owner(&self, class: &str) -> bool {
        self.p.extends(class, self.of)
    }

    fn is_owner_type(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c, _) if self.is_owner(c))
    }

    /// Whether a value of the type can be a member, or hold one.
    fn is_like(&self, t: &Type) -> bool {
        match t {
            Type::Class(c, _) => self.like.contains(c.as_str()),
            t => t.parts().iter().any(|t| self.is_like(t)),
        }
    }

    /// Whether a method of the class tells whose its values are by its own object.
    fn is_kin(&self, class: &str) -> bool {
        self.like.contains(class) && !self.p.extends(self.of, class)
    }

    /// The members that a value of the type can be or hold.
    fn within(&self, t: &Type, out: &mut BTreeSet<String>) {
        match t {
            Type::Any => out.extend(self.members.iter().map(ToString::to_string)),
            Type::Class(c, _) => {
                let of = self.members.iter().filter(|m| self.p.extends(m, c));
                out.extend(of.map(ToString::to_string));
            }
            t => t.parts().iter().for_each(|t| self.within(t, out)),
        }
    }

    /// The parameter that has always been the owner.
    fn given(&self, k: &MethodKey, m: &Method) -> Option<usize> {
        if m.kind != MethodKind::Static && (self.is_owner(&k.0) || self.is_kin(&k.0)) {
            return None;
        }
        let mut all = m.params.iter().enumerate().filter(|(_, q)| self.is_owner_type(&q.ty));
        let (Some((at, _)), None) = (all.next(), all.next()) else { return None };
        Some(at)
    }

    /// How the method knows whose the objects are that it is given.
    fn way(&self, k: &MethodKey, m: &Method) -> Way {
        if m.kind != MethodKind::Static && self.is_owner(&k.0) {
            return Way::This;
        }
        if m.kind == MethodKind::Ctor && self.members.contains(k.0.as_str()) {
            return self.made_for(m).map_or(Way::Never, Way::Param);
        }
        match self.given(k, m) {
            Some(at) => Way::Param(m.params[at].name.clone()),
            None if m.kind == MethodKind::Ctor || *k == self.p.entry || known_name(&k.1) => Way::Never,
            None => Way::New,
        }
    }

    /// The parameter of a member's constructor that says whose it is.
    fn made_for(&self, m: &Method) -> Option<String> {
        let mut from = None;
        for s in m.body.as_deref().unwrap_or_default() {
            if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
                && let ExprKind::Field { obj, class, name } = &target.kind
                && matches!(obj.kind, ExprKind::This)
                && self.fields.contains(&(class.clone(), name.clone()))
            {
                let ExprKind::Local(n) = &value.kind else { return None };
                if from.is_some_and(|from| from != n) || !m.params.iter().any(|q| q.name == *n) {
                    return None;
                }
                from = Some(n);
            }
        }
        from.cloned()
    }

    /// What each method asks, and the methods that have to be given the owner for that, by the one that
    /// stands for all that a call cannot tell apart. Or the members that do not always have one that is
    /// at hand.
    #[allow(clippy::type_complexity)]
    fn asked(
        &self,
        groups: &HashMap<MethodKey, MethodKey>,
    ) -> Result<(HashMap<&'a MethodKey, Asked>, HashSet<MethodKey>), BTreeSet<String>> {
        let mut bad = BTreeSet::new();
        let mut all: HashMap<&MethodKey, Asked> = HashMap::new();
        let mut lambdas: HashSet<&str> = HashSet::new();
        for (k, m) in &self.p.methods {
            let mut look = Look::new(self, k, m, &mut bad);
            look.method();
            lambdas.extend(look.lambdas.drain(..));
            let asked = look.solved();
            if !asked.is_empty() {
                all.insert(k, asked);
            }
        }
        // What is there before anything runs, or as long as an enum is, belongs to nobody.
        let first = self.p.statics.iter().filter_map(|s| s.init.as_ref());
        let constants = self.p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
        for e in first.chain(constants) {
            let mut see = |e: &Expr| {
                if self.is_like(&e.ty) {
                    self.within(&e.ty, &mut bad);
                }
            };
            walk_expr(e, &mut see, &mut |_| {});
        }
        if !bad.is_empty() {
            return Err(bad);
        }
        let group = |k: &MethodKey| {
            groups.get(k).cloned().or_else(|| {
                let owner = self.p.implementation(&k.0, &k.1)?;
                groups.get(&(owner, k.1.clone())).cloned()
            })
        };
        let mut needing: HashSet<MethodKey> = HashSet::new();
        loop {
            let mut new: HashSet<MethodKey> = HashSet::new();
            for (k, asked) in &all {
                let own = |(_, owner, call): &(ExprId, Option<Owner>, Option<MethodKey>)| {
                    *owner == Some(Owner::Own)
                        && call.as_ref().is_none_or(|c| group(c).is_some_and(|g| needing.contains(&g)))
                };
                if asked.iter().any(own)
                    && !matches!(self.way(k, &self.p.methods[*k]), Way::This | Way::Param(_))
                {
                    new.extend(group(k).filter(|g| !needing.contains(g)));
                }
            }
            if new.is_empty() {
                break;
            }
            needing.extend(new);
        }
        for (_, owner, call) in all.values().flatten() {
            // Whose the object is that is asked, or what the call is given, is not known there.
            if let (None, Some(c)) = (owner, call)
                && group(c).is_some_and(|g| needing.contains(&g))
            {
                self.away(&c.0, &mut bad);
            }
        }
        // All of the methods that such a call can run take it.
        let unsaid: HashSet<&MethodKey> = self.p.unsaid().collect();
        let library = |c: &str| self.p.all_supers(c).iter().any(|s| !self.p.classes.contains_key(*s));
        for (k, g) in groups {
            if !needing.contains(g) {
                continue;
            }
            let never = self.p.methods.get(k).is_some_and(|m| self.way(k, m) != Way::New)
                || lambdas.contains(k.0.as_str())
                || unsaid.contains(k)
                || library(&k.0);
            if never {
                self.away(&k.0, &mut bad);
            }
        }
        if bad.is_empty() { Ok((all, needing)) } else { Err(bad) }
    }

    /// The members that a method of the class can be about.
    fn away(&self, class: &str, bad: &mut BTreeSet<String>) {
        let of = Type::Class(class.to_string(), Vec::new());
        self.within(if self.is_like(&of) { &of } else { &Type::Any }, bad);
    }

    fn rewritten(
        &self,
        groups: &HashMap<MethodKey, MethodKey>,
        asked: &HashMap<&MethodKey, Asked>,
        needing: &HashSet<MethodKey>,
    ) -> Option<Closed> {
        let mut out = self.p.clone();
        let mut numbers = Numbers::take(&mut out);
        let ty = Type::Class(self.of.to_string(), Vec::new());
        let short = &self.p.classes[self.of].short;
        let name: String = short
            .chars()
            .next()
            .into_iter()
            .flat_map(char::to_lowercase)
            .chain(short.chars().skip(1))
            .collect();
        let group = |k: &MethodKey| {
            groups.get(k).cloned().or_else(|| {
                let owner = self.p.implementation(&k.0, &k.1)?;
                groups.get(&(owner, k.1.clone())).cloned()
            })
        };
        for (k, m) in &mut out.methods {
            let way = self.way(k, m);
            let mut own = match &way {
                Way::Param(n) => Some(n.clone()),
                _ => None,
            };
            if group(k).is_some_and(|g| needing.contains(&g)) {
                let new = numbers.name(&name);
                m.params.push(Param { name: new.clone(), ty: ty.clone() });
                own = Some(new);
            }
            let (Some(asked), Some(body)) = (asked.get(k), &mut m.body) else { continue };
            let mut to: HashMap<ExprId, (Expr, bool)> = HashMap::new();
            for (id, owner, call) in asked {
                let Some(owner) = owner else { continue };
                if call.as_ref().is_some_and(|c| !group(c).is_some_and(|g| needing.contains(&g))) {
                    continue;
                }
                let local = |n: &str| ExprKind::Local(n.to_string());
                let e = |kind| Expr { id: 0, ty: ty.clone(), line: m.line, kind };
                let from = match (owner, &way, &own) {
                    (Owner::Place(_, e), ..) => (**e).clone(),
                    (Owner::Local(n), ..) => e(local(n)),
                    (Owner::Own, Way::This, _) => {
                        Expr { ty: Type::Class(k.0.clone(), Vec::new()), ..e(ExprKind::This) }
                    }
                    (Owner::Own, _, Some(n)) => e(local(n)),
                    (Owner::Own, ..) => return None,
                };
                to.insert(*id, (from, call.is_some()));
            }
            rewrite_stmts(body, &mut |e| {
                let Some((from, call)) = to.get(&e.id) else { return };
                let mut from = Expr { line: e.line, ..from.clone() };
                numbers.renew(&mut from);
                match &mut e.kind {
                    ExprKind::Call { args, .. } if *call => args.push(from),
                    _ => *e = from,
                }
            });
        }
        numbers.give_back(&mut out);
        let fields: Vec<FieldKey> = self.fields.iter().cloned().collect();
        crate::dissolve::without(&out, &fields)
    }
}

/// The owners of the values of a method.
struct Look<'f, 'a> {
    f: &'f Family<'a>,
    k: &'a MethodKey,
    m: &'a Method,
    way: Way,
    /// Those that have the same owner lead to one of them, which has it if it is known.
    up: Vec<usize>,
    known: Vec<Option<Owner>>,
    /// The locals that can hold members, with the locals that were there before them.
    locals: HashMap<String, (usize, BTreeSet<String>, Type)>,
    /// What the locals that are owners are called first: another name for one is the same one.
    names: HashMap<String, Option<Owner>>,
    /// The locals that are owners, or lead to one, and are there.
    there: Vec<String>,
    /// Where what is given back goes, by function or `match`.
    gives: Vec<Option<usize>>,
    yields: Vec<Option<usize>>,
    asks: Vec<Ask>,
    /// The interfaces that functions stand for.
    lambdas: Vec<&'a str>,
    bad: &'f mut BTreeSet<String>,
}

impl<'f, 'a> Look<'f, 'a> {
    fn new(
        f: &'f Family<'a>,
        k: &'a MethodKey,
        m: &'a Method,
        bad: &'f mut BTreeSet<String>,
    ) -> Look<'f, 'a> {
        Look {
            f,
            k,
            m,
            way: f.way(k, m),
            up: Vec::new(),
            known: Vec::new(),
            locals: HashMap::new(),
            names: HashMap::new(),
            there: Vec::new(),
            gives: Vec::new(),
            yields: Vec::new(),
            asks: Vec::new(),
            lambdas: Vec::new(),
            bad,
        }
    }

    fn fresh(&mut self) -> usize {
        self.up.push(self.up.len());
        self.known.push(None);
        self.up.len() - 1
    }

    fn of(&mut self, owner: Owner) -> usize {
        let t = self.fresh();
        self.known[t] = Some(owner);
        t
    }

    fn root(&mut self, mut t: usize) -> usize {
        while self.up[t] != t {
            self.up[t] = self.up[self.up[t]];
            t = self.up[t];
        }
        t
    }

    /// Notes that nobody can tell any more whose a value of the type is.
    fn lost(&mut self, ty: &Type) {
        self.f.within(ty, self.bad);
    }

    /// Notes that two values, of these types, belong to the same one.
    fn same(&mut self, a: (usize, &Type), b: (usize, &Type)) {
        let (x, y) = (self.root(a.0), self.root(b.0));
        if x == y {
            return;
        }
        if let (Some(m), Some(n)) = (&self.known[x], &self.known[y])
            && m != n
        {
            self.lost(a.1);
            self.lost(b.1);
            return;
        }
        let known = self.known[x].take().or_else(|| self.known[y].take());
        self.up[x] = y;
        self.known[y] = known;
    }

    /// The method from its start.
    fn method(&mut self) {
        let m = self.m;
        let assigned: HashSet<&str> = assigned(m.body.as_deref().unwrap_or_default());
        for q in &m.params {
            if self.f.is_owner_type(&q.ty) {
                let own = self.way == Way::Param(q.name.clone());
                let owner = if own { Owner::Own } else { Owner::Local(q.name.clone()) };
                let keeps = !assigned.contains(q.name.as_str());
                if !keeps && own {
                    self.lost(&Type::Any);
                }
                self.names.insert(q.name.clone(), keeps.then_some(owner));
                self.there.push(q.name.clone());
            }
            if self.f.is_like(&q.ty) {
                let t = self.of(Owner::Own);
                self.local(&q.name, t, &q.ty);
            }
        }
        for n in assigned {
            self.names.entry(n.to_string()).or_insert(None);
        }
        let back = self.f.is_like(&m.ret).then(|| self.of(Owner::Own));
        self.gives.push(back);
        self.block(m.body.as_deref().unwrap_or_default());
    }

    fn local(&mut self, name: &str, t: usize, ty: &Type) {
        let before = self.there.iter().cloned().collect();
        self.locals.insert(name.to_string(), (t, before, ty.clone()));
    }

    /// What was found out, once all of the method has been seen.
    fn solved(mut self) -> Asked {
        for (_, (t, there, ty)) in std::mem::take(&mut self.locals) {
            let t = self.root(t);
            let root = match &self.known[t] {
                Some(Owner::Local(n)) => Some(n.clone()),
                Some(Owner::Place(_, e)) => first(e).map(str::to_string),
                _ => None,
            };
            // One that a loop has anew each time is not whose the older ones are.
            if root.is_some_and(|n| !there.contains(&n)) {
                self.lost(&ty);
            }
        }
        let mut out = Asked::new();
        for ask in std::mem::take(&mut self.asks) {
            let t = self.root(ask.term);
            let owner = self.known[t].clone();
            if owner.is_none() && ask.call.is_none() {
                self.lost(&ask.ty);
            }
            out.push((ask.id, owner, ask.call));
        }
        out
    }

    fn block(&mut self, body: &'a [Stmt]) {
        let there = self.there.len();
        body.iter().for_each(|s| self.stmt(s));
        self.there.truncate(there);
    }

    /// Notes that a value goes where values of the type are, which can be anything.
    fn into_any(&mut self, from: &Type, to: &Type) {
        if to.vague() && !from.vague() {
            self.lost(from);
        }
    }

    /// A value that goes to a place for values of the type.
    fn goes(&mut self, e: &'a Expr, to: Option<usize>, ty: &Type) {
        let from = self.expr(e);
        self.into_any(&e.ty, ty);
        if let (Some(from), Some(to)) = (from, to) {
            self.same((from, &e.ty), (to, ty));
        }
    }

    fn declare(&mut self, name: &str, ty: &Type) -> Option<usize> {
        if self.f.is_owner_type(ty) {
            self.there.push(name.to_string());
        }
        if !self.f.is_like(ty) {
            return None;
        }
        let t = self.fresh();
        self.local(name, t, ty);
        Some(t)
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                if self.f.is_owner_type(ty) && !self.names.contains_key(name) {
                    let of = init.as_ref().and_then(|e| self.owner(e));
                    let of = of.unwrap_or_else(|| Owner::Local(name.clone()));
                    self.names.insert(name.clone(), init.is_some().then_some(of));
                }
                let to = self.declare(name, ty);
                if let Some(e) = init {
                    self.goes(e, to, ty);
                }
            }
            StmtKind::Expr(e) | StmtKind::Throw(e) => _ = self.expr(e),
            StmtKind::If { c, t, e } => {
                self.expr(c);
                self.block(t);
                self.block(e);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                cond.iter().for_each(|c| _ = self.expr(c));
                self.block(body);
                self.block(update);
            }
            StmtKind::Each { name, ty, over, body, .. } => {
                let from = self.expr(over);
                let there = self.there.len();
                if self.f.is_owner_type(ty) {
                    self.names.entry(name.clone()).or_insert(Some(Owner::Local(name.clone())));
                }
                let to = self.declare(name, ty);
                if let (Some(from), Some(to)) = (from, to) {
                    self.same((from, &over.ty), (to, ty));
                }
                self.block(body);
                self.there.truncate(there);
            }
            StmtKind::Return(e) => {
                let to = self.gives.last().copied().flatten();
                let ty = (self.gives.len() == 1).then_some(&self.m.ret);
                e.iter().for_each(|e| self.goes(e, to, ty.unwrap_or(&e.ty)));
            }
            StmtKind::Yield(e) => {
                let to = self.yields.last().copied().flatten();
                self.goes(e, to, &e.ty);
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.block(body),
            StmtKind::Try { resources, body, catches, last } => {
                let there = self.there.len();
                for r in resources {
                    let to = self.declare(&r.name, &r.ty);
                    self.goes(&r.init, to, &r.ty);
                    self.expr(&r.close);
                }
                self.block(body);
                self.there.truncate(there);
                for c in catches {
                    self.declare(&c.name, &c.ty);
                    self.block(&c.body);
                    self.there.truncate(there);
                }
                self.block(last);
            }
            StmtKind::Construct { args, on, .. } => {
                args.iter().for_each(|a| _ = self.expr(a));
                self.lost(on);
                args.iter().for_each(|a| self.lost(&a.ty));
            }
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
        }
    }

    /// The owner that an expression is, where that can be said again.
    fn owner(&mut self, e: &Expr) -> Option<Owner> {
        match &e.kind {
            ExprKind::This => (self.way == Way::This).then_some(Owner::Own),
            ExprKind::Local(n) => self.names.get(n).cloned().flatten(),
            ExprKind::Field { obj, class, name } => {
                let key = (class.clone(), name.clone());
                if self.f.fields.contains(&key) {
                    let t = self.quiet(obj)?;
                    let t = self.root(t);
                    return self.known[t].clone();
                }
                let keeps = self.keeps(e);
                keeps.then(|| Owner::Place(form(e), Box::new(e.clone())))
            }
            ExprKind::Cast(of) if self.f.is_owner_type(&of.ty) => self.owner(of),
            _ => None,
        }
    }

    /// Whether the field has the same value for as long as the method runs.
    fn keeps(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::This => true,
            ExprKind::Local(n) => {
                let mut again = false;
                walk(
                    self.m.body.as_deref().unwrap_or_default(),
                    &mut |e| {
                        again |= matches!(&e.kind, ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }
                            if matches!(&target.kind, ExprKind::Local(x) if x == n));
                    },
                    &mut |_| {},
                );
                !again && self.m.params.iter().any(|q| q.name == *n)
            }
            ExprKind::Field { obj, class, name } => {
                self.keeps(obj)
                    && !self.f.changed.contains(&(class.clone(), name.clone()))
                    && !(self.m.kind == MethodKind::Ctor && self.f.p.extends(&self.k.0, class))
            }
            _ => false,
        }
    }

    /// Whose a member is that is only found again.
    fn quiet(&mut self, e: &Expr) -> Option<usize> {
        match &e.kind {
            ExprKind::This if self.f.like.contains(self.k.0.as_str()) => Some(self.of(Owner::Own)),
            ExprKind::Local(n) => self.locals.get(n).map(|l| l.0),
            ExprKind::Field { obj, .. } if self.f.is_like(&e.ty) => self.holder(obj),
            ExprKind::Cast(e) => self.quiet(e),
            _ => None,
        }
    }

    /// Whose what the fields of the object hold is.
    fn holder(&mut self, obj: &Expr) -> Option<usize> {
        let Type::Class(c, _) = &obj.ty else { return None };
        if self.f.is_owner(c) {
            let owner = self.owner(obj)?;
            return Some(self.of(owner));
        }
        if self.f.is_kin(c) { self.quiet(obj) } else { None }
    }

    /// Goes through an expression. For one that can be a member, or hold one, that has a term for whose
    /// it is.
    fn expr(&mut self, e: &'a Expr) -> Option<usize> {
        let like = self.f.is_like(&e.ty);
        match &e.kind {
            ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Static { .. }
            | ExprKind::Enum { .. } => like.then(|| self.fresh()),
            ExprKind::Local(n) => {
                let known = self.locals.get(n).map(|l| l.0);
                known.or_else(|| like.then(|| self.fresh()))
            }
            ExprKind::This => like.then(|| self.of(Owner::Own)),
            ExprKind::Field { obj, class, name } => {
                let of = self.expr(obj);
                if self.f.fields.contains(&(class.clone(), name.clone())) {
                    if self.m.kind == MethodKind::Ctor && matches!(obj.kind, ExprKind::This) {
                        // It is one of the constructor's arguments.
                        return None;
                    }
                    if !pure(obj) {
                        self.lost(&obj.ty);
                    }
                    let term = of.unwrap_or_else(|| self.fresh());
                    self.asks.push(Ask { id: e.id, term, call: None, ty: obj.ty.clone() });
                    return None;
                }
                if !like {
                    return None;
                }
                let Type::Class(c, _) = &obj.ty else { return Some(self.fresh()) };
                let found = if self.f.is_owner(c) {
                    self.owner(obj).map(|o| self.of(o))
                } else if self.f.is_kin(c) {
                    of
                } else {
                    // Whatever goes there is lost, and is none of the members.
                    return Some(self.fresh());
                };
                Some(found.unwrap_or_else(|| {
                    self.lost(&e.ty);
                    self.fresh()
                }))
            }
            ExprKind::Index { array, index } => {
                self.expr(index);
                let of = self.expr(array);
                like.then(|| of.unwrap_or_else(|| self.fresh()))
            }
            ExprKind::Assign { target, value } => {
                let to = self.target(target);
                self.goes(value, to, &target.ty);
                to.filter(|_| like)
            }
            ExprKind::Update { target, value, .. } => {
                self.expr(target);
                self.expr(value);
                None
            }
            ExprKind::Unary { e, .. } | ExprKind::Is { e, .. } => {
                self.expr(e);
                None
            }
            ExprKind::Binary { l, r, .. } | ExprKind::Logic { l, r, .. } => {
                self.expr(l);
                self.expr(r);
                None
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let to = like.then(|| self.fresh());
                self.goes(t, to, &e.ty);
                self.goes(other, to, &e.ty);
                to
            }
            ExprKind::Cast(of) => {
                let from = self.expr(of);
                like.then(|| from.unwrap_or_else(|| self.fresh()))
            }
            ExprKind::Call { class, method, recv, args, .. } => {
                self.call(e, &(class.clone(), method.clone()), recv.as_deref(), args)
            }
            ExprKind::New { ctor, args } => self.made(e, ctor, args),
            ExprKind::Lambda { params, body, method } => {
                if let (Some(_), Type::Class(c, _)) = (method, &e.ty)
                    && let Some((name, _)) = self.f.p.classes.get_key_value(c)
                {
                    self.lambdas.push(name);
                }
                let own = self.fresh();
                let there = self.there.len();
                for q in params {
                    if self.f.is_owner_type(&q.ty) {
                        self.names.entry(q.name.clone()).or_insert(Some(Owner::Local(q.name.clone())));
                    }
                    if let Some(t) = self.declare(&q.name, &q.ty) {
                        self.same((t, &q.ty), (own, &e.ty));
                    }
                }
                self.gives.push(Some(own));
                self.yields.push(Some(own));
                self.block(body);
                self.yields.pop();
                self.gives.pop();
                self.there.truncate(there);
                Some(own)
            }
            ExprKind::Op(_, args) | ExprKind::NewArray(args) | ExprKind::Items(args) => {
                let all = self.fresh();
                if e.ty.vague() || args.iter().any(|a| a.ty.vague()) {
                    args.iter().for_each(|a| self.lost(&a.ty));
                }
                for a in args {
                    if let Some(t) = self.expr(a) {
                        self.same((t, &a.ty), (all, &e.ty));
                    }
                }
                like.then_some(all)
            }
            ExprKind::Concat(args) => {
                args.iter().for_each(|a| _ = self.expr(a));
                None
            }
            ExprKind::Match { subject, arms } => {
                let of = self.expr(subject);
                let to = like.then(|| self.fresh());
                for arm in arms {
                    let there = self.there.len();
                    arm.pats.iter().for_each(|q| self.pat(q, of, &subject.ty));
                    arm.guard.iter().for_each(|g| _ = self.expr(g));
                    self.yields.push(to);
                    self.block(&arm.body);
                    self.yields.pop();
                    self.there.truncate(there);
                }
                to
            }
        }
    }

    /// Whose what is assigned to a place has to be.
    fn target(&mut self, e: &'a Expr) -> Option<usize> {
        if let ExprKind::Field { obj, class, name } = &e.kind {
            if self.f.fields.contains(&(class.clone(), name.clone())) {
                self.expr(obj);
                return None;
            }
            let known = matches!(&obj.ty, Type::Class(c, _) if self.f.is_owner(c) || self.f.is_kin(c));
            if self.f.is_like(&e.ty) && !known {
                self.expr(obj);
                self.lost(&e.ty);
                return None;
            }
        }
        if matches!(e.kind, ExprKind::Static { .. }) && self.f.is_like(&e.ty) {
            self.lost(&e.ty);
        }
        self.expr(e)
    }

    /// A call, and whose what it gives is.
    fn call(
        &mut self,
        e: &'a Expr,
        to: &MethodKey,
        recv: Option<&'a Expr>,
        args: &'a [Expr],
    ) -> Option<usize> {
        let p = self.f.p;
        let all = self.fresh();
        let of = recv.and_then(|r| self.expr(r));
        let known =
            p.methods.get(to).or_else(|| p.methods.get(&(p.implementation(&to.0, &to.1)?, to.1.clone())));
        let is_static = recv.is_none() && known.is_none_or(|m| m.kind == MethodKind::Static);
        let like = self.f.is_like(&e.ty);
        let given: Vec<Option<usize>> = args.iter().map(|a| self.expr(a)).collect();
        let some = like || given.iter().any(Option::is_some);
        match known {
            Some(m) => m.params.iter().zip(args).for_each(|(q, a)| self.into_any(&a.ty, &q.ty)),
            None => args.iter().for_each(|a| self.lost(&a.ty)),
        }
        if !is_static && self.f.is_owner(&to.0) {
            // Everything there is the object's.
            if some {
                match recv.map_or(Some(Owner::Own), |r| self.owner(r)) {
                    Some(owner) => {
                        let t = self.of(owner);
                        self.same((t, &e.ty), (all, &e.ty));
                    }
                    None => {
                        self.lost(&e.ty);
                        args.iter().for_each(|a| self.lost(&a.ty));
                    }
                }
            }
        } else {
            if let (Some(t), Some(r)) = (of, recv) {
                self.same((t, &r.ty), (all, &r.ty));
            }
            if let Some(m) = known
                && let Some(at) = self.f.given(to, m).filter(|_| some || of.is_some())
            {
                match self.owner(&args[at]) {
                    Some(owner) => {
                        let t = self.of(owner);
                        self.same((t, &e.ty), (all, &e.ty));
                    }
                    None => {
                        self.lost(&e.ty);
                        args.iter().for_each(|a| self.lost(&a.ty));
                    }
                }
            }
            let ty = recv.map_or(&Type::Any, |r| &r.ty).clone();
            self.asks.push(Ask { id: e.id, term: all, call: Some(to.clone()), ty });
        }
        for (t, a) in given.into_iter().zip(args) {
            if let Some(t) = t {
                self.same((t, &a.ty), (all, &a.ty));
            }
        }
        like.then_some(all)
    }

    /// A new object, and whose it is.
    fn made(&mut self, e: &'a Expr, ctor: &str, args: &'a [Expr]) -> Option<usize> {
        let p = self.f.p;
        let given: Vec<Option<usize>> = args.iter().map(|a| self.expr(a)).collect();
        let Type::Class(c, _) = &e.ty else { return self.f.is_like(&e.ty).then(|| self.fresh()) };
        let all = self.fresh();
        let known = p.methods.get(&(c.clone(), ctor.to_string()));
        match known {
            Some(m) => m.params.iter().zip(args).for_each(|(q, a)| self.into_any(&a.ty, &q.ty)),
            None => args.iter().for_each(|a| self.lost(&a.ty)),
        }
        if self.f.members.contains(c.as_str()) {
            let of = known.and_then(|m| {
                let name = self.f.made_for(m)?;
                m.params.iter().position(|q| q.name == name)
            });
            match of.and_then(|at| self.owner(args.get(at)?)) {
                Some(owner) => {
                    let t = self.of(owner);
                    self.same((t, &e.ty), (all, &e.ty));
                }
                None => self.lost(&e.ty),
            }
        } else if self.f.is_owner(c) {
            // They are there before the one that they would belong to, but for a list without any.
            let empty = |e: &Expr| matches!(&e.kind, ExprKind::Op(_, a) | ExprKind::NewArray(a) | ExprKind::Items(a) if a.is_empty());
            let some = args.iter().zip(&given).filter(|(a, t)| t.is_some() && !empty(a));
            some.for_each(|(a, _)| self.lost(&a.ty));
        }
        for (t, a) in given.into_iter().zip(args) {
            if let Some(t) = t {
                self.same((t, &a.ty), (all, &a.ty));
            }
        }
        self.f.is_like(&e.ty).then_some(all)
    }

    /// What a pattern gives names to.
    fn pat(&mut self, q: &'a Pat, of: Option<usize>, ty: &Type) {
        match q {
            Pat::Default | Pat::Null | Pat::Const(_) => {}
            Pat::Type { class, bind } => {
                let Some(name) = bind else { return };
                if self.f.is_owner_type(class) {
                    self.names.entry(name.clone()).or_insert(Some(Owner::Local(name.clone())));
                }
                if let (Some(t), Some(of)) = (self.declare(name, class), of) {
                    self.same((t, class), (of, ty));
                }
            }
            Pat::Record { class, subs, .. } => {
                // It says which fields there are.
                self.lost(class);
                subs.iter().for_each(|q| self.pat(q, None, ty));
            }
        }
    }
}

/// The local that a place is found from.
fn first(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::Field { obj, .. } => first(obj),
        _ => None,
    }
}

/// The locals that get another value.
fn assigned(body: &[Stmt]) -> HashSet<&str> {
    let mut out = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let ExprKind::Local(n) = &target.kind
            {
                out.insert(n.as_str());
            }
        },
        &mut |_| {},
    );
    out
}
