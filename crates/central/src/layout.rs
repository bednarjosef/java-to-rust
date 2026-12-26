//! Better homes for what the program keeps, where all that it does with them allows it.
//!
//! A map from the constants of an enum to numbers is an array with a place for each constant. An
//! array whose length is a number in the program and that has one owner is a Rust array, inside of
//! the object that has it.

use crate::generate::unwrapped;
use crate::infer::{Facts, Shape, Ty, pure};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// A field or a static of a class, or a local of a method.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Place {
    Field(String, String),
    Local(MethodKey, String),
}

fn place(e: &Expr, method: &MethodKey) -> Option<Place> {
    match &e.kind {
        ExprKind::Field { class, name, .. } => Some(Place::Field(class.clone(), name.clone())),
        ExprKind::Local(n) => Some(Place::Local(method.clone(), n.clone())),
        _ => None,
    }
}

/// What is done with a map whose keys are the constants of an enum.
struct Use {
    class: String,
    value: Type,
    /// How often it is named, and how often in a way that an array can take.
    all: usize,
    good: usize,
    /// How often it gets a new map, and how often that one gets a value for every key at once.
    made: usize,
    filled: usize,
    /// Something tells a key without a value from one with a zero.
    asks: bool,
    /// Something needs a value for every key.
    needs_all: bool,
    /// Something looks up a key that can be missing.
    open: bool,
    /// It can hold a zero.
    zero: bool,
    /// The maps whose values are added to it: it holds a zero if they do.
    from: Vec<Place>,
}

struct Maps<'a> {
    p: &'a Closed,
    f: &'a Facts,
    method: MethodKey,
    found: BTreeMap<Place, Use>,
    /// The maps that loops over entries walk, by the name of the entry.
    walked: HashMap<(MethodKey, String), Place>,
}

/// The program with arrays for its maps by constant, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut maps =
        Maps { p, f, method: MethodKey::default(), found: BTreeMap::new(), walked: HashMap::new() };
    for (k, c) in &p.classes {
        for field in c.fields.iter().filter(|f| !f.is_static) {
            maps.candidate(Place::Field(k.clone(), field.name.clone()), &field.ty);
        }
    }
    for (k, m) in &p.methods {
        maps.method = k.clone();
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, ty, init: Some(init) } = &s.kind
                && new_map(init)
            {
                maps.candidate(Place::Local(k.clone(), name.clone()), ty);
            }
            if let StmtKind::Each { name, over, .. } = &s.kind
                && let ExprKind::Op(op, args) = &over.kind
                && op == "map.entries"
                && let Some(at) = place(&args[0], k)
            {
                maps.walked.insert((k.clone(), name.clone()), at);
            }
        });
    }
    if maps.found.is_empty() {
        return None;
    }
    for (k, m) in &p.methods {
        maps.method = k.clone();
        let body = m.body.as_deref().unwrap_or_default();
        maps.list(body);
        walk(body, &mut |e| maps.expr(e), &mut |_| {});
        let lists = std::cell::RefCell::new(Vec::new());
        walk(body, &mut |e| lists.borrow_mut().extend(lists_of(e)), &mut |s| {
            lists.borrow_mut().extend(lists_in(s));
        });
        lists.into_inner().into_iter().for_each(|l| maps.list(l));
    }
    for s in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        maps.method = MethodKey::default();
        walk_expr(s, &mut |e| maps.expr(e), &mut |_| {});
    }
    let chosen = maps.chosen();
    if chosen.is_empty() {
        return None;
    }
    let mut out = p.clone();
    Arrays { f, chosen, method: MethodKey::default() }.program(&mut out);
    crate::simplify::simplify(&mut out);
    Some(out)
}

fn new_map(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(op, _)
        if matches!(op.as_str(), "map.new_hash" | "map.new_linked" | "map.new_tree" | "map.new_concurrent" | "map.new_identity"))
}

/// The lists of statements directly in an expression.
fn lists_of(e: &Expr) -> Vec<&[Stmt]> {
    match &e.kind {
        ExprKind::Lambda { body, .. } => vec![body],
        ExprKind::Match { arms, .. } => arms.iter().map(|a| &a.body[..]).collect(),
        _ => Vec::new(),
    }
}

