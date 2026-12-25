//! Objects that are found in a map, named by their keys.
//!
//! `let account = accounts.get_mut(id)?` lends the map for as long as the name is used. Where the
//! program works with the rest of the map's owner meanwhile, or with another object of the map, the
//! key says as well which object is meant: `accounts.get_mut(id).unwrap().balance -= amount`.
//!
//! That holds where nothing puts another object under the key, or takes this one away, for as long
//! as the name is used, and where the key itself stays what it is.

use crate::fill::same;
use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::still::{AllDeeds, holds_elements, mentions, path, used};
use crate::touches::Touches;
use hashbrown::{HashMap, HashSet};

/// A local that holds what is under a key.
struct Found {
    map: Expr,
    key: Expr,
    ty: Type,
}

/// The program with the objects of `classes` that `method` finds in maps named by their keys, if
/// there are some.
pub fn by_key(p: &Closed, f: &Facts, classes: &HashSet<String>, method: &MethodKey) -> Option<Closed> {
    let body = p.methods[method].body.as_deref()?;
    let deeds = AllDeeds::find(p, f);
    let mut found: HashMap<String, Found> = HashMap::new();
    let mut declared: HashMap<&str, usize> = HashMap::new();
    let mut captured = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                walk(
                    body,
                    &mut |x| {
                        if let ExprKind::Local(n) = &x.kind {
                            captured.insert(n.as_str());
                        }
                    },
                    &mut |_| {},
                );
            }
        },
        &mut |s| {
            if let StmtKind::Let { name, .. } | StmtKind::Each { name, .. } = &s.kind {
                *declared.entry(name).or_default() += 1;
            }
        },
    );
    lets(body, &mut |name, ty, init, rest| {
        let object = matches!(ty, Type::Class(c, _) if classes.contains(c));
        if !object || declared.get(name) != Some(&1) || captured.contains(name) || assigns(rest, name) {
            return;
        }
        let ExprKind::Op(op, args) = &init.kind else { return };
        if !matches!(op.as_str(), "map.get" | "map.compute_if_absent") {
            return;
        }
        let (map, key) = (&args[0], &args[1]);
        let rest = used(rest, name);
        let steady = match &key.kind {
            ExprKind::Str(_) | ExprKind::Int(_) | ExprKind::Enum { .. } => true,
            _ => path(key) && deeds.still(p, f, rest, key),
        };
        if steady
            && path(map)
            && deeds.still(p, f, rest, map)
            && mentions(rest, name)
            && kept_there(rest, name)
        {
            found.insert(name.to_string(), Found { map: map.clone(), key: key.clone(), ty: ty.clone() });
        }
    });
    if found.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut w = Writer { next: p.exprs, needed: Vec::new(), names: 0 };
    let mut changed = false;
    let mut names: Vec<&String> = found.keys().collect();
    names.sort();
    let body = out.methods.get_mut(method)?.body.as_mut()?;
    for name in names {
        changed |= w.within(name, &found[name], &found, body);
    }
    out.exprs = w.next;
    out.needed.extend(w.needed);
    changed.then_some(out)
}

