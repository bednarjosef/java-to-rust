//! Objects that are always found in one list, named by their position there.
//!
//! Where a program holds on to an element of a list and changes the list's objects meanwhile, a
//! loan of the element is in the way: `let mut best = &mut rows[0]; for row in rows { .. }`. The
//! position is not, and it says as much: `let mut best = 0; for (i, row) in rows.iter().enumerate()`.
//! A local that is always an element of one list becomes its position there, and a method that
//! always gives one gives its position.
//!
//! That holds where nothing moves the list's elements for as long as the local is used, and where
//! an object is in the list only once. The first is found out here; the second is so for objects
//! that no pool holds, since each is in one place only: if the class goes to a pool after all, the
//! program is written without positions.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The families whose objects were named by position so far, and in which methods.
#[derive(Default)]
pub struct Tries {
    named: HashSet<String>,
    /// Those that go to a pool in spite of it.
    pooled: HashSet<String>,
    /// How often a method was changed for a family.
    done: HashMap<(String, MethodKey), u8>,
}

impl Tries {
    /// The program written another way, so that the family needs no pool; if there is one.
    /// `methods` are those that ask for the pool. `first`: the program without any positions.
    pub fn instead(
        &mut self,
        first: &Closed,
        p: &Closed,
        f: &Facts,
        family: &str,
        methods: &[&MethodKey],
    ) -> Option<Closed> {
        if self.pooled.contains(family) {
            return None;
        }
        let classes = relatives(p, family);
        for m in methods {
            let done = self.done.entry((family.to_string(), (*m).clone())).or_default();
            while *done < 2 {
                *done += 1;
                if let Some(next) = by_position(p, f, &classes, m, *done == 2) {
                    self.named.insert(family.to_string());
                    return Some(next);
                }
            }
        }
        // In a pool, one object can be in a list twice.
        self.pooled.insert(family.to_string());
        self.named.remove(family).then(|| {
            self.done.clear();
            first.clone()
        })
    }

    /// Whether the program has positions; from now on it has none.
    pub fn give_up(&mut self) -> bool {
        self.done.clear();
        let named = std::mem::take(&mut self.named);
        let any = !named.is_empty();
        self.pooled.extend(named);
        any
    }
}

/// The classes that share objects with the class: those above and under it.
fn relatives(p: &Closed, class: &str) -> HashSet<String> {
    let mut out = HashSet::from([class.to_string()]);
    loop {
        let more: Vec<String> = p
            .classes
            .keys()
            .filter(|c| !out.contains(*c) && out.iter().any(|x| p.extends(c, x) || p.extends(x, c)))
            .cloned()
            .collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

/// The program with the locals of `method` that hold objects of `classes` as positions, and with
/// what other methods have to give and take for that; if some of them can be. With `all`, also the
/// names of loops and of what a position already names.
pub fn by_position(
    p: &Closed,
    f: &Facts,
    classes: &HashSet<String>,
    method: &MethodKey,
    all: bool,
) -> Option<Closed> {
    let mut n = Namer {
        p,
        f,
        classes,
        whole: all.then(|| method.clone()),
        deeds: AllDeeds::find(p, f),
        scopes: p
            .methods
            .iter()
            .map(|(k, m)| (k.clone(), Scope::of(m.body.as_deref().unwrap_or_default())))
            .collect(),
        locals: BTreeMap::new(),
        results: BTreeMap::new(),
        open: HashSet::new(),
        caught: catches_positions(p),
    };
    let mut best = all.then(|| n.rewritten()).flatten();
    let seeds: Vec<&str> = n.scopes[method].lets.keys().copied().collect();
    let mut seeds: Vec<&str> = seeds.into_iter().filter(|x| n.is_local(method, x)).collect();
    seeds.sort();
    for x in seeds {
        if n.element(method, x).is_some() {
            continue;
        }
        let before = (n.locals.clone(), n.results.clone());
        let named = n.local(method, x).and_then(|_| n.callers()).and_then(|()| n.rewritten());
        match named {
            Some(program) => best = Some(program),
            None => (n.locals, n.results) = before,
        }
        n.open.clear();
    }
    best
}

/// Whether the program looks at the failure that a position outside of a list is.
fn catches_positions(p: &Closed) -> bool {
    let mut found = false;
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches, .. } = &s.kind {
                found |= catches.iter().flat_map(|c| &c.classes).any(|c| {
                    c.contains("OutOfBounds")
                        || c.ends_with("RuntimeException")
                        || c.ends_with(".Exception")
                        || c.ends_with("Throwable")
                });
            }
        });
    }
    found
}

/// The names that a method gives to values, and where each can be seen.
#[derive(Default)]
struct Scope<'a> {
    /// The value that a local is declared with, and the statements after it.
    lets: HashMap<&'a str, (&'a Type, Option<&'a Expr>, &'a [Stmt])>,
    /// What a loop walks, and its body.
    eachs: HashMap<&'a str, (&'a Expr, &'a [Stmt])>,
    assigned: HashMap<&'a str, Vec<&'a Expr>>,
    returned: Vec<&'a Expr>,
    /// The locals that a function value uses, which can run at any time.
    captured: HashSet<&'a str>,
    /// Names that something else gives a value.
    other: HashSet<&'a str>,
    /// Something runs after a `return`.
    last: bool,
}