/// The lists of statements directly in a statement. What is in a block belongs to the list that
/// the block is in: `flat`.
fn lists_in(s: &Stmt) -> Vec<&[Stmt]> {
    match &s.kind {
        StmtKind::If { t, e, .. } => vec![t, e],
        StmtKind::Loop { body, update, .. } => vec![body, update],
        StmtKind::Each { body, .. } | StmtKind::Labeled { body, .. } => vec![body],
        StmtKind::Try { body, catches, last, .. } => {
            let mut out: Vec<&[Stmt]> = vec![body, last];
            out.extend(catches.iter().map(|c| &c.body[..]));
            out
        }
        _ => Vec::new(),
    }
}

fn flat(body: &[Stmt]) -> Vec<&Stmt> {
    let mut out = Vec::new();
    for s in body {
        match &s.kind {
            StmtKind::Block(body) => out.extend(flat(body)),
            _ => out.push(s),
        }
    }
    out
}

pub fn unboxed(t: &Type) -> &Type {
    if let Type::Boxed(t) = t { t } else { t }
}

/// `m.put(k, m.getOrDefault(k, 0) + d)` and `m.merge(k, d, Integer::sum)` add `d`.
fn step(op: &str, args: &[Expr]) -> Option<(BinOp, Expr)> {
    match op {
        "map.merge" if crate::generate::adds(&args[3]) => Some((BinOp::Add, unwrapped(&args[2]).clone())),
        "map.put" if pure(&args[1]) => {
            let ExprKind::Binary { op, l, r } = &unwrapped(&args[2]).kind else { return None };
            let ExprKind::Op(get, from) = &unwrapped(l).kind else { return None };
            let same = get == "map.get_or"
                && crate::generate::same_place(&from[0], &args[0])
                && crate::generate::same_value(&from[1], &args[1])
                && zero(&from[2]);
            (same && matches!(op, BinOp::Add | BinOp::Sub)).then(|| (*op, unwrapped(r).clone()))
        }
        _ => None,
    }
}

fn zero(e: &Expr) -> bool {
    match &unwrapped(e).kind {
        ExprKind::Int(0) => true,
        ExprKind::Float(x) => x.parse() == Ok(0.0),
        ExprKind::Cast(e) => zero(e),
        _ => false,
    }
}

fn positive(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(n) => *n > 0,
        ExprKind::Cast(e) => positive(e),
        _ => false,
    }
}