/// The program where a loop over a copy of the lists that a map holds, which changes lists of the map
/// meanwhile, goes over their keys: `for (List<Integer> row : new ArrayList<>(rows.values()))`.
pub fn walked(p: &Closed, f: &Facts) -> Option<Closed> {
    let copies = |over: &Expr| {
        let ExprKind::Op(op, args) = &over.kind else { return None };
        let ExprKind::Op(inner, map) = &args.first()?.kind else { return None };
        (op == "list.copy" && inner == "map.values" && path(&map[0])).then(|| map[0].clone())
    };
    let mut loops: Vec<(&MethodKey, &Stmt, Expr)> = Vec::new();
    for (k, m) in &p.methods {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Each { over, ty, .. } = &s.kind
                && holds_elements(ty)
                && let Some(map) = copies(over)
            {
                loops.push((k, s, map));
            }
        });
    }
    if loops.is_empty() {
        return None;
    }
    let deeds = AllDeeds::find(p, f);
    loops.retain(|(_, s, map)| {
        let StmtKind::Each { name, body, .. } = &s.kind else { return false };
        let mut one = None;
        let mut captured = false;
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Local(n) if n == name => one = Some(e),
                ExprKind::Lambda { body, .. } => captured |= mentions(body, name),
                _ => {}
            },
            &mut |_| {},
        );
        one.is_some_and(|e| {
            let t = f.of(e);
            let changes = deeds.grows(p, f, body, e) || deeds.moves(p, f, body, f.root(t.node));
            changes && !captured && !f.null(t) && !assigns(body, name) && deeds.still(p, f, body, map)
        })
    });
    if loops.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut w = Writer { next: p.exprs, needed: Vec::new(), names: 0 };
    let methods: HashSet<&MethodKey> = loops.iter().map(|(k, ..)| *k).collect();
    for k in methods {
        let overs = loops.iter().filter(|(of, ..)| *of == k).filter_map(|(_, s, map)| match &s.kind {
            StmtKind::Each { over, .. } => Some((over.id, map)),
            _ => None,
        });
        let overs: HashMap<ExprId, &Expr> = overs.collect();
        w.over_keys(&overs, out.methods.get_mut(k)?.body.as_mut()?);
    }
    out.exprs = w.next;
    out.needed.extend(w.needed);
    Some(out)
}

