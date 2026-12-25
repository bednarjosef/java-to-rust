//! Objects that are found in a map, named by their keys.
//!
//! `let account = accounts.get_mut(id)?` lends the map for as long as the name is used. Where the
//! program works with the rest of the map's owner meanwhile, or with another object of the map, the
//! key says as well which object is meant: `accounts.get_mut(id).unwrap().balance -= amount`.
//!
//! That holds where nothing puts another object under the key, or takes this one away, for as long
//! as the name is used, and where the key itself stays what it is.

use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::still::{AllDeeds, mentions, path, used};
use std::collections::{HashMap, HashSet};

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
                && !matches!(&init.kind, ExprKind::Op(op, _) if op == "map.get")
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