impl Maps<'_> {
    fn candidate(&mut self, at: Place, ty: &Type) {
        let Type::Map(k, v) = ty else { return };
        let Type::Class(class, _) = &**k else { return };
        let constants = self.p.classes.get(class).map_or(0, |c| c.constants.len());
        if !(1..=32).contains(&constants) || !unboxed(v).is_number() {
            return;
        }
        self.found.insert(
            at,
            Use {
                class: class.clone(),
                value: unboxed(v).clone(),
                all: 0,
                good: 0,
                made: 0,
                filled: 0,
                asks: false,
                needs_all: false,
                open: false,
                zero: false,
                from: Vec::new(),
            },
        );
    }

    fn at(&mut self, e: &Expr) -> Option<(Place, &mut Use)> {
        let at = place(e, &self.method)?;
        self.found.get_mut(&at).map(|u| (at, u))
    }

    fn missing(&self, e: &Expr) -> bool {
        self.f.exprs[e.id as usize].is_none_or(|t| self.f.null(t))
    }

    fn expr(&mut self, e: &Expr) {
        if let Some((_, u)) = self.at(e) {
            u.all += 1;
        }
        match &e.kind {
            ExprKind::Assign { target, value } if new_map(value) => {
                if let Some((_, u)) = self.at(target) {
                    u.good += 1;
                    u.made += 1;
                }
            }
            ExprKind::Op(op, args) if op.starts_with("map.") && !args.is_empty() => {
                let missing = args.get(1).is_some_and(|k| self.missing(k));
                let Some((_, u)) = self.at(&args[0]) else { return };
                let good = match op.as_str() {
                    "map.get_or" => {
                        u.needs_all |= !zero(&args[2]);
                        true
                    }
                    "map.has" => {
                        u.asks = true;
                        true
                    }
                    "map.get" | "map.known" => {
                        u.needs_all = true;
                        true
                    }
                    _ => false,
                };
                u.good += usize::from(good && !missing);
            }
            _ => {}
        }
    }

    /// The steps of a list of statements: what they put into maps, and the loops over them.
    fn list(&mut self, body: &[Stmt]) {
        let body = &flat(body)[..];
        for (i, s) in body.iter().enumerate() {
            if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
                && new_map(value)
                && let Some(at) = self.at(target).map(|x| x.0)
            {
                let filled = self.fills(&body[i + 1..], &at);
                self.found.get_mut(&at).expect("a key").filled += usize::from(filled);
            }
            match &s.kind {
                StmtKind::Expr(e) => {
                    let ExprKind::Op(op, args) = &e.kind else { continue };
                    if !matches!(op.as_str(), "map.put" | "map.merge") {
                        continue;
                    }
                    let add = step(op, args);
                    let missing = self.missing(&args[1]);
                    let from = add.as_ref().and_then(|(_, d)| self.value_of(d));
                    let Some((_, u)) = self.at(&args[0]) else { continue };
                    if op == "map.merge" && add.is_none() || missing && !pure(&args[1]) {
                        continue;
                    }
                    // `put` names the map once more for the value that it adds to.
                    u.good += 1;
                    u.open |= missing;
                    match (add, from) {
                        (Some((BinOp::Add, d)), _) if positive(&d) => {}
                        (Some((BinOp::Add, _)), Some(from)) => u.from.push(from),
                        _ => u.zero = true,
                    }
                }
                StmtKind::Each { name, over, body: inner, .. } => {
                    let ExprKind::Op(op, args) = &over.kind else { continue };
                    let good = match op.as_str() {
                        "map.keys" => true,
                        "map.entries" => only_parts(inner, name),
                        _ => false,
                    };
                    if let Some(a) = args.first()
                        && pure(a)
                        && let Some((_, u)) = self.at(a)
                    {
                        u.good += usize::from(good);
                        u.asks = true;
                    }
                }
                StmtKind::Let { name, init: Some(init), .. } if new_map(init) => {
                    let at = Place::Local(self.method.clone(), name.clone());
                    if self.found.contains_key(&at) {
                        let filled = self.fills(&body[i + 1..], &at);
                        let u = self.found.get_mut(&at).expect("a key");
                        u.made += 1;
                        u.filled += usize::from(filled);
                    }
                }
                _ => {}
            }
        }
    }

    /// The map whose value this is, in a loop over its entries.
    fn value_of(&self, e: &Expr) -> Option<Place> {
        let ExprKind::Op(op, args) = &e.kind else { return None };
        let ExprKind::Local(n) = &args.first()?.kind else { return None };
        let at = self.walked.get(&(self.method.clone(), n.clone()))?;
        (op == "entry.value" && self.found.contains_key(at)).then(|| at.clone())
    }

    /// Whether these statements give every constant a value: `for (Side s : Side.values()) { .. }`.
    fn fills(&self, rest: &[&Stmt], at: &Place) -> bool {
        let of = &self.found[at].class;
        rest.iter().any(|s| {
            let StmtKind::Each { name, over, body, .. } = &s.kind else { return false };
            let all = matches!(&over.kind, ExprKind::Op(op, _) if op == "enum.values")
                && matches!(&over.ty, Type::Array(t) if matches!(&**t, Type::Class(c, _) if c == of));
            let puts = |s: &Stmt| {
                matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. })
                    if op == "map.put"
                        && place(&args[0], &self.method).as_ref() == Some(at)
                        && matches!(&args[1].kind, ExprKind::Local(n) if n == name))
            };
            all && body.first().is_some_and(puts)
        })
    }

    /// The maps that become arrays, each with its enum's constants and what it holds.
    fn chosen(self) -> BTreeMap<Place, Table> {
        let mut found = self.found;
        loop {
            let zeros: HashSet<Place> =
                found.iter().filter(|(_, u)| u.zero).map(|(at, _)| at.clone()).collect();
            let mut changed = false;
            for u in found.values_mut().filter(|u| !u.zero) {
                u.zero = u.from.iter().any(|at| zeros.contains(at));
                changed |= u.zero;
            }
            if !changed {
                break;
            }
        }
        let fits = |u: &Use| {
            let all = u.made > 0 && u.filled == u.made;
            u.made > 0
                && u.all == u.good
                && (all || !u.needs_all && (!u.asks || !u.zero && !u.value.is_float()))
                // A value for a key that is missing is one that nobody ever sees.
                && !(u.open && u.asks)
        };
        found
            .into_iter()
            .filter(|(_, u)| fits(u))
            .map(|(at, u)| {
                let constants = self.p.classes[&u.class].constants.len();
                let short = self.p.classes[&u.class].short.clone();
                (at, Table { class: u.class, short, constants, value: u.value, all: u.filled == u.made })
            })
            .collect()
    }
}