/// The program where a loop over the keys of a map that asks for what is under each goes over both:
/// `for (String name : ages.keySet()) .. ages.get(name)` is `for (name, age) in &ages`.
pub fn with_values(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut found: HashMap<ExprId, &Expr> = HashMap::new();
    let mut known: Option<(AllDeeds, Touches)> = None;
    for m in p.methods.values() {
        let mut loops = Vec::new();
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| loops.push(s));
        for s in loops {
            if let StmtKind::Each { name, over, body, .. } = &s.kind
                && let Some((map, copy)) = keys_of(over)
                && path(map)
                && !assigns(body, name)
            {
                let (mut gets, mut all) = (0, 0);
                walk(
                    body,
                    &mut |e| {
                        gets += usize::from(is_under(e, map, name));
                        all += usize::from(same(e, map));
                    },
                    &mut |_| {},
                );
                if gets == 0 {
                    continue;
                }
                let (deeds, touches) = known.get_or_insert_with(|| (AllDeeds::find(p, f), Touches::find(p)));
                let calls = calls_of(body);
                let shared = !matches!(map.kind, ExprKind::Local(_)) && touches.alters(p, &calls);
                let again = (copy || all > gets) && touches.alters(p, body);
                if !shared && !again && deeds.still(p, f, body, map) {
                    found.insert(over.id, map);
                }
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut names = 0;
    for m in out.methods.values_mut() {
        entries(&found, &mut names, m.body.as_deref_mut().unwrap_or_default());
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// The map whose keys the loop goes over, and whether it does so in a list of its own.
fn keys_of(over: &Expr) -> Option<(&Expr, bool)> {
    match &over.kind {
        ExprKind::Op(op, args) if op == "map.keys" => Some((&args[0], false)),
        ExprKind::Op(op, args) if op == "list.copy" => keys_of(&args[0]).map(|(map, _)| (map, true)),
        _ => None,
    }
}

/// The calls of the program's methods, each as a statement.
fn calls_of(body: &[Stmt]) -> Vec<Stmt> {
    let mut out = Vec::new();
    let mut add = |e: &Expr| {
        if matches!(e.kind, ExprKind::Call { .. } | ExprKind::New { .. }) {
            out.push(Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) });
        }
    };
    walk(body, &mut add, &mut |_| {});
    out
}

/// Whether it asks the map for what is under the key in the local.
fn is_under(e: &Expr, map: &Expr, key: &str) -> bool {
    matches!(&e.kind, ExprKind::Op(op, args) if op == "map.get"
        && same(&args[0], map)
        && matches!(&args[1].kind, ExprKind::Local(n) if n == key))
}

/// Writes the loops over the keys of these maps as loops over their entries.
fn entries(found: &HashMap<ExprId, &Expr>, names: &mut usize, body: &mut [Stmt]) {
    for s in body {
        let line = s.line;
        if let StmtKind::Each { name, ty, over, body, .. } = &mut s.kind
            && let Some(map) = found.get(&over.id)
            && let Type::Map(k, v) = &map.ty
        {
            *names += 1;
            let of = Type::Entry(k.clone(), v.clone());
            let entry = format!("entry#e{names}");
            let one = Expr { id: 0, ty: of.clone(), line, kind: ExprKind::Local(entry.clone()) };
            for s in body.iter_mut() {
                rewrite_stmt(s, &mut |e| {
                    if is_under(e, map, name) {
                        e.kind = ExprKind::Op("entry.value".into(), vec![one.clone()]);
                    }
                });
            }
            if mentions(body, name) {
                let key = ExprKind::Op("entry.key".into(), vec![one]);
                let init = Some(Expr { id: 0, ty: (**k).clone(), line, kind: key });
                let kind = StmtKind::Let { name: name.clone(), ty: (**k).clone(), init };
                body.insert(0, Stmt { line, kind });
            }
            over.kind = ExprKind::Op("map.entries".into(), vec![(*map).clone()]);
            over.ty = Type::Set(Box::new(of.clone()));
            (*name, *ty) = (entry, of);
        }
        inner_bodies(s, &mut |body| entries(found, names, body));
        own_bodies(s, &mut |body| entries(found, names, body));
    }
}

/// Each local that is declared with a value, and what comes after it.
fn lets<'a>(body: &'a [Stmt], f: &mut dyn FnMut(&'a str, &'a Type, &'a Expr, &'a [Stmt])) {
    let mut blocks: Vec<&'a [Stmt]> = vec![body];
    while let Some(b) = blocks.pop() {
        for (i, s) in b.iter().enumerate() {
            match &s.kind {
                StmtKind::Let { name, ty, init: Some(init) } => f(name, ty, init, &b[i + 1..]),
                StmtKind::If { t, e, .. } => blocks.extend([&t[..], &e[..]]),
                StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => blocks.push(body),
                StmtKind::Block(body) | StmtKind::Labeled { body, .. } => blocks.push(body),
                StmtKind::Try { body, catches, last, .. } => {
                    blocks.extend([&body[..], &last[..]]);
                    blocks.extend(catches.iter().map(|c| &c.body[..]));
                }
                _ => {}
            }
        }
    }
}

/// Whether the statements only look into the object, change it or lend it: nothing else gets it.
fn kept_there(body: &[Stmt], name: &str) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let mut all = 0;
    let mut fine = 0;
    walk(
        body,
        &mut |e| {
            all += usize::from(is_it(e));
            fine += match &e.kind {
                ExprKind::Field { obj, .. } => usize::from(is_it(obj)),
                ExprKind::Call { recv, args, .. } => {
                    usize::from(recv.as_deref().is_some_and(is_it)) + args.iter().filter(|a| is_it(a)).count()
                }
                ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
                    let none = |e: &Expr| matches!(e.kind, ExprKind::Null);
                    usize::from(is_it(l) && none(r) || is_it(r) && none(l))
                }
                _ => 0,
            };
        },
        &mut |_| {},
    );
    all == fine
}

/// Whether running the statement leaves alone what the map is a part of, so that a loan of the object
/// can last over it.
fn apart(s: &Stmt, name: &str, x: &Found, all: &HashMap<String, Found>) -> bool {
    let mut root = &x.map;
    let mut first = None;
    while let ExprKind::Field { obj, name, .. } = &root.kind {
        first = Some(name);
        root = obj;
    }
    let is_root = |e: &Expr| match (&e.kind, &root.kind) {
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
        (ExprKind::Static { class: a, name: x }, ExprKind::Static { class: b, name: y }) => a == b && x == y,
        _ => false,
    };
    let (mut roots, mut others, mut near) = (0, 0, false);
    walk(
        std::slice::from_ref(s),
        &mut |e| {
            roots += usize::from(is_root(e));
            if let ExprKind::Field { obj, name, .. } = &e.kind {
                others += usize::from(is_root(obj) && first.is_some_and(|f| f != name));
            }
            near |= matches!(&e.kind, ExprKind::Local(n) if n != name && all.contains_key(n));
        },
        &mut |_| {},
    );
    roots == others && !near
}