impl<'a> Scope<'a> {
    fn of(body: &'a [Stmt]) -> Scope<'a> {
        let mut out = Scope::default();
        out.stmts(body, false);
        out
    }

    fn stmts(&mut self, body: &'a [Stmt], inner: bool) {
        for (i, s) in body.iter().enumerate() {
            match &s.kind {
                StmtKind::Let { name, ty, init } => {
                    if self.lets.insert(name, (ty, init.as_ref(), &body[i + 1..])).is_some() {
                        self.other.insert(name);
                    }
                }
                StmtKind::Each { name, over, body, .. } => {
                    if self.eachs.insert(name, (over, body)).is_some() {
                        self.other.insert(name);
                    }
                }
                StmtKind::Return(Some(e)) if !inner => self.returned.push(e),
                StmtKind::Try { resources, catches, last, .. } => {
                    self.last |= !last.is_empty() || !resources.is_empty();
                    self.other.extend(resources.iter().map(|r| r.name.as_str()));
                    self.other.extend(catches.iter().map(|c| c.name.as_str()));
                }
                _ => {}
            }
            let (mut exprs, mut lists) = (Vec::new(), Vec::new());
            stmt_children(s, &mut |e| exprs.push(e), &mut |_| {});
            exprs.into_iter().for_each(|e| self.expr(e, inner));
            parts(s, &mut |b| lists.push(b));
            lists.into_iter().for_each(|b| self.stmts(b, inner));
        }
    }

    fn expr(&mut self, e: &'a Expr, inner: bool) {
        match &e.kind {
            ExprKind::Local(n) if inner => {
                self.captured.insert(n);
            }
            ExprKind::Assign { target, value } => {
                if let ExprKind::Local(n) = &target.kind {
                    self.assigned.entry(n).or_default().push(value);
                }
            }
            ExprKind::Lambda { params, body, .. } => {
                self.other.extend(params.iter().map(|p| p.name.as_str()));
                self.stmts(body, true);
            }
            ExprKind::Match { arms, .. } => {
                for a in arms {
                    a.pats.iter().for_each(|p| self.pattern(p));
                    self.stmts(&a.body, inner);
                }
            }
            _ => {}
        }
        let mut exprs = Vec::new();
        children(e, &mut |e| exprs.push(e), &mut |_| {});
        exprs.into_iter().for_each(|e| self.expr(e, inner));
    }

    fn pattern(&mut self, p: &'a Pat) {
        match p {
            Pat::Type { bind: Some(n), .. } => {
                self.other.insert(n);
            }
            Pat::Record { subs, .. } => subs.iter().for_each(|p| self.pattern(p)),
            _ => {}
        }
    }
}

/// Calls `f` on each list of statements directly in `s`.
fn parts<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a [Stmt])) {
    match &s.kind {
        StmtKind::If { t, e, .. } => {
            f(t);
            f(e);
        }
        StmtKind::Loop { body, update, .. } => {
            f(body);
            f(update);
        }
        StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => f(body),
        StmtKind::Try { body, catches, last, .. } => {
            f(body);
            catches.iter().for_each(|c| f(&c.body));
            f(last);
        }
        _ => {}
    }
}

/// What running a piece of the program does to lists and to the fields that lead to them.
#[derive(Default, Clone, PartialEq)]
struct Deeds {
    /// The kinds of containers whose elements it moves or replaces.
    moved: HashSet<u32>,
    /// It does so to some that are not known.
    any: bool,
    /// The fields and statics that it gives another value.
    given: HashSet<(String, String)>,
}

impl Deeds {
    fn join(&mut self, other: &Deeds) {
        self.moved.extend(&other.moved);
        self.any |= other.any;
        self.given.extend(other.given.iter().cloned());
    }
}

/// What a piece of the program does itself, and what it calls.
#[derive(Default)]
struct Found {
    deeds: Deeds,
    calls: HashSet<MethodKey>,
    /// It runs function values, which can be any of the program's.
    unknown: bool,
}

struct AllDeeds {
    methods: HashMap<MethodKey, Deeds>,
    functions: Deeds,
}

impl AllDeeds {
    fn find(p: &Closed, f: &Facts) -> AllDeeds {
        let found: HashMap<&MethodKey, Found> =
            p.methods.iter().map(|(k, m)| (k, look(p, f, m.body.as_deref().unwrap_or_default()))).collect();
        let mut functions = Vec::new();
        for m in p.methods.values() {
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        functions.push(look(p, f, body));
                    }
                },
                &mut |_| {},
            );
        }
        let mut out = AllDeeds {
            methods: found.iter().map(|(k, x)| ((*k).clone(), x.deeds.clone())).collect(),
            functions: Deeds::default(),
        };
        loop {
            let mut changed = false;
            for (k, x) in &found {
                let mine = out.of(x);
                if mine != out.methods[*k] {
                    changed = true;
                    out.methods.insert((*k).clone(), mine);
                }
            }
            let mut all = out.functions.clone();
            functions.iter().for_each(|x| all.join(&out.of(x)));
            if all != out.functions {
                changed = true;
                out.functions = all;
            }
            if !changed {
                return out;
            }
        }
    }

    fn of(&self, x: &Found) -> Deeds {
        let mut all = x.deeds.clone();
        x.calls.iter().filter_map(|k| self.methods.get(k)).for_each(|d| all.join(d));
        if x.unknown {
            all.join(&self.functions);
        }
        all
    }
}