/// Whether a loop only takes its entries apart.
fn only_parts(body: &[Stmt], entry: &str) -> bool {
    let (mut all, mut good) = (0, 0);
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) if n == entry => all += 1,
            ExprKind::Op(op, args) if op == "entry.key" || op == "entry.value" => {
                good += usize::from(matches!(&args[0].kind, ExprKind::Local(n) if n == entry));
            }
            _ => {}
        },
        &mut |_| {},
    );
    all == good
}

/// What a map becomes.
struct Table {
    class: String,
    short: String,
    constants: usize,
    value: Type,
    /// Every key has a value.
    all: bool,
}

struct Arrays<'a> {
    f: &'a Facts,
    chosen: BTreeMap<Place, Table>,
    method: MethodKey,
}

fn made(ty: Type, line: u32, kind: ExprKind) -> Expr {
    Expr { id: 0, ty, line, kind }
}

fn ordinal(key: Expr) -> Expr {
    let line = key.line;
    made(Type::I32, line, ExprKind::Op("enum.ordinal".into(), vec![key]))
}

impl Arrays<'_> {
    fn program(&mut self, p: &mut Closed) {
        for (k, c) in &mut p.classes {
            for f in c.fields.iter_mut().filter(|f| !f.is_static) {
                if let Some(t) = self.chosen.get(&Place::Field(k.clone(), f.name.clone())) {
                    f.ty = Type::Array(Box::new(t.value.clone()));
                }
            }
        }
        for (k, m) in &mut p.methods {
            self.method = k.clone();
            if let Some(body) = &mut m.body {
                rewrite_stmts(body, &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &mut e.kind {
                        self.list(body);
                    } else if let ExprKind::Match { arms, .. } = &mut e.kind {
                        arms.iter_mut().for_each(|a| self.list(&mut a.body));
                    }
                });
                self.list(body);
                rewrite_stmts(body, &mut |e| self.expr(e));
            }
        }
        for s in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
            self.method = MethodKey::default();
            rewrite(s, &mut |e| self.expr(e));
        }
    }

    fn table(&self, e: &Expr) -> Option<&Table> {
        self.chosen.get(&place(e, &self.method)?)
    }

    fn element(&self, map: &Expr, key: &Expr) -> Expr {
        let value = self.table(map).expect("a table").value.clone();
        let (array, index) = (Box::new(map.clone()), Box::new(ordinal(key.clone())));
        made(value, map.line, ExprKind::Index { array, index })
    }

    /// The statements, before their expressions are rewritten.
    fn list(&self, body: &mut [Stmt]) {
        for s in body.iter_mut() {
            match &mut s.kind {
                StmtKind::If { t, e, .. } => {
                    self.list(t);
                    self.list(e);
                }
                StmtKind::Loop { body, update, .. } => {
                    self.list(body);
                    self.list(update);
                }
                StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => {
                    self.list(body);
                }
                StmtKind::Try { body, catches, last, .. } => {
                    self.list(body);
                    catches.iter_mut().for_each(|c| self.list(&mut c.body));
                    self.list(last);
                }
                _ => {}
            }
            self.stmt(s);
        }
    }

    fn stmt(&self, s: &mut Stmt) {
        let line = s.line;
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                if let Some(t) = self.chosen.get(&Place::Local(self.method.clone(), name.clone())) {
                    *ty = Type::Array(Box::new(t.value.clone()));
                    *init = Some(empty(t, line));
                }
            }
            StmtKind::Expr(e) => {
                let ExprKind::Op(op, args) = &e.kind else { return };
                if !matches!(op.as_str(), "map.put" | "map.merge") || self.table(&args[0]).is_none() {
                    return;
                }
                let key = args[1].clone();
                let target = Box::new(self.element(&args[0], &key));
                let at = target.ty.clone();
                let kind = match step(op, args) {
                    Some((op, value)) => {
                        let value = Box::new(value);
                        ExprKind::Update { target, op, value, at: at.clone(), post: false }
                    }
                    None => ExprKind::Assign { target, value: Box::new(unwrapped(&args[2]).clone()) },
                };
                let step = StmtKind::Expr(made(at, line, kind));
                if self.f.exprs[key.id as usize].is_none_or(|t| !self.f.null(t)) {
                    s.kind = step;
                    return;
                }
                let null = made(Type::Null, line, ExprKind::Null);
                let there = ExprKind::Binary { op: BinOp::Ne, l: Box::new(key), r: Box::new(null) };
                let c = made(Type::Bool, line, there);
                s.kind = StmtKind::If { c, t: vec![Stmt { line, kind: step }], e: Vec::new() };
            }
            StmtKind::Each { name, ty, over, body, .. } => {
                let ExprKind::Op(op, args) = &over.kind else { return };
                if !matches!(op.as_str(), "map.keys" | "map.entries") {
                    return;
                }
                let Some(t) = self.table(&args[0]) else { return };
                let map = args[0].clone();
                let class = Type::Class(t.class.clone(), Vec::new());
                if op == "map.entries" {
                    let key = format!("{}#{}", crate::generate::snake(&t.short), name.replace('#', "_"));
                    let local = made(class.clone(), line, ExprKind::Local(key.clone()));
                    let value = self.element(&map, &local);
                    rewrite_stmts(body, &mut |e| {
                        let ExprKind::Op(op, args) = &e.kind else { return };
                        if !matches!(&args.first().map(|a| &a.kind), Some(ExprKind::Local(n)) if n == name) {
                            return;
                        }
                        match op.as_str() {
                            "entry.key" => *e = local.clone(),
                            "entry.value" => *e = value.clone(),
                            _ => {}
                        }
                    });
                    *name = key;
                    *ty = class.clone();
                }
                if !t.all {
                    let key = made(class.clone(), line, ExprKind::Local(name.clone()));
                    let nothing = made(t.value.clone(), line, ExprKind::Int(0));
                    let (l, r) = (Box::new(self.element(&map, &key)), Box::new(nothing));
                    let c = made(Type::Bool, line, ExprKind::Binary { op: BinOp::Ne, l, r });
                    let t = std::mem::take(body);
                    *body = vec![Stmt { line, kind: StmtKind::If { c, t, e: Vec::new() } }];
                }
                let all = ExprKind::Op("enum.values".into(), Vec::new());
                *over = made(Type::Array(Box::new(class)), line, all);
            }
            _ => {}
        }
    }

    fn expr(&self, e: &mut Expr) {
        let line = e.line;
        if let ExprKind::Assign { target, value } = &mut e.kind
            && new_map(value)
            && let Some(t) = self.table(target)
        {
            e.ty = Type::Array(Box::new(t.value.clone()));
            **value = empty(t, line);
        } else if let ExprKind::Op(op, args) = &e.kind
            && matches!(op.as_str(), "map.get_or" | "map.get" | "map.known" | "map.has")
            && let Some(t) = self.table(&args[0])
        {
            let there = op == "map.has";
            let all = t.all;
            let element = self.element(&args[0], &args[1]);
            if !there {
                *e = element;
            } else if all {
                *e = made(Type::Bool, line, ExprKind::Bool(true));
            } else {
                let nothing = made(element.ty.clone(), line, ExprKind::Int(0));
                let (l, r) = (Box::new(element), Box::new(nothing));
                *e = made(Type::Bool, line, ExprKind::Binary { op: BinOp::Ne, l, r });
            }
        }
        if let Some(t) = self.table(e) {
            e.ty = Type::Array(Box::new(t.value.clone()));
        }
    }
}