fn count(s: &Stmt, name: &str) -> usize {
    let mut found = 0;
    walk(
        std::slice::from_ref(s),
        &mut |e| found += usize::from(matches!(&e.kind, ExprKind::Local(n) if n == name)),
        &mut |_| {},
    );
    found
}

fn lists_of(s: &mut Stmt) -> Vec<&mut Vec<Stmt>> {
    match &mut s.kind {
        StmtKind::If { t, e, .. } => vec![t, e],
        StmtKind::Loop { body, .. }
        | StmtKind::Each { body, .. }
        | StmtKind::Block(body)
        | StmtKind::Labeled { body, .. } => vec![body],
        StmtKind::Try { body, catches, last, .. } => {
            let mut out = vec![body, last];
            out.extend(catches.iter_mut().map(|c| &mut c.body));
            out
        }
        _ => Vec::new(),
    }
}

struct Writer {
    next: ExprId,
    needed: Vec<ExprId>,
    /// How many names were given anew.
    names: usize,
}

impl Writer {
    fn again(&mut self, e: &Expr) -> Expr {
        let mut e = e.clone();
        rewrite(&mut e, &mut |e| {
            e.id = self.next;
            self.next += 1;
        });
        e
    }

    fn new(&mut self, kind: ExprKind, ty: Type, line: u32) -> Expr {
        self.next += 1;
        Expr { id: self.next - 1, ty, line, kind }
    }

    /// Writes the loops over the values of these maps as loops over their keys.
    fn over_keys(&mut self, overs: &HashMap<ExprId, &Expr>, body: &mut [Stmt]) {
        for s in body {
            let line = s.line;
            if let StmtKind::Each { name, ty, over, body, .. } = &mut s.kind
                && let Some(map) = overs.get(&over.id)
                && let Type::Map(k, _) = &map.ty
            {
                self.names += 1;
                let key = format!("key#w{}", self.names);
                let key_there = self.new(ExprKind::Local(key.clone()), (**k).clone(), line);
                let found = Found { map: (*map).clone(), key: key_there, ty: ty.clone() };
                let value = StmtKind::Let {
                    name: name.clone(),
                    ty: ty.clone(),
                    init: Some(self.known(&found, line)),
                };
                body.insert(0, Stmt { line, kind: value });
                let there = HashMap::from([(name.clone(), found)]);
                self.within(name, &there[name], &there, body);
                let map = self.again(map);
                let keys = self.new(ExprKind::Op("map.keys".into(), vec![map]), Type::Set(k.clone()), line);
                let copy = ExprKind::Op("list.copy".into(), vec![keys]);
                *over = self.new(copy, Type::List(k.clone()), line);
                (*name, *ty) = (key, (**k).clone());
            }
            for list in lists_of(s) {
                self.over_keys(overs, list);
            }
        }
    }