fn look(p: &Closed, f: &Facts, body: &[Stmt]) -> Found {
    let mut out = Found { calls: touches::calls(p, body), ..Found::default() };
    let root = |e: &Expr| f.exprs[e.id as usize].map(|t| f.root(t.node));
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    out.deeds.given.insert((class.clone(), name.clone()));
                }
                ExprKind::Index { array, .. } => match root(array) {
                    Some(node) => {
                        out.deeds.moved.insert(node);
                    }
                    None => out.deeds.any = true,
                },
                _ => {}
            },
            ExprKind::Op(name, args) => {
                out.unknown |= name == "call"
                    || args.iter().any(|a| matches!(f.shape(f.of(a)), Shape::Fn | Shape::Unknown));
                let prints = name.starts_with("out.") || name.starts_with("err.");
                if !touches::reads(name) && !prints && name != "list.view" {
                    out.deeds.any |= name.starts_with("iter.");
                    out.deeds.moved.extend(args.iter().filter(|a| holds_elements(&a.ty)).filter_map(root));
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
    out
}

fn holds_elements(t: &Type) -> bool {
    matches!(t, Type::Array(_) | Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..))
}

/// What one value of a local or a result is.
enum Leaf<'a> {
    /// The element of the list at an index.
    At(&'a Expr, &'a Expr),
    /// The element that a loop over the list has come to.
    Each(&'a Expr, &'a str),
    Local(&'a str),
    Call(&'a Expr, MethodKey),
    Null,
}

/// A local or a result that is an element of the list, or nothing if `null`.
#[derive(Clone)]
struct Spot {
    list: Expr,
    null: bool,
}

struct Namer<'a> {
    p: &'a Closed,
    f: &'a Facts,
    classes: &'a HashSet<String>,
    /// The method in which every object of the classes is to be named by position.
    whole: Option<MethodKey>,
    deeds: AllDeeds,
    scopes: HashMap<MethodKey, Scope<'a>>,
    locals: BTreeMap<(MethodKey, String), Spot>,
    results: BTreeMap<MethodKey, Spot>,
    /// The methods whose results are being looked at.
    open: HashSet<MethodKey>,
    caught: bool,
}