fn empty(t: &Table, line: u32) -> Expr {
    let n = made(Type::I32, line, ExprKind::Int(t.constants as i64));
    made(Type::Array(Box::new(t.value.clone())), line, ExprKind::NewArray(vec![n]))
}

/// Whether an array would be a part of each of its elements.
fn within_itself(p: &Closed, f: &Facts, fixed: &HashMap<u32, usize>, array: u32) -> bool {
    // The class that a place of this type has in itself.
    let class = |mut t: Ty, from: bool| loop {
        let node = f.root(t.node);
        match &f.nodes[node as usize].shape {
            Shape::Class(c) => return (false, Some(c.clone())),
            Shape::Array if fixed.contains_key(&node) => {
                if node == array && !from {
                    return (true, None);
                }
                t = f.nodes[node as usize].args[0];
            }
            _ => return (false, None),
        }
    };
    let mut work: Vec<String> = class(f.nodes[array as usize].args[0], true).1.into_iter().collect();
    let mut seen: HashSet<String> = work.iter().cloned().collect();
    while let Some(k) = work.pop() {
        for (c, x) in p.classes.iter().filter(|(c, _)| p.extends(c, &k) || p.extends(&k, c)) {
            for x in &x.fields {
                let Some(t) = f.fields.get(&(c.clone(), x.name.clone())) else { continue };
                match class(*t, false) {
                    (true, _) => return true,
                    (_, Some(c)) if seen.insert(c.clone()) => work.push(c),
                    _ => {}
                }
            }
        }
    }
    false
}

