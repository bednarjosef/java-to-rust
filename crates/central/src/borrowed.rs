//! Which objects only look at something that somebody else has, for as long as they are there: a
//! tokenizer over a text, a cursor over a list, a printer over a tree. In Rust such an object holds a
//! loan, `struct Words<'a> { line: &'a str, at: usize }`, and neither a copy nor a place that both
//! share.
//!
//! What is found here is where that would read well and could hold: that what is lent lasts longer,
//! and that nothing changes it meanwhile, is for rustc to say. A loan that rustc accepts is always
//! right, whatever the program does with what it lends.

use crate::construct::Part as Step;
use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A field, by its class and name.
pub type Place = (String, String);

/// What a constructor is given for a field, as far as it tells how the field can hold it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Given {
    /// Something written out in the program, which is always there.
    Always,
    /// What a local has that nothing uses any more.
    Moved,
    /// Something that somebody else has, or uses again.
    Others,
    /// Something that nobody else has: the object is its only home.
    New,
}

/// The fields that can hold a loan of what their objects are made with.
pub fn find(p: &Closed, f: &Facts) -> BTreeSet<Place> {
    let late = assigned_later(p);
    let short = short_lived(p, f, &late);
    let mut out = BTreeSet::new();
    let mut from: Vec<(Place, Vec<(MethodKey, usize)>)> = Vec::new();
    for class in &short {
        from.extend(from_parameters(p, class, &late).into_iter().filter(|(x, _)| looks(p, f, x)));
    }
    if from.is_empty() {
        return out;
    }
    let mut sites: HashMap<MethodKey, Vec<Vec<Given>>> = HashMap::new();
    for m in p.methods.values() {
        Sites::of(p, m, &short).sort_out(&mut sites);
    }
    for (place, params) in from {
        let given =
            params.iter().flat_map(|(ctor, i)| sites.get(ctor).into_iter().flatten().map(move |s| s[*i]));
        if given.max() == Some(Given::Others) {
            out.insert(place);
        }
    }
    out
}