impl<'a> Namer<'a> {
    fn is_object(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c, _) if self.classes.contains(c))
    }

    fn is_local(&self, m: &MethodKey, x: &str) -> bool {
        let s = &self.scopes[m];
        s.lets.get(x).is_some_and(|(ty, ..)| self.is_object(ty))
            && !s.captured.contains(x)
            && !s.other.contains(x)
            && !s.eachs.contains_key(x)
    }

    /// The list and the position of an element that has a name already: what a loop has come to, or
    /// what a local takes from a place in the list that keeps its number.
    fn element(&self, m: &MethodKey, x: &str) -> Option<Leaf<'a>> {
        let s = &self.scopes[m];
        if s.other.contains(x) || s.assigned.contains_key(x) {
            return None;
        }
        if let Some((name, (over, body))) = s.eachs.get_key_value(x) {
            let whole = matches!(over.ty, Type::List(_) | Type::Array(_));
            return (whole && path(over) && self.still(body, over)).then_some(Leaf::Each(over, name));
        }
        let (_, init, rest) = s.lets.get(x)?;
        let (list, index) = at(init.as_ref()?)?;
        let rest = used(rest, x);
        let steady = match &index.kind {
            ExprKind::Int(_) => true,
            ExprKind::Local(i) => !assigns(rest, i),
            _ => false,
        };
        (steady && path(list) && self.still(rest, list)).then_some(Leaf::At(list, index))
    }

    /// Whether running the statements leaves the list, and all that leads to it, as it is.
    fn still(&self, body: &[Stmt], list: &Expr) -> bool {
        let deeds = self.deeds.of(&look(self.p, self.f, body));
        let mut place = list;
        while let ExprKind::Field { obj, class, name } = &place.kind {
            if deeds.given.contains(&(class.clone(), name.clone())) {
                return false;
            }
            place = obj;
        }
        let kept = match &place.kind {
            ExprKind::Local(n) => !assigns(body, n),
            ExprKind::Static { class, name } => !deeds.given.contains(&(class.clone(), name.clone())),
            _ => true,
        };
        kept && !deeds.any && !deeds.moved.contains(&self.f.root(self.f.of(list).node))
    }

    /// The method that a call runs, if there is only one that it can.
    fn target(&self, e: &Expr) -> Option<MethodKey> {
        let ExprKind::Call { class, method, direct, .. } = &e.kind else { return None };
        if *direct {
            return Some((class.clone(), method.clone()));
        }
        let mut all: Vec<String> = self.p.targets(class, method).into_iter().map(|(_, o)| o).collect();
        all.sort();
        all.dedup();
        let [owner] = &all[..] else { return None };
        Some((owner.clone(), method.clone()))
    }

    /// What the value can be, if each is an element of a list that has a name.
    fn leaves(&self, m: &MethodKey, e: &'a Expr, out: &mut Vec<Leaf<'a>>) -> Option<()> {
        match &e.kind {
            ExprKind::Null => out.push(Leaf::Null),
            ExprKind::Cond { t, e, .. } => {
                self.leaves(m, t, out)?;
                self.leaves(m, e, out)?;
            }
            ExprKind::Cast(inner) if self.is_object(&inner.ty) => self.leaves(m, inner, out)?,
            ExprKind::Local(n) => match self.element(m, n) {
                Some(leaf) => out.push(leaf),
                None => out.push(Leaf::Local(n)),
            },
            ExprKind::Call { .. } if self.is_object(&e.ty) => out.push(Leaf::Call(e, self.target(e)?)),
            _ if self.is_object(&e.ty) => {
                let (list, index) = at(e)?;
                out.push(Leaf::At(list, index));
            }
            _ => return None,
        }
        Some(())
    }

    /// Makes the local, and those it takes values from, positions in one list.
    fn local(&mut self, m: &MethodKey, x: &str) -> Option<Spot> {
        if let Some(s) = self.locals.get(&(m.clone(), x.to_string())) {
            return Some(s.clone());
        }
        let mut group = vec![x.to_string()];
        let mut nulls: HashSet<String> = HashSet::new();
        let mut flows: Vec<(String, String)> = Vec::new();
        let mut list: Option<Expr> = None;
        let mut i = 0;
        while i < group.len() {
            let x = group[i].clone();
            i += 1;
            if !self.is_local(m, &x) {
                return None;
            }
            let s = &self.scopes[m];
            let (_, init, rest) = s.lets[x.as_str()];
            // A place outside of the list is a failure of the statement that asks for it.
            let late = self.caught
                && init.is_some_and(|e| at(e).is_some())
                && !mentions(&rest[..1.min(rest.len())], &x);
            if late {
                return None;
            }
            let sources: Vec<&'a Expr> =
                init.into_iter().chain(s.assigned.get(x.as_str()).into_iter().flatten().copied()).collect();
            for e in sources {
                let mut leaves = Vec::new();
                self.leaves(m, e, &mut leaves)?;
                for leaf in leaves {
                    let found = match leaf {
                        Leaf::Null => {
                            nulls.insert(x.clone());
                            continue;
                        }
                        Leaf::Local(y) => {
                            flows.push((y.to_string(), x.clone()));
                            if let Some(spot) = self.locals.get(&(m.clone(), y.to_string())).cloned() {
                                if spot.null {
                                    nulls.insert(y.to_string());
                                }
                                spot.list
                            } else {
                                if !group.iter().any(|z| z == y) {
                                    group.push(y.to_string());
                                }
                                continue;
                            }
                        }
                        Leaf::At(l, _) | Leaf::Each(l, _) => l.clone(),
                        Leaf::Call(e, k) => {
                            let spot = self.result(&k)?;
                            if spot.null {
                                nulls.insert(x.clone());
                            }
                            self.seen_from(e, &k, &spot.list)?
                        }
                    };
                    same(&mut list, found)?;
                }
            }
        }
        let list = list?;
        if !path(&list) || !self.names_no_element(&list) {
            return None;
        }
        while let Some((_, to)) = flows.iter().find(|(from, to)| nulls.contains(from) && !nulls.contains(to))
        {
            nulls.insert(to.clone());
        }
        for x in &group {
            let (.., rest) = self.scopes[m].lets[x.as_str()];
            let rest = used(rest, x);
            // The list has to have its name before the local has.
            let declared = match root_local(&list) {
                None => true,
                Some(n) => self.visible(m, n, rest),
            };
            if !declared || !self.still(rest, &list) {
                return None;
            }
            let null = nulls.contains(x);
            if null && self.f.null(self.f.arg(self.f.of(&list), 0)) {
                return None;
            }
            self.locals.insert((m.clone(), x.clone()), Spot { list: list.clone(), null });
        }
        self.locals.get(&(m.clone(), x.to_string())).cloned()
    }

    /// Whether the name can be seen by the statements.
    fn visible(&self, m: &MethodKey, name: &str, from: &[Stmt]) -> bool {
        let s = &self.scopes[m];
        let within = |outer: &[Stmt]| {
            let mut found = from.is_empty();
            walk(outer, &mut |_| {}, &mut |x| found |= from.first().is_some_and(|y| std::ptr::eq(x, y)));
            found
        };
        match (s.lets.get(name), s.eachs.get(name)) {
            (Some((.., rest)), None) => within(rest),
            (None, Some((_, body))) => within(body),
            (None, None) => self.p.methods[m].params.iter().any(|p| p.name == name),
            _ => false,
        }
    }

    /// Whether nothing on the way to the list is an object that positions could name.
    fn names_no_element(&self, list: &Expr) -> bool {
        let mut place = list;
        while let ExprKind::Field { obj, .. } = &place.kind {
            if self.is_object(&obj.ty) {
                return false;
            }
            place = obj;
        }
        true
    }

    /// Makes the method give the position of what it gives.
    fn result(&mut self, k: &MethodKey) -> Option<Spot> {
        if let Some(s) = self.results.get(k) {
            return Some(s.clone());
        }
        let method = self.p.methods.get(k)?;
        let scope = &self.scopes[k];
        if !self.is_object(&method.ret)
            || matches!(method.kind, MethodKind::Ctor)
            || scope.last
            || scope.returned.is_empty()
            || !self.open.insert(k.clone())
            || !self.called_by_name(k)
        {
            return None;
        }
        let mut list: Option<Expr> = None;
        let mut null = false;
        for e in scope.returned.clone() {
            let mut leaves = Vec::new();
            self.leaves(k, e, &mut leaves)?;
            for leaf in leaves {
                let found = match leaf {
                    Leaf::Null => {
                        null = true;
                        continue;
                    }
                    Leaf::Local(y) => {
                        let spot = self.local(k, y)?;
                        null |= spot.null;
                        spot.list
                    }
                    Leaf::At(l, _) | Leaf::Each(l, _) => l.clone(),
                    Leaf::Call(e, k) => {
                        let spot = self.result(&k)?;
                        null |= spot.null;
                        self.seen_from(e, &k, &spot.list)?
                    }
                };
                same(&mut list, found)?;
            }
        }
        let list = list?;
        // Those who call it have to be able to name the list.
        if let Some(n) = root_local(&list)
            && (!method.params.iter().any(|p| p.name == n) || assigns(method.body.as_deref()?, n))
        {
            return None;
        }
        if !path(&list)
            || !self.names_no_element(&list)
            || null && self.f.null(self.f.arg(self.f.of(&list), 0))
        {
            return None;
        }
        self.open.remove(k);
        let spot = Spot { list, null };
        self.results.insert(k.clone(), spot.clone());
        Some(spot)
    }

    /// Whether each call of the method can only be one of it, and nothing else calls it.
    fn called_by_name(&self, k: &MethodKey) -> bool {
        let runs = |e: &Expr| match &e.kind {
            ExprKind::Call { class, method, direct, .. } if *method == k.1 => {
                *direct && *class == k.0 || self.p.targets(class, method).iter().any(|(_, o)| *o == k.0)
            }
            _ => false,
        };
        let mut fine = *k != self.p.entry && !crate::plan::enum_body(self.p, &k.0);
        for m in self.p.methods.values() {
            let body = m.body.as_deref().unwrap_or_default();
            walk(body, &mut |e| fine &= !runs(e) || self.target(e).is_some(), &mut |_| {});
        }
        // Statics and constants get their values as they are written.
        let constants = self.p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
        for e in self.p.statics.iter().filter_map(|s| s.init.as_ref()).chain(constants) {
            walk_expr(e, &mut |e| fine &= !runs(e), &mut |_| {});
        }
        fine
    }

    /// The list of a method's result as the call names it.
    fn seen_from(&self, call: &Expr, k: &MethodKey, list: &Expr) -> Option<Expr> {
        let ExprKind::Call { recv, args, .. } = &call.kind else { return None };
        let params = &self.p.methods[k].params;
        fn go(list: &Expr, recv: Option<&Expr>, args: &[Expr], params: &[Param]) -> Option<Expr> {
            Some(match &list.kind {
                ExprKind::This => recv?.clone(),
                ExprKind::Local(n) => args.get(params.iter().position(|p| p.name == *n)?)?.clone(),
                ExprKind::Field { obj, class, name } => Expr {
                    kind: ExprKind::Field {
                        obj: Box::new(go(obj, recv, args, params)?),
                        class: class.clone(),
                        name: name.clone(),
                    },
                    ..list.clone()
                },
                _ => list.clone(),
            })
        }
        go(list, recv.as_deref(), args, params).filter(|l| path(l) && self.names_no_element(l))
    }

    /// Makes positions of the locals that calls give one that can be missing.
    fn callers(&mut self) -> Option<()> {
        loop {
            let mut wanted = Vec::new();
            for (m, s) in &self.scopes {
                let given = s.lets.iter().filter_map(|(x, (_, init, _))| Some((*x, (*init)?)));
                let assigned = s.assigned.iter().flat_map(|(x, all)| all.iter().map(|e| (*x, *e)));
                for (x, e) in given.chain(assigned) {
                    let missing = self.target(e).and_then(|k| self.results.get(&k)).is_some_and(|r| r.null);
                    if missing && !self.locals.contains_key(&(m.clone(), x.to_string())) {
                        wanted.push((m.clone(), x.to_string()));
                    }
                }
            }
            wanted.sort();
            let Some((m, x)) = wanted.into_iter().next() else { return Some(()) };
            self.local(&m, &x)?;
        }
    }

    fn rewritten(&self) -> Option<Closed> {
        let mut p = self.p.clone();
        let mut w = Writer {
            n: self,
            method: MethodKey::default(),
            next: p.exprs,
            inner: false,
            needed: Vec::new(),
            taken: HashSet::new(),
            changed: false,
        };
        for (k, m) in &mut p.methods {
            let Some(body) = &mut m.body else { continue };
            w.method = k.clone();
            w.taken = names(&m.params, body);
            w.stmts(body)?;
            if let Some(r) = self.results.get(k) {
                m.ret = spot_type(r.null);
            }
        }
        if !w.changed {
            return None;
        }
        p.exprs = w.next;
        for (id, from) in w.needed {
            let text = from.and_then(|from| self.p.needed.get(&from).cloned()).unwrap_or(Some(String::new()));
            p.needed.insert(id, text);
        }
        Some(p)
    }
}