/// The lengths of the arrays that can be Rust's own, `[i32; 4]`, by the group of places that hold
/// them. Such an array is copied where a `Vec` would be moved, and rustc says nothing: so no name
/// may ever stand for one that another name has.
pub fn fixed(p: &Closed, f: &Facts) -> HashMap<u32, usize> {
    let mut a = Fixed {
        f,
        method: MethodKey::default(),
        lengths: HashMap::new(),
        kept: HashMap::new(),
        listed: HashSet::new(),
        owners: HashSet::new(),
        most: HashMap::new(),
        compared: Vec::new(),
    };
    if crate::simplify::caught(p, "ArrayIndex") {
        return HashMap::new();
    }
    for (k, m) in &p.methods {
        a.method = k.clone();
        let body = m.body.as_deref().unwrap_or_default();
        walk(body, &mut |_| {}, &mut |s| {
            let name = match &s.kind {
                StmtKind::Let { name, init: Some(init), .. } if length(init).is_some() => name,
                StmtKind::Each { name, .. } => name,
                _ => return,
            };
            a.owners.insert((k.clone(), name.clone()));
        });
        body.iter().for_each(|s| a.stmt(s, false));
    }
    for s in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        a.expr(s, false, false);
    }
    let most = a.most;
    let fits = |node, n| most.get(&node).is_none_or(|m| *m < n as i64);
    let known = |lengths: HashMap<u32, Option<usize>>| {
        lengths.into_iter().filter_map(|(node, n)| Some((node, n.filter(|n| fits(node, *n))?)))
    };
    // A parameter that takes numbers one after the other takes any number of them.
    for (k, m) in &p.methods {
        for q in &m.params {
            let Some(t) = f.locals.get(&(k.clone(), q.name.clone())) else { continue };
            if a.listed.contains(&f.root(t.node)) {
                a.kept.remove(&f.root(t.node));
            }
        }
    }
    let mut out: HashMap<u32, usize> = known(a.kept).collect();
    out.extend(known(a.lengths));
    // What holds others of its kind in an array holds them somewhere else, in a `Vec`.
    let around: Vec<u32> = out.keys().filter(|n| within_itself(p, f, &out, **n)).copied().collect();
    around.iter().for_each(|n| {
        out.remove(n);
    });
    // One of arrays that are no such arrays themselves is a `Vec` like them.
    loop {
        let odd: Vec<u32> = out
            .keys()
            .filter(|n| {
                let row = f.root(f.nodes[**n as usize].args[0].node);
                matches!(f.nodes[row as usize].shape, Shape::Array) && !out.contains_key(&row)
            })
            .copied()
            .collect();
        // Rust has no `==` for an array in one and a `Vec` in the other.
        let unlike = a.compared.iter().filter(|(x, y)| out.get(x) != out.get(y));
        let unlike = unlike.flat_map(|(x, y)| [*x, *y]).filter(|n| out.contains_key(n));
        let odd: HashSet<u32> = odd.into_iter().chain(unlike).collect();
        if odd.is_empty() {
            return out;
        }
        odd.iter().for_each(|n| {
            out.remove(n);
        });
    }
}