    /// Looks for the statements where the name is declared; says whether anything has changed.
    fn within(&mut self, name: &str, x: &Found, all: &HashMap<String, Found>, body: &mut Vec<Stmt>) -> bool {
        let here = body.iter().position(|s| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name));
        let Some(at) = here else {
            return body.iter_mut().flat_map(lists_of).any(|list| self.within(name, x, all, list));
        };
        let rest = body.split_off(at + 1);
        // As far as nothing else is wanted of the map, the loan is what it was.
        let near = rest.iter().position(|s| !apart(s, name, x, all)).unwrap_or(rest.len());
        let mut near = rest[..near].to_vec();
        let far = rest[near.len()..].to_vec();
        if !mentions(&far, name) {
            body.extend(rest);
            return false;
        }
        if !mentions(&near, name) {
            let declared = body.pop().expect("the declaration");
            if let StmtKind::Let { init: Some(init), .. } = declared.kind
                && matches!(&init.kind, ExprKind::Op(op, _) if op == "map.compute_if_absent")
            {
                body.push(Stmt { line: declared.line, kind: StmtKind::Expr(init) });
            }
        }
        body.append(&mut near);
        body.extend(self.anew(name, x, all, far));
        true
    }

    /// The statements with the object found by its key; once for some that go together.
    fn anew(&mut self, name: &str, x: &Found, all: &HashMap<String, Found>, body: Vec<Stmt>) -> Vec<Stmt> {
        let mut out = Vec::new();
        let mut rest = std::collections::VecDeque::from(body);
        while let Some(mut s) = rest.pop_front() {
            if count(&s, name) == 0 {
                out.push(s);
                continue;
            }
            let follows = rest.front().is_some_and(|n| count(n, name) > 0 && apart(n, name, x, all));
            if !apart(&s, name, x, all) {
                // `cell.value = formula.evaluate(self)`: the value first, then all there is to set.
                if follows
                    && let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &mut s.kind
                    && let ExprKind::Field { obj, name: field, .. } = &target.kind
                    && matches!(&obj.kind, ExprKind::Local(n) if n == name)
                {
                    self.names += 1;
                    let local = format!("{field}#k{}", self.names);
                    let read = self.new(ExprKind::Local(local.clone()), target.ty.clone(), s.line);
                    let mut value = std::mem::replace(&mut **value, read);
                    self.replace(&mut value, name, x);
                    let kind = StmtKind::Let { name: local, ty: target.ty.clone(), init: Some(value) };
                    out.push(Stmt { line: s.line, kind });
                    rest.push_front(s);
                    continue;
                }
                for list in lists_of(&mut s) {
                    *list = self.anew(name, x, all, std::mem::take(list));
                }
                rewrite_stmt(&mut s, &mut |e| self.replaced(e, name, x));
                out.push(s);
                continue;
            }
            let mut run = vec![s];
            while rest.front().is_some_and(|n| apart(n, name, x, all)) {
                run.extend(rest.pop_front());
            }
            while run.last().is_some_and(|n| count(n, name) == 0) {
                rest.push_front(run.pop().expect("there is a last"));
            }
            if run.iter().map(|s| count(s, name)).sum::<usize>() < 2 {
                run.iter_mut().for_each(|s| rewrite_stmt(s, &mut |e| self.replaced(e, name, x)));
            } else {
                self.names += 1;
                let short = name.split('#').next().unwrap_or(name);
                let local = format!("{short}#k{}", self.names);
                let line = run[0].line;
                let (known, ty) = (self.known(x, line), x.ty.clone());
                let kind = StmtKind::Let { name: local.clone(), ty, init: Some(known) };
                out.push(Stmt { line, kind });
                for s in &mut run {
                    rewrite_stmt(s, &mut |e| {
                        if let ExprKind::Local(n) = &mut e.kind
                            && n == name
                        {
                            *n = local.clone();
                        }
                    });
                }
            }
            out.extend(run);
        }
        out
    }

    /// What is under the key.
    fn known(&mut self, x: &Found, line: u32) -> Expr {
        let args = vec![self.again(&x.map), self.again(&x.key)];
        let known = self.new(ExprKind::Op("map.known".into(), args), x.ty.clone(), line);
        self.needed.push(known.id);
        known
    }

    fn replace(&mut self, e: &mut Expr, name: &str, x: &Found) {
        rewrite(e, &mut |e| self.replaced(e, name, x));
    }

    fn replaced(&mut self, e: &mut Expr, name: &str, x: &Found) {
        // The tests have what they compare written out already.
        if let ExprKind::Binary { op, l, r } = &e.kind
            && matches!(op, BinOp::Eq | BinOp::Ne)
            && let (ExprKind::Op(name, args), ExprKind::Null) | (ExprKind::Null, ExprKind::Op(name, args)) =
                (&l.kind, &r.kind)
            && name == "map.known"
        {
            let has = ExprKind::Op("map.has".into(), args.clone());
            let kind = if *op == BinOp::Ne {
                has
            } else {
                let has = self.new(has, Type::Bool, e.line);
                ExprKind::Unary { op: UnOp::Not, e: Box::new(has) }
            };
            *e = self.new(kind, Type::Bool, e.line);
            return;
        }
        if matches!(&e.kind, ExprKind::Local(n) if n == name) {
            *e = self.known(x, e.line);
        }
    }
}