fn names(params: &[Param], body: &[Stmt]) -> HashSet<String> {
    let mut out: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
            out.insert(name.clone());
        }
    });
    out
}

fn spot_type(null: bool) -> Type {
    if null { Type::Boxed(Box::new(Type::Index)) } else { Type::Index }
}

/// The list and the index of what takes an element of a list.
fn at(e: &Expr) -> Option<(&Expr, &Expr)> {
    match &e.kind {
        ExprKind::Index { array, index } => Some((array, index)),
        ExprKind::Op(name, args) if name == "list.get" => Some((&args[0], &args[1])),
        _ => None,
    }
}

/// Whether the expression only names a place, step by step.
fn path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
        ExprKind::Field { obj, .. } => path(obj),
        _ => false,
    }
}

fn root_local(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::Field { obj, .. } => root_local(obj),
        _ => None,
    }
}

fn same(list: &mut Option<Expr>, found: Expr) -> Option<()> {
    match list {
        None => *list = Some(found),
        Some(l) if crate::generate::same_place(l, &found) => {}
        _ => return None,
    }
    Some(())
}

/// Whether the statements name the local.
fn mentions(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// The statements up to the last that names the local.
fn used<'a>(body: &'a [Stmt], name: &str) -> &'a [Stmt] {
    let end = body.iter().rposition(|s| mentions(std::slice::from_ref(s), name)).map_or(0, |i| i + 1);
    &body[..end]
}