/// The length of a new array, if it is a number in the program.
fn length(e: &Expr) -> Option<usize> {
    let n = match &e.kind {
        ExprKind::NewArray(dims) => match dims[0].kind {
            ExprKind::Int(n) => usize::try_from(n).ok()?,
            _ => return None,
        },
        ExprKind::Items(items) if matches!(e.ty, Type::Array(_)) => items.len(),
        _ => return None,
    };
    (1..=32).contains(&n).then_some(n)
}

/// How many numbers are as well copied as lent.
pub const FEW: usize = 4;

/// Whether the operation takes and gives arrays as they are, as elements of something or alone.
fn passes(op: &str) -> bool {
    matches!(
        op,
        "needed"
            | "array.len"
            | "list.push"
            | "list.at"
            | "list.get"
            | "list.put"
            | "list.of"
            | "deque.push_back"
            | "deque.push_front"
            | "deque.offer"
            | "deque.offer_front"
            | "deque.first"
            | "deque.last"
            | "deque.pop_back"
            | "deque.pop_front"
            | "deque.poll_back"
            | "deque.poll_front"
            | "deque.peek_back"
            | "deque.peek_front"
            | "map.put"
            | "map.get"
            | "map.at"
    )
}

struct Fixed<'a> {
    f: &'a Facts,
    method: MethodKey,
    /// Of each group of places, the length of all of its arrays, or that it cannot be.
    lengths: HashMap<u32, Option<usize>>,
    /// The same for the arrays that nothing writes to once they are made: a copy is as good as the
    /// array.
    kept: HashMap<u32, Option<usize>>,
    /// Those that something goes through, or asks for their length.
    listed: HashSet<u32>,
    /// The largest number that indexes one: rustc refuses one that it sees to be outside.
    most: HashMap<u32, i64>,
    /// The locals that have an array of their own, or are the rows of one.
    owners: HashSet<(MethodKey, String)>,
    /// The arrays, and those in containers, that are compared with one another by what is in them.
    compared: Vec<(u32, u32)>,
}