/// The classes whose objects are only in locals, in what methods are lent, and in fields of others of
/// these classes, which get them when they are made.
fn short_lived(p: &Closed, f: &Facts, late: &HashSet<Place>) -> BTreeSet<String> {
    let plain = |c: &&String| {
        let class = &p.classes[*c];
        class.kind == ClassKind::Class && class.constants.is_empty() && !class.absent
    };
    let mut out: BTreeSet<String> = p.created.iter().filter(plain).cloned().collect();
    let named = |t: &Type| if let Type::Class(c, _) = t { Some(c.clone()) } else { None };
    let mut kept: Vec<String> = p.statics.iter().filter_map(|s| named(&s.ty)).collect();
    let gives = p.methods.values().filter(|m| m.kind != MethodKind::Ctor);
    kept.extend(gives.filter_map(|m| named(&m.ret)));
    for a in f.nodes.iter().flat_map(|n| &n.args) {
        if let Shape::Class(c) = f.shape(*a) {
            kept.push(c.clone());
        }
    }
    // Who holds them, and in which fields.
    let mut held: Vec<(Place, String)> = Vec::new();
    for (name, c) in &p.classes {
        for x in c.fields.iter().filter(|x| !x.is_static) {
            held.extend(named(&x.ty).map(|of| ((name.clone(), x.name.clone()), of)));
        }
    }
    kept.extend(held.iter().filter(|(at, _)| late.contains(at)).map(|(_, of)| of.clone()));
    kept.iter().for_each(|c| _ = out.remove(c));
    loop {
        let before = out.len();
        for ((by, _), of) in &held {
            if by == of || !out.contains(by) {
                out.remove(of);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// The fields that something other than a constructor of their class gives a value.
fn assigned_later(p: &Closed) -> HashSet<Place> {
    let mut out = HashSet::new();
    for (key, m) in &p.methods {
        let mut see = |e: &Expr| {
            let (ExprKind::Assign { target, .. } | ExprKind::Update { target, .. }) = &e.kind else { return };
            let ExprKind::Field { obj, class, name } = &target.kind else { return };
            if m.kind != MethodKind::Ctor || key.0 != *class || !matches!(obj.kind, ExprKind::This) {
                out.insert((class.clone(), name.clone()));
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    out
}

/// The fields that each constructor of the class fills with one of its parameters and nothing
/// changes after that, with these parameters.
fn from_parameters(p: &Closed, class: &str, late: &HashSet<Place>) -> Vec<(Place, Vec<(MethodKey, usize)>)> {
    let ctors: Vec<_> =
        p.methods.iter().filter(|(k, m)| k.0 == class && m.kind == MethodKind::Ctor).collect();
    let source = |m: &Method, field: &str| {
        let plan = crate::construct::plan(m.body.as_deref().unwrap_or_default());
        let from = plan.parts.iter().find_map(|part| match part {
            Step::Field(name, Expr { kind: ExprKind::Local(n), .. }) if *name == field => Some(n),
            _ => None,
        })?;
        let mut changed = plan.rest.iter().any(|s| crate::construct::sets_field(s, field));
        let mut see = |e: &Expr| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                changed |= matches!(&target.kind, ExprKind::Local(n) if n == from);
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
        m.params.iter().position(|x| x.name == *from).filter(|_| !changed)
    };
    let mut out = Vec::new();
    for x in p.classes[class].fields.iter().filter(|x| !x.is_static) {
        let place = (class.to_string(), x.name.clone());
        let from = ctors.iter().map(|(k, m)| Some(((*k).clone(), source(m, &x.name)?)));
        if !late.contains(&place)
            && let Some(from) = from.collect::<Option<Vec<_>>>()
        {
            out.push((place, from));
        }
    }
    out
}

/// What looks into a text at a place of it, or for a part from there on.
const LOOKS: [&str; 14] = [
    "str.at",
    "str.bytes",
    "str.char_at",
    "str.chars",
    "str.find_from",
    "str.index_of_from",
    "str.last_index_of_from",
    "str.lines",
    "str.rfind_from",
    "str.slice",
    "str.split",
    "str.starts_with_from",
    "str.sub",
    "str.sub_from",
];

/// Whether the objects do something with what the field holds, and do not only keep it, and nothing of
/// theirs changes it.
fn looks(p: &Closed, f: &Facts, place: &Place) -> bool {
    let (class, field) = place;
    let shape = f.shape(f.fields[place]);
    let text = match shape {
        Shape::Str => true,
        Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map => false,
        Shape::Class(c) if !matches!(p.classes[c].kind, ClassKind::Enum | ClassKind::Exception) => false,
        Shape::Lib(name) if !crate::kinds::is_atomic(name) => false,
        _ => return false,
    };
    let (mut looks, mut changes) = (false, false);
    for (_, m) in p.methods.iter().filter(|(k, m)| k.0 == *class && m.kind == MethodKind::Instance) {
        let body = m.body.as_deref().unwrap_or_default();
        // What only hands it out does nothing with it.
        if let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = body
            && is_field(e, field)
        {
            continue;
        }
        let mut see = |e: &Expr| {
            looks |= match &e.kind {
                ExprKind::Op(name, args) if text => LOOKS.contains(&&**name) && is_field(&args[0], field),
                _ => !text && is_field(e, field),
            };
            changes |= f.writes.contains(&e.id) && is_field(e, field);
        };
        walk(body, &mut see, &mut |_| {});
    }
    looks && !changes
}

/// Whether the expression is this field of the object that the code runs on.
fn is_field(e: &Expr, field: &str) -> bool {
    match &e.kind {
        ExprKind::Field { obj, name, .. } => name == field && matches!(obj.kind, ExprKind::This),
        ExprKind::Cast(e) => is_field(e, field),
        ExprKind::Op(name, args) if SAME.contains(&&**name) => is_field(&args[0], field),
        _ => false,
    }
}

/// The operations that give what they are given.
const SAME: [&str; 4] = ["same_value", "non_null", "list.view", "str.same"];

/// Those that give a part of it, or something in it.
const WITHIN: [&str; 16] = [
    "str.sub",
    "str.sub_from",
    "str.slice",
    "str.trim",
    "str.trim_start",
    "str.trim_end",
    "str.strip",
    "list.get",
    "list.at",
    "list.first",
    "list.last",
    "map.get",
    "map.at",
    "map.get_or",
    "map.or_default",
    "opt.get",
];

/// Where an object is made.
struct Made<'a> {
    ctor: MethodKey,
    /// What it is made with, each with the locals whose own that is.
    given: Vec<(Given, Vec<&'a str>)>,
    /// Where this ends.
    end: usize,
    /// The loops that it is in.
    loops: Vec<usize>,
}

/// Where a method makes objects of the classes, and what of.
struct Sites<'a> {
    p: &'a Closed,
    classes: &'a BTreeSet<String>,
    /// Where each local is named, in the order in which the code has it.
    named: HashMap<&'a str, Vec<usize>>,
    /// Where each starts, but for those that something else gives a value: parameters, elements.
    first: HashMap<&'a str, usize>,
    made: Vec<Made<'a>>,
    loops: Vec<usize>,
    at: usize,
}

impl<'a> Sites<'a> {
    fn of(p: &'a Closed, method: &'a Method, classes: &'a BTreeSet<String>) -> Sites<'a> {
        let mut out = Sites {
            p,
            classes,
            named: HashMap::new(),
            first: HashMap::new(),
            made: Vec::new(),
            loops: Vec::new(),
            at: 0,
        };
        method.body.iter().flatten().for_each(|s| out.stmt(s));
        out
    }

    fn stmt(&mut self, s: &'a Stmt) {
        self.at += 1;
        if let StmtKind::Let { name, .. } = &s.kind {
            self.first.insert(name, self.at);
        }
        let repeats = matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
        if repeats {
            self.loops.push(self.at);
        }
        stmt_parts(s, &mut |x| match x {
            Part::Expr(e) => self.expr(e),
            Part::Stmt(s) => self.stmt(s),
        });
        if repeats {
            self.loops.pop();
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        self.at += 1;
        if let ExprKind::Local(n) = &e.kind {
            self.named.entry(n).or_default().push(self.at);
        }
        let repeats = matches!(e.kind, ExprKind::Lambda { .. });
        if repeats {
            self.loops.push(self.at);
        }
        parts(e, &mut |x| match x {
            Part::Expr(e) => self.expr(e),
            Part::Stmt(s) => self.stmt(s),
        });
        if repeats {
            self.loops.pop();
        }
        if let (ExprKind::New { ctor, args }, Type::Class(c, _)) = (&e.kind, &e.ty)
            && self.classes.contains(c)
        {
            let given = args.iter().map(|a| self.given(a)).collect();
            let (ctor, loops) = ((c.clone(), ctor.clone()), self.loops.clone());
            self.made.push(Made { ctor, given, end: self.at, loops });
        }
    }

    /// What the value is, and the locals whose own it is as long as nothing uses them any more.
    fn given(&self, e: &'a Expr) -> (Given, Vec<&'a str>) {
        let within = |e: &'a Expr| match self.given(e) {
            (Given::Moved, _) => (Given::Others, Vec::new()),
            given => given,
        };
        match &e.kind {
            ExprKind::Null | ExprKind::Str(_) | ExprKind::Enum { .. } => (Given::Always, Vec::new()),
            ExprKind::Local(n) if self.first.contains_key(&**n) => (Given::Moved, vec![n]),
            ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => (Given::Others, Vec::new()),
            ExprKind::Field { obj, .. } => within(obj),
            ExprKind::Index { array, .. } => within(array),
            ExprKind::Cast(e) => self.given(e),
            ExprKind::Op(name, args) if SAME.contains(&&**name) => self.given(&args[0]),
            ExprKind::Op(name, args) if WITHIN.contains(&&**name) => within(&args[0]),
            ExprKind::Cond { t, e, .. } => {
                let ((a, mut own), (b, more)) = (self.given(t), self.given(e));
                own.extend(more);
                (a.max(b), own)
            }
            ExprKind::Call { class, method, direct, .. } => {
                let targets = match direct {
                    true => vec![(class.clone(), method.clone())],
                    false => {
                        self.p.targets(class, method).into_iter().map(|t| (t.1, method.clone())).collect()
                    }
                };
                let kept = !targets.is_empty() && targets.iter().all(|t| gives_kept(self.p, t));
                (if kept { Given::Others } else { Given::New }, Vec::new())
            }
            _ => (Given::New, Vec::new()),
        }
    }

    fn sort_out(self, sites: &mut HashMap<MethodKey, Vec<Vec<Given>>>) {
        for Made { ctor, given, end, loops } in self.made {
            let used = |n: &&str| {
                let from = self.first[n];
                // A loop that starts after the local is there comes back to it.
                loops.iter().any(|l| *l > from) || self.named[n].iter().any(|at| *at > end)
            };
            let given = given.into_iter().map(|(given, own)| {
                if given == Given::Moved && own.iter().any(used) { Given::Others } else { given }
            });
            sites.entry(ctor).or_default().push(given.collect());
        }
    }
}

/// Whether all that the method gives is something that its object, or somebody else, has.
fn gives_kept(p: &Closed, method: &MethodKey) -> bool {
    fn kept(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Field { obj, .. } => kept(obj),
            ExprKind::Index { array, .. } => kept(array),
            ExprKind::Cast(e) => kept(e),
            ExprKind::Op(name, args) if SAME.contains(&&**name) || WITHIN.contains(&&**name) => {
                kept(&args[0])
            }
            ExprKind::This | ExprKind::Static { .. } => true,
            _ => false,
        }
    }
    let Some(m) = p.methods.get(method) else { return false };
    let (mut all, mut some) = (true, false);
    walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
        if let StmtKind::Return(Some(e)) = &s.kind {
            all &= kept(e);
            some = true;
        }
    });
    all && some
}