/// Writes positions where the objects were.
struct Writer<'n, 'a> {
    n: &'n Namer<'a>,
    method: MethodKey,
    next: ExprId,
    /// In the body of a function value.
    inner: bool,
    /// Positions that have to be there, with the object that had to be.
    needed: Vec<(ExprId, Option<ExprId>)>,
    taken: HashSet<String>,
    changed: bool,
}

impl Writer<'_, '_> {
    fn new(&mut self, kind: ExprKind, ty: Type, line: u32) -> Expr {
        let id = self.next;
        self.next += 1;
        Expr { id, ty, line, kind }
    }

    /// The same again, with numbers of its own.
    fn again(&mut self, e: &Expr) -> Expr {
        let mut e = e.clone();
        rewrite(&mut e, &mut |e| {
            e.id = self.next;
            self.next += 1;
        });
        e
    }

    fn spot(&self, x: &str) -> Option<Spot> {
        self.n.locals.get(&(self.method.clone(), x.to_string())).cloned()
    }

    fn whole(&self) -> bool {
        self.n.whole.as_ref() == Some(&self.method)
    }

    fn stmts(&mut self, body: &mut Vec<Stmt>) -> Option<()> {
        let mut out = Vec::new();
        for mut s in std::mem::take(body) {
            if self.whole()
                && let StmtKind::Let { name, ty, .. } = &s.kind
                && self.n.is_object(ty)
                && self.spot(name).is_none()
                && let Some(Leaf::At(..)) = self.n.element(&self.method, name)
            {
                continue;
            }
            self.stmt(&mut s)?;
            out.push(s);
        }
        *body = out;
        Some(())
    }