impl Fixed<'_> {
    fn stmt(&mut self, s: &Stmt, inner: bool) {
        match &s.kind {
            StmtKind::Let { init: Some(init), .. } => self.expr(init, length(init).is_some(), inner),
            StmtKind::Each { over, body, .. } => {
                self.lists(over);
                self.expr(over, true, inner);
                body.iter().for_each(|s| self.stmt(s, inner));
            }
            StmtKind::Expr(e) => self.expr(e, true, inner),
            _ => {
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e, false, inner));
                stmts.into_iter().for_each(|s| self.stmt(s, inner));
            }
        }
    }

    /// `good`: what is around `e` only looks into it, or gives it a place. `inner`: it is in a
    /// function value.
    fn expr(&mut self, e: &Expr, good: bool, inner: bool) {
        if let Some(t) = self.f.exprs[e.id as usize]
            && *self.f.shape(t) == Shape::Array
        {
            self.keep(e, t);
            let owned = match &e.kind {
                ExprKind::Local(n) => !inner && self.owners.contains(&(self.method.clone(), n.clone())),
                ExprKind::Field { .. } | ExprKind::Index { .. } => true,
                ExprKind::Assign { value, .. } => length(value).is_some(),
                ExprKind::NewArray(_) | ExprKind::Items(_) => length(e).is_some() && self.holds(t),
                _ => false,
            };
            let mut mine = if good && owned && !self.f.null(t) { Ok(length(e)) } else { Err(()) };
            let root = self.f.root(t.node);
            if let ExprKind::NewArray(dims) = &e.kind {
                // The rows are made with the array.
                let mut row = t;
                for d in &dims[1..] {
                    row = self.f.arg(row, 0);
                    let n = match d.kind {
                        ExprKind::Int(n @ 1..=32) if self.holds(row) => Some(n as usize),
                        _ => None,
                    };
                    let root = self.f.root(row.node);
                    match (self.lengths.get(&root), n) {
                        (None, Some(n)) => drop(self.lengths.insert(root, Some(n))),
                        (Some(Some(m)), Some(n)) if *m == n => {}
                        _ => {
                            self.lengths.insert(root, None);
                            mine = Err(());
                        }
                    }
                }
            }
            match (self.lengths.get(&root), mine) {
                (Some(None), _) | (_, Ok(None)) => {}
                (None, Ok(Some(n))) => drop(self.lengths.insert(root, Some(n))),
                (Some(Some(m)), Ok(Some(n))) if *m == n => {}
                _ => drop(self.lengths.insert(root, None)),
            }
        }
        match &e.kind {
            ExprKind::Index { array, index } => {
                if let (ExprKind::Int(n), Some(t)) = (&index.kind, self.f.exprs[array.id as usize]) {
                    let most = self.most.entry(self.f.root(t.node)).or_insert(*n);
                    *most = (*most).max(*n);
                } else {
                    self.lists(array);
                }
                self.expr(array, true, inner);
                self.expr(index, false, inner);
            }
            ExprKind::Assign { target, value } => {
                let fresh = length(value).is_some();
                self.expr(target, fresh, inner);
                self.expr(value, fresh, inner);
            }
            ExprKind::Op(op, args) => {
                if op == "array.len" {
                    self.lists(&args[0]);
                }
                if matches!(op.as_str(), "array.equals" | "equals")
                    && let [Some(x), Some(y)] = [&args[0], &args[1]].map(|a| self.f.exprs[a.id as usize])
                {
                    self.compare(x, y, 0);
                }
                for (i, a) in args.iter().enumerate() {
                    if let Some(t) = self.f.exprs[a.id as usize]
                        && *self.f.shape(t) == Shape::Array
                        && !passes(op)
                    {
                        self.kept.insert(self.f.root(t.node), None);
                    }
                    self.expr(a, i == 0 && matches!(op.as_str(), "array.len" | "array.fill"), inner);
                }
            }
            ExprKind::Items(items) => items.iter().for_each(|i| self.expr(i, length(i).is_some(), inner)),
            ExprKind::Lambda { body, .. } => body.iter().for_each(|s| self.stmt(s, true)),
            _ => {
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e, false, inner));
                stmts.into_iter().for_each(|s| self.stmt(s, inner));
            }
        }
    }

    fn compare(&mut self, x: crate::infer::Ty, y: crate::infer::Ty, depth: u32) {
        let (a, b) = (self.f.root(x.node), self.f.root(y.node));
        let (one, other) = (self.f.node(x), self.f.node(y));
        if a == b || depth > 8 || one.shape != other.shape || matches!(one.shape, Shape::Class(_)) {
            return;
        }
        if one.shape == Shape::Array {
            self.compared.push((a, b));
        }
        for (x, y) in one.args.iter().zip(&other.args) {
            self.compare(*x, *y, depth + 1);
        }
    }

    fn lists(&mut self, array: &Expr) {
        if let Some(t) = self.f.exprs[array.id as usize] {
            self.listed.insert(self.f.root(t.node));
        }
    }

    /// Notes what `e` says of the arrays that nothing writes to.
    fn keep(&mut self, e: &Expr, t: crate::infer::Ty) {
        let small =
            matches!(self.f.shape(self.f.arg(t, 0)), Shape::Prim(_)) && !self.f.null(self.f.arg(t, 0));
        let n = match &e.kind {
            _ if self.f.node(t).written || !small => None,
            ExprKind::NewArray(_) | ExprKind::Items(_) => length(e).filter(|n| *n <= FEW),
            ExprKind::Op(op, _) if !passes(op) => None,
            _ => return,
        };
        let known = self.kept.entry(self.f.root(t.node)).or_insert(n);
        if *known != n {
            *known = None;
        }
    }

    /// Whether the elements are such as Rust can repeat: numbers, what can be missing, or rows of
    /// them.
    fn holds(&self, t: crate::infer::Ty) -> bool {
        let mut elem = self.f.arg(t, 0);
        while *self.f.shape(elem) == Shape::Array && !self.f.null(elem) {
            elem = self.f.arg(elem, 0);
        }
        self.f.null(elem) || matches!(self.f.shape(elem), Shape::Prim(_))
    }
}