    fn stmt(&mut self, s: &mut Stmt) -> Option<()> {
        let line = s.line;
        match &mut s.kind {
            StmtKind::Let { name, ty, init } => {
                if let Some(spot) = self.spot(name) {
                    *ty = spot_type(spot.null);
                    return init.iter_mut().try_for_each(|e| self.position(e));
                }
                init.iter_mut().try_for_each(|e| self.expr(e))
            }
            StmtKind::Expr(e) => {
                if let ExprKind::Assign { target, value } = &mut e.kind
                    && let ExprKind::Local(x) = &target.kind
                    && let Some(spot) = self.spot(x)
                {
                    target.ty = spot_type(spot.null);
                    e.ty = Type::Void;
                    return self.position(value);
                }
                if let Some(k) = self.n.target(e)
                    && let Some(r) = self.n.results.get(&k)
                {
                    e.ty = spot_type(r.null);
                    return self.parts(e);
                }
                self.expr(e)
            }
            StmtKind::Return(Some(e)) if !self.inner && self.n.results.contains_key(&self.method) => {
                self.position(e)
            }
            StmtKind::Return(e) => e.iter_mut().try_for_each(|e| self.expr(e)),
            StmtKind::Throw(e) | StmtKind::Yield(e) => self.expr(e),
            StmtKind::If { c, t, e } => {
                self.expr(c)?;
                self.stmts(t)?;
                self.stmts(e)
            }
            StmtKind::Loop { cond, update, body, .. } => {
                cond.iter_mut().try_for_each(|c| self.expr(c))?;
                self.stmts(body)?;
                self.stmts(update)
            }
            StmtKind::Each { label, name, over, body, .. } => {
                if self.whole() && self.n.is_object(&element_type(&over.ty)?) {
                    let Some(Leaf::Each(list, _)) = self.n.element(&self.method, name) else { return None };
                    let index = self.index_name(name);
                    self.stmts(body)?;
                    let (label, body) = (label.take(), std::mem::take(body));
                    s.kind = self.counting(label, &index, list, body, line);
                    return Some(());
                }
                self.expr(over)?;
                self.stmts(body)
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => self.stmts(body),
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    self.expr(&mut r.init)?;
                    self.expr(&mut r.close)?;
                }
                self.stmts(body)?;
                catches.iter_mut().try_for_each(|c| self.stmts(&mut c.body))?;
                self.stmts(last)
            }
            StmtKind::Construct { args, .. } => args.iter_mut().try_for_each(|e| self.expr(e)),
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => Some(()),
        }
    }

    /// The name of the position of what a loop has come to: always the same for the same name.
    fn index_name(&self, name: &str) -> String {
        let mut index = format!("{name}Index");
        while self.taken.contains(&index) {
            index.push('_');
        }
        index
    }

    /// `for (int i = 0; i < list.size(); i++) body`
    fn counting(
        &mut self,
        label: Option<String>,
        i: &str,
        list: &Expr,
        body: Vec<Stmt>,
        line: u32,
    ) -> StmtKind {
        let int = Type::I32;
        let array = matches!(list.ty, Type::Array(_));
        let list = self.again(list);
        let length = self.new(
            ExprKind::Op(if array { "array.len" } else { "len" }.into(), vec![list]),
            int.clone(),
            line,
        );
        let zero = self.new(ExprKind::Int(0), int.clone(), line);
        let one = self.new(ExprKind::Int(1), int.clone(), line);
        let counter = self.new(ExprKind::Local(i.into()), int.clone(), line);
        let target = self.new(ExprKind::Local(i.into()), int.clone(), line);
        let cond = ExprKind::Binary { op: BinOp::Lt, l: Box::new(counter), r: Box::new(length) };
        let cond = self.new(cond, Type::Bool, line);
        let step = ExprKind::Update {
            target: Box::new(target),
            op: BinOp::Add,
            value: Box::new(one),
            at: int.clone(),
            post: true,
        };
        let step = self.new(step, int.clone(), line);
        let update = vec![Stmt { line, kind: StmtKind::Expr(step) }];
        let start = StmtKind::Let { name: i.into(), ty: int, init: Some(zero) };
        let walk = StmtKind::Loop { label, cond: Some(cond), update, body, after: false };
        StmtKind::Block(vec![Stmt { line, kind: start }, Stmt { line, kind: walk }])
    }

    /// The parts of an expression, which are not positions themselves.
    fn parts(&mut self, e: &mut Expr) -> Option<()> {
        let was = self.inner;
        self.inner |= matches!(e.kind, ExprKind::Lambda { .. });
        // One of the two closures runs at a time.
        let me = std::cell::RefCell::new(&mut *self);
        let fine = std::cell::Cell::new(true);
        children_mut(
            e,
            &mut |e| {
                if fine.get() {
                    fine.set(me.borrow_mut().expr(e).is_some());
                }
            },
            &mut |b| {
                if fine.get() {
                    fine.set(me.borrow_mut().stmts(b).is_some());
                }
            },
        );
        self.inner = was;
        fine.get().then_some(())
    }

    fn expr(&mut self, e: &mut Expr) -> Option<()> {
        match &mut e.kind {
            ExprKind::Local(x) => {
                let x = x.clone();
                let Some(spot) = self.spot(&x) else {
                    if self.whole()
                        && self.n.is_object(&e.ty)
                        && let Some(leaf) = self.n.element(&self.method, &x)
                    {
                        let (list, index) = match leaf {
                            Leaf::At(list, index) => (list, self.again(index)),
                            Leaf::Each(list, _) => {
                                let i = ExprKind::Local(self.index_name(&x));
                                (list, self.new(i, Type::I32, e.line))
                            }
                            _ => unreachable!("an element"),
                        };
                        *e = self.element(e, list, index);
                    }
                    return Some(());
                };
                if self.inner {
                    return None;
                }
                let index = self.new(ExprKind::Local(x), spot_type(spot.null), e.line);
                *e = self.there(e, &spot, index)?;
                Some(())
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r }
                if self.n.is_object(&l.ty) || self.n.is_object(&r.ty) =>
            {
                if self.compared(l, r)? {
                    return Some(());
                }
                self.parts(e)
            }
            ExprKind::Op(name, args) if name == "each.index" && self.whole() => {
                let ExprKind::Local(x) = &args[0].kind else { return None };
                let i = ExprKind::Local(self.index_name(x));
                let i = self.new(i, Type::I32, e.line);
                *e = self.new(ExprKind::Cast(Box::new(i)), Type::Index, e.line);
                Some(())
            }
            ExprKind::Assign { target, .. } if matches!(&target.kind, ExprKind::Local(x) if self.spot(x).is_some()) => {
                None
            }
            ExprKind::Call { .. } => {
                let Some(r) =
                    self.n.target(e).and_then(|k| Some((k.clone(), self.n.results.get(&k)?.clone())))
                else {
                    return self.parts(e);
                };
                let list = self.n.seen_from(e, &r.0, &r.1.list)?;
                let mut call = e.clone();
                self.parts(&mut call)?;
                call.id = self.next;
                self.next += 1;
                call.ty = spot_type(r.1.null);
                *e = self.there(e, &Spot { list, null: r.1.null }, call)?;
                Some(())
            }
            _ => self.parts(e),
        }
    }

    /// What is at the position, in the place of the object `old`.
    fn there(&mut self, old: &Expr, spot: &Spot, index: Expr) -> Option<Expr> {
        let index = if spot.null {
            // The object has to be there wherever the position is not asked about.
            let known = self.n.f.narrowed.contains(&old.id);
            if !known && !self.n.p.needed.contains_key(&old.id) {
                return None;
            }
            self.needed.push((index.id, Some(old.id)));
            self.new(ExprKind::Cast(Box::new(index)), Type::Index, old.line)
        } else {
            index
        };
        Some(self.element(old, &spot.list, index))
    }

    fn element(&mut self, old: &Expr, list: &Expr, index: Expr) -> Expr {
        self.changed = true;
        let list = self.again(list);
        let kind = if matches!(list.ty, Type::Array(_)) {
            ExprKind::Index { array: Box::new(list), index: Box::new(index) }
        } else {
            ExprKind::Op("list.get".into(), vec![list, index])
        };
        Expr { kind, ..old.clone() }
    }

    /// Compares positions in place of the objects there: with one another, or with none.
    fn compared(&mut self, l: &mut Expr, r: &mut Expr) -> Option<bool> {
        let (a, b) = (self.named(l), self.named(r));
        let fits = match (&a, &b) {
            (Some(a), None) => a.null && matches!(r.kind, ExprKind::Null),
            (None, Some(b)) => b.null && matches!(l.kind, ExprKind::Null),
            (Some(a), Some(b)) => crate::generate::same_place(&a.list, &b.list),
            _ => false,
        };
        if fits {
            self.position(l)?;
            self.position(r)?;
        }
        Some(fits)
    }

    /// The list that the local names an element of, if its position is at hand.
    fn named(&self, e: &Expr) -> Option<Spot> {
        let ExprKind::Local(x) = &e.kind else { return None };
        self.spot(x).filter(|_| !self.inner).or_else(|| match self.n.element(&self.method, x)? {
            Leaf::At(list, _) | Leaf::Each(list, _) => Some(Spot { list: list.clone(), null: false }),
            _ => None,
        })
    }

    /// Turns what gives an object of the list into what gives its position.
    fn position(&mut self, e: &mut Expr) -> Option<()> {
        let line = e.line;
        match &mut e.kind {
            ExprKind::Null => {}
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c)?;
                self.position(t)?;
                self.position(other)?;
                let null = [&*t, &*other].iter().any(|e| e.ty != Type::Index);
                e.ty = spot_type(null);
            }
            ExprKind::Cast(inner) => {
                let mut inner = (**inner).clone();
                self.position(&mut inner)?;
                *e = inner;
            }
            ExprKind::Local(x) => {
                let x = x.clone();
                if let Some(spot) = self.spot(&x) {
                    e.ty = spot_type(spot.null);
                    return Some(());
                }
                let index = match self.n.element(&self.method, &x)? {
                    Leaf::At(_, index) => self.again(index),
                    Leaf::Each(..) if self.whole() => {
                        self.new(ExprKind::Local(self.index_name(&x)), Type::I32, line)
                    }
                    Leaf::Each(..) => {
                        let name = self.new(ExprKind::Local(x), e.ty.clone(), line);
                        *e = self.new(ExprKind::Op("each.index".into(), vec![name]), Type::Index, line);
                        return Some(());
                    }
                    _ => return None,
                };
                *e = self.new(ExprKind::Cast(Box::new(index)), Type::Index, line);
            }
            ExprKind::Call { .. } => {
                let k = self.n.target(e)?;
                let null = self.n.results.get(&k)?.null;
                self.parts(e)?;
                e.ty = spot_type(null);
            }
            _ => {
                let (_, index) = at(e)?;
                let mut index = index.clone();
                self.expr(&mut index)?;
                *e = self.new(ExprKind::Cast(Box::new(index)), Type::Index, line);
            }
        }
        Some(())
    }
}

fn element_type(t: &Type) -> Option<Type> {
    match t {
        Type::List(t) | Type::Array(t) | Type::Deque(t) | Type::Set(t) => Some((**t).clone()),
        _ => Some(Type::Void),
    }
}
