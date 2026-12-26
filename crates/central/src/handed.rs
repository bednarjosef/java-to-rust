//! Objects that are given away and used again are named by where they went.
//!
//! `Bank bank = new Bank(accounts); .. accounts[0] ..` uses the list that the bank has by its old
//! name. In Rust the bank owns it, and `bank.accounts[0]` is how to say it. The same goes for what
//! a list was given, an array was made with, or another object keeps. The new way has to lead to
//! the same object for as long as the old name is used: nothing may give the fields on it another
//! value, nor move the elements of a list on it.

use crate::infer::{Facts, infer};
use crate::ir::*;
use crate::plan::{Decisions, Plan, Repair};
use crate::specialize::{Closed, MethodKey, assigns};
use crate::still::{AllDeeds, holds_elements, mentions, path, used};
use hashbrown::HashSet;
use std::cell::RefCell;

/// What there is to know of a program before its names are followed.
pub struct Known<'a> {
    p: &'a Closed,
    f: &'a Facts,
    plan: Plan,
    decisions: Decisions,
    deeds: AllDeeds,
}

impl<'a> Known<'a> {
    /// `pooled`: the families whose objects are in pools, which any number of names can share.
    pub fn new(p: &'a Closed, f: &'a Facts, pooled: &HashSet<String>) -> Known<'a> {
        let repairs = pooled.iter().cloned().map(Repair::Pool).collect();
        let decisions = Decisions { repairs, ..Decisions::default() };
        Known { p, f, plan: Plan::new(p, f, &decisions), decisions, deeds: AllDeeds::find(p, f) }
    }

    /// Gives something that `method` gives away and uses again its new name, if there is any such.
    /// `out`: the program as it is then, where other methods may have new names already.
    pub fn follow(&self, out: &mut Option<Closed>, method: &MethodKey) -> bool {
        let Some(body) = self.p.methods.get(method).and_then(|m| m.body.clone()) else { return false };
        let captured = captured(&body);
        let next = out.as_ref().unwrap_or(self.p).exprs;
        let names = names(&self.p.methods[method].params, &body);
        let into = RefCell::default();
        let mut w = Follower { known: self, p: self.p, next, captured, names, changed: false, into };
        let params = self.p.methods[method].params.iter().map(|x| (x.name.clone(), x.ty.clone())).collect();
        let body = w.block(body, params);
        let (changed, next) = (w.changed, w.next);
        if changed {
            let out = out.get_or_insert_with(|| self.p.clone());
            out.methods.get_mut(method).expect("it is there").body = Some(body);
            out.exprs = next;
        }
        changed
    }
}

/// The program with new names for what `method` gives away and uses again, if there is any.
pub fn followed(p: &Closed, f: &Facts, method: &MethodKey, pooled: &HashSet<String>) -> Option<Closed> {
    let mut done = None;
    Known::new(p, f, pooled).follow(&mut done, method);
    // One name at a time: the next can go by what the last one became.
    while let Some(last) = &done {
        let mut more = None;
        Known::new(last, &infer(last), pooled).follow(&mut more, method);
        if more.is_none() {
            break;
        }
        done = more;
    }
    done
}

/// The locals that function values use, which can run at any time.
fn captured(body: &[Stmt]) -> HashSet<String> {
    let mut out = HashSet::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { body, .. } = &e.kind {
                let mut see = |e: &Expr| {
                    if let ExprKind::Local(n) = &e.kind {
                        out.insert(n.clone());
                    }
                };
                walk(body, &mut see, &mut |_| {});
            }
        },
        &mut |_| {},
    );
    out
}

/// The parameters and the locals.
pub fn names(params: &[Param], body: &[Stmt]) -> HashSet<String> {
    let mut out: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
    let mut see = |s: &Stmt| match &s.kind {
        StmtKind::Let { name, .. } | StmtKind::Each { name, .. } => _ = out.insert(name.clone()),
        StmtKind::Try { catches, .. } => out.extend(catches.iter().map(|c| c.name.clone())),
        _ => {}
    };
    walk(body, &mut |_| {}, &mut see);
    walk(
        body,
        &mut |e| {
            if let ExprKind::Lambda { params, .. } = &e.kind {
                out.extend(params.iter().map(|p| p.name.clone()));
            }
        },
        &mut |_| {},
    );
    out
}

fn is_size_of(e: &Expr, x: &str) -> bool {
    matches!(&e.kind, ExprKind::Op(name, args) if crate::facts::is_length(name)
        && matches!(&args[0].kind, ExprKind::Local(n) if n == x))
}

/// The size of the local, where the statements only ask for that and nothing in them can change it:
/// `lines.add(line); widest = Math.max(widest, line.length());`
fn only_size(body: &[Stmt], x: &str) -> Option<Expr> {
    let mut size = None;
    let (mut all, mut sizes, mut quiet) = (0, 0, true);
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => all += usize::from(n == x),
            _ if is_size_of(e, x) => {
                sizes += 1;
                size = Some(e.clone());
            }
            ExprKind::Op(name, _) => {
                quiet &=
                    crate::facts::is_length(name) || name.starts_with("math.") || name.starts_with("int.");
            }
            ExprKind::Call { .. } | ExprKind::New { .. } | ExprKind::Lambda { .. } => quiet = false,
            _ => {}
        },
        &mut |_| {},
    );
    size.filter(|_| quiet && all == sizes)
}

/// Where something is kept.
#[derive(Clone)]
enum Home {
    /// At a place that has a name.
    At(Expr),
    /// It is the last element of the list just now.
    Last(Expr),
}

struct Follower<'a> {
    known: &'a Known<'a>,
    p: &'a Closed,
    next: ExprId,
    captured: HashSet<String>,
    /// The names that the method has for its locals.
    names: HashSet<String>,
    changed: bool,
    /// The methods that a call is being followed into.
    into: RefCell<Vec<MethodKey>>,
}

impl Follower<'_> {
    /// `own`: the locals that are declared in the block, or belong to it as the parameters do.
    fn block(&mut self, body: Vec<Stmt>, mut own: Vec<(String, Type)>) -> Vec<Stmt> {
        let mut out: Vec<Stmt> = Vec::new();
        let mut rest: Vec<Stmt> = body;
        rest.reverse();
        while let Some(mut s) = rest.pop() {
            // What a statement makes for its call stands before it if that lets it be named.
            let whole = if self.changed { None } else { self.made_first(&s, &rest) }.map(|(first, then)| {
                rest.push(then);
                std::mem::replace(&mut s, first)
            });
            if !self.changed
                && let Some(lets) = self.read_before(&s, &mut rest, &own)
            {
                self.changed = true;
                out.extend(lets);
            }
            if !self.changed && self.by_place(&s, &mut rest) {
                self.changed = true;
                continue;
            }
            if !self.changed
                && let Some(inner) = self.unwrapped(&s, &rest, &own)
            {
                rest.extend(inner.into_iter().rev());
                continue;
            }
            let mut later: Vec<Stmt> = Vec::new();
            let mut homes = Vec::new();
            self.stored(&s, &mut homes);
            for (x, home) in homes {
                if self.changed {
                    break;
                }
                let Some((_, ty)) = own.iter().find(|(n, _)| *n == x) else { continue };
                let after: Vec<Stmt> = rest.iter().rev().cloned().collect();
                let named = used(&after, &x);
                if named.is_empty()
                    || self.captured.contains(&x)
                    || assigns(named, &x)
                    || self.is_value(&x, ty, named)
                {
                    continue;
                }
                let Some((place, position)) = self.place(home, &x, &out, &s, named) else { continue };
                let Some(place) = self.seen_as(&place, ty) else { continue };
                let mut after = after;
                rewrite_stmts(&mut after, &mut |e| {
                    if matches!(&e.kind, ExprKind::Local(n) if *n == x) {
                        let mut new = place.clone();
                        rewrite(&mut new, &mut |e| self.number(e));
                        new.id = e.id;
                        *e = new;
                    }
                });
                self.changed = true;
                rest = after;
                rest.reverse();
                later.extend(position);
            }
            if let Some(whole) = whole
                && !self.changed
            {
                rest.pop();
                s = whole;
            }
            if let StmtKind::Let { name, ty, .. } = &s.kind {
                own.push((name.clone(), ty.clone()));
            }
            out.push(if self.changed { s } else { self.within(s, &own) });
            out.extend(later);
        }
        out
    }

    /// The statements of a block that first makes an object from something that is used after the
    /// block: `try (Printer p = new Printer(out)) { .. } print(out);`. The object has to live as
    /// long as that. `rest`: what follows, the next last.
    fn unwrapped(&mut self, s: &Stmt, rest: &[Stmt], own: &[(String, Type)]) -> Option<Vec<Stmt>> {
        let inner = match &s.kind {
            StmtKind::Block(inner) => inner.clone(),
            StmtKind::Try { resources, body, catches, last } if catches.is_empty() && last.is_empty() => {
                resources.iter().rev().fold(body.clone(), |body, r| r.around(body, s.line).into())
            }
            _ => return None,
        };
        let gives = inner.iter().take_while(|s| matches!(s.kind, StmtKind::Let { .. })).any(|s| {
            let mut homes = Vec::new();
            self.stored(s, &mut homes);
            homes.iter().any(|(x, _)| own.iter().any(|(n, _)| n == x) && mentions(rest, x))
        });
        gives.then_some(inner)
    }

    /// `visit(queries, new Chain(queries));` as `let chain = Chain::new(queries);` and the call, so
    /// that the call finds its queries in the chain. `rest`: what follows, the next last.
    fn made_first(&mut self, s: &Stmt, rest: &[Stmt]) -> Option<(Stmt, Stmt)> {
        let (p, known) = (self.p, self.known);
        let mut then = s.clone();
        let e = match &mut then.kind {
            StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => e,
            StmtKind::Expr(e) => match &mut e.kind {
                ExprKind::Assign { target, value } if path(target) => value,
                _ => e,
            },
            _ => return None,
        };
        let called = self.runs(e)?;
        let ExprKind::Call { recv, args, .. } = &mut e.kind else { return None };
        let makes = |e: &Expr| known.deeds.only_makes(p, known.f, e);
        for j in 0..args.len() {
            if !makes(&args[j]) || j == 0 && recv.as_ref().is_some_and(|r| !makes(r)) {
                return None;
            }
            if !matches!(&args[j].ty, Type::Class(..))
                || !matches!(args[j].kind, ExprKind::New { .. } | ExprKind::Call { .. })
            {
                continue;
            }
            let ty = args[j].ty.clone();
            let place = Expr { id: 0, ty: ty.clone(), line: s.line, kind: ExprKind::Local(String::new()) };
            let mut homes = Vec::new();
            self.parts(&args[j], &place, &mut homes);
            let others = recv
                .iter()
                .map(|r| &**r)
                .chain(args.iter().enumerate().filter(|(i, _)| *i != j).map(|(_, a)| a));
            let others: Vec<Stmt> =
                others.map(|a| Stmt { line: s.line, kind: StmtKind::Expr(a.clone()) }).collect();
            if !homes.iter().any(|(x, _)| mentions(&others, x) || mentions(rest, x)) {
                continue;
            }
            let name = self.free(called.1.params[j].name.clone());
            let named = self.new(ExprKind::Local(name.clone()), ty.clone(), s.line);
            let made = std::mem::replace(&mut args[j], named);
            return Some((Stmt { line: s.line, kind: StmtKind::Let { name, ty, init: Some(made) } }, then));
        }
        None
    }

    /// `List<String> calls = this.calls;`: the container is used where it is, by the way that leads to
    /// it. `rest`: what follows, the next last.
    fn by_place(&mut self, s: &Stmt, rest: &mut Vec<Stmt>) -> bool {
        let StmtKind::Let { name, ty, init: Some(e) } = &s.kind else { return false };
        if !(holds_elements(ty) || *ty == Type::Builder)
            || !matches!(e.kind, ExprKind::Field { .. } | ExprKind::Static { .. })
            || !path(e)
            || self.captured.contains(name)
        {
            return false;
        }
        let after: Vec<Stmt> = rest.iter().rev().cloned().collect();
        let named = used(&after, name);
        if named.is_empty()
            || assigns(named, name)
            || self.is_value(name, ty, named)
            || !self.known.deeds.same(self.p, self.known.f, named, e)
        {
            return false;
        }
        rewrite_stmts(rest, &mut |x| {
            if matches!(&x.kind, ExprKind::Local(n) if n == name) {
                let id = x.id;
                *x = e.clone();
                rewrite(x, &mut |e| self.number(e));
                x.id = id;
            }
        });
        true
    }

    /// `queue.add(task); return task.name;`: what is only read of an object after it was given away
    /// is read before, where nothing changes that meanwhile. `rest`: what follows, the next last.
    fn read_before(&mut self, s: &Stmt, rest: &mut Vec<Stmt>, own: &[(String, Type)]) -> Option<Vec<Stmt>> {
        let (p, f) = (self.p, self.known.f);
        let mut given = Vec::new();
        walk_stmt(
            s,
            &mut |e| {
                let values: &[Expr] = match &e.kind {
                    ExprKind::Op(name, args) if stores(name) => &args[1..],
                    ExprKind::New { args, .. } | ExprKind::Items(args) => args,
                    ExprKind::Assign { value, .. } => std::slice::from_ref(value),
                    _ => return,
                };
                given.extend(values.iter().filter_map(|a| match &a.kind {
                    ExprKind::Local(n) => f.exprs[a.id as usize].map(|t| (n.clone(), t)),
                    _ => None,
                }));
            },
            &mut |_| {},
        );
        for (x, t) in given {
            let Some((_, ty)) = own.iter().find(|(n, _)| *n == x) else { continue };
            let after: Vec<Stmt> = rest.iter().rev().cloned().collect();
            let named = used(&after, &x);
            if named.is_empty() || f.null(t) || self.captured.contains(&x) || self.is_value(&x, ty, named) {
                continue;
            }
            if let Some(size) = only_size(named, &x) {
                let mut local = format!("{x}Length");
                while !self.names.insert(local.clone()) {
                    local.push('1');
                }
                let mut init = size.clone();
                rewrite(&mut init, &mut |e| self.number(e));
                rewrite_stmts(rest, &mut |e| {
                    if is_size_of(e, &x) {
                        e.kind = ExprKind::Local(local.clone());
                    }
                });
                let kind = StmtKind::Let { name: local, ty: size.ty.clone(), init: Some(init) };
                return Some(vec![Stmt { line: s.line, kind }]);
            }
            // Its fields that are read, and how often it is named otherwise.
            let mut read: Vec<Expr> = Vec::new();
            let (mut all, mut fields) = (0, 0);
            walk(
                named,
                &mut |e| match &e.kind {
                    ExprKind::Local(n) => all += usize::from(*n == x),
                    ExprKind::Field { obj, name, .. }
                        if matches!(&obj.kind, ExprKind::Local(n) if *n == x)
                            && (e.ty.is_prim() || e.ty == Type::Str) =>
                    {
                        fields += 1;
                        if !read
                            .iter()
                            .any(|r| matches!(&r.kind, ExprKind::Field { name: n, .. } if n == name))
                        {
                            read.push(e.clone());
                        }
                    }
                    _ => {}
                },
                &mut |_| {},
            );
            let changes = |e: &Expr| {
                let ExprKind::Field { class, name, .. } = &e.kind else { return true };
                let field = (class.clone(), name.clone());
                self.known.deeds.gives(p, f, named, &field)
                    || self.known.deeds.gives(p, f, std::slice::from_ref(s), &field)
            };
            if all != fields || read.len() > 2 || read.iter().any(changes) {
                continue;
            }
            let mut lets = Vec::new();
            for e in read {
                let ExprKind::Field { name, .. } = &e.kind else { unreachable!("a field") };
                let mut local = name.clone();
                if !self.names.insert(local.clone()) {
                    local = format!("{x}{}{}", name[..1].to_uppercase(), &name[1..]);
                }
                let mut init = e.clone();
                rewrite(&mut init, &mut |e| self.number(e));
                rewrite_stmts(rest, &mut |e| {
                    if let ExprKind::Field { obj, name: n, .. } = &e.kind
                        && n == name
                        && matches!(&obj.kind, ExprKind::Local(n) if *n == x)
                    {
                        e.kind = ExprKind::Local(local.clone());
                    }
                });
                let kind = StmtKind::Let { name: local, ty: e.ty.clone(), init: Some(init) };
                lets.push(Stmt { line: s.line, kind });
            }
            return Some(lets);
        }
        None
    }

    /// `name`, or that with a number where the method has it already.
    fn free(&mut self, name: String) -> String {
        let others = (2..).map(|n| format!("{name}{n}"));
        let free = std::iter::once(name.clone()).chain(others).find(|n| !self.names.contains(n));
        let free = free.expect("there is no end of them");
        self.names.insert(free.clone());
        free
    }

    fn number(&mut self, e: &mut Expr) {
        e.id = self.next;
        self.next += 1;
    }

    fn new(&mut self, kind: ExprKind, ty: Type, line: u32) -> Expr {
        self.next += 1;
        Expr { id: self.next - 1, ty, line, kind }
    }

    /// The statement with the blocks in it done. `own`: the locals of the block that it is in.
    fn within(&mut self, mut s: Stmt, own: &[(String, Type)]) -> Stmt {
        if let StmtKind::If { t, e, .. } = &mut s.kind {
            for b in [t, e] {
                // Nothing comes after a block that ends the method: it has all that is left of them.
                let ends =
                    matches!(b.last().map(|s| &s.kind), Some(StmtKind::Return(_) | StmtKind::Throw(_)));
                *b = self.block(std::mem::take(b), if ends { own.to_vec() } else { Vec::new() });
            }
            return s;
        }
        let mut go = |b: &mut Vec<Stmt>| *b = self.block(std::mem::take(b), Vec::new());
        match &mut s.kind {
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => go(body),
            StmtKind::Try { body, catches, last, .. } => {
                go(body);
                catches.iter_mut().for_each(|c| go(&mut c.body));
                go(last);
            }
            _ => {}
        }
        s
    }

    /// Whether the local can be copied instead: nobody can tell the copy.
    fn is_value(&self, x: &str, ty: &Type, body: &[Stmt]) -> bool {
        let mut found = ty.is_prim() || *ty == Type::Str;
        walk(
            body,
            &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if n == x)
                    && let Some(t) = self.known.f.exprs[e.id as usize]
                {
                    found |= self.known.plan.is_value(self.known.f, &self.known.decisions, t, 0);
                }
            },
            &mut |_| {},
        );
        found
    }

    /// The locals that the statement gives away, each with where it is then.
    fn stored(&self, s: &Stmt, out: &mut Vec<(String, Home)>) {
        let line = s.line;
        match &s.kind {
            StmtKind::Let { name, ty, init: Some(e) } if !matches!(e.kind, ExprKind::Local(_)) => {
                let place = Expr { id: 0, ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) };
                self.parts(e, &place, out);
                self.on_the_way(e, out);
            }
            StmtKind::Expr(e) => match &e.kind {
                ExprKind::Assign { target, value } if path(target) => {
                    let local = matches!(target.kind, ExprKind::Local(_));
                    if !local || !matches!(value.kind, ExprKind::Local(_)) {
                        self.parts(value, target, out);
                    }
                }
                ExprKind::Op(name, args) if name == "list.push" && path(&args[0]) => {
                    if let ExprKind::Local(x) = &args[1].kind {
                        out.push((x.clone(), Home::Last(args[0].clone())));
                    }
                }
                ExprKind::Call { .. } => {
                    self.taken(e, out);
                    self.on_the_way(e, out);
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// The locals that are given away while the arguments of the call are worked out:
    /// `start(open(text))`.
    fn on_the_way(&self, e: &Expr, out: &mut Vec<(String, Home)>) {
        let (ExprKind::Call { args, .. } | ExprKind::New { args, .. }) = &e.kind else { return };
        for (j, a) in args.iter().enumerate().filter(|(_, a)| matches!(a.kind, ExprKind::Call { .. })) {
            let mut homes = Vec::new();
            self.taken(a, &mut homes);
            self.on_the_way(a, &mut homes);
            if homes.is_empty() {
                continue;
            }
            let mut then = e.clone();
            if let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut then.kind {
                args[j].kind = ExprKind::Null;
            }
            let then = [Stmt { line: e.line, kind: StmtKind::Expr(then) }];
            let still = |place: &Expr| self.known.deeds.still(self.p, self.known.f, &then, place);
            out.extend(homes.into_iter().filter(|(_, home)| matches!(home, Home::At(at) if still(at))));
        }
    }

    /// The locals that are parts of the value, which is at the place.
    fn parts(&self, e: &Expr, at: &Expr, out: &mut Vec<(String, Home)>) {
        match &e.kind {
            ExprKind::Local(x) => out.push((x.clone(), Home::At(at.clone()))),
            ExprKind::New { ctor, args } => {
                let Type::Class(class, _) = &e.ty else { return };
                for (j, a) in args.iter().enumerate() {
                    let Some((owner, field, ty)) = self.kept(class, ctor, j) else { continue };
                    let Some(object) = self.seen_as(at, &e.ty) else { continue };
                    let kind = ExprKind::Field { obj: Box::new(object), class: owner, name: field };
                    self.parts(a, &Expr { id: 0, ty, line: e.line, kind }, out);
                }
            }
            ExprKind::Call { recv, args, .. } => {
                let Some((key, m)) = self.runs(e) else { return };
                if self.into.borrow().contains(&key) {
                    return;
                }
                let body = m.body.as_deref().unwrap_or_default();
                let mut returns: Vec<&Expr> = Vec::new();
                walk(body, &mut |_| {}, &mut |s| {
                    if let StmtKind::Return(Some(e)) = &s.kind {
                        returns.push(e);
                    }
                });
                self.into.borrow_mut().push(key);
                if let (Some(r), true) =
                    (recv, returns.iter().all(|e| matches!(e.kind, ExprKind::This)) && !returns.is_empty())
                {
                    // A method that gives the object back which it runs on.
                    let mut homes = Vec::new();
                    self.parts(r, at, &mut homes);
                    let same = |home: &Home| {
                        let (Home::At(place) | Home::Last(place)) = home;
                        self.known.deeds.same(self.p, self.known.f, body, place)
                    };
                    out.extend(homes.into_iter().filter(|(_, home)| same(home)));
                } else if let ([made], Some(StmtKind::Return(_))) =
                    (&returns[..], body.last().map(|s| &s.kind))
                {
                    let mut homes = Vec::new();
                    // It may be made first and then get the rest of what it has.
                    let (made, after) = match &made.kind {
                        ExprKind::Local(y) => {
                            let at_let =
                                |s: &Stmt| matches!(&s.kind, StmtKind::Let { name, .. } if name == y);
                            let i = body.iter().position(at_let).filter(|i| !assigns(&body[i + 1..], y));
                            match i.map(|i| (&body[i].kind, &body[i + 1..])) {
                                Some((StmtKind::Let { init: Some(init), .. }, after)) => (Some(init), after),
                                _ => (None, &body[..0]),
                            }
                        }
                        _ => (Some(*made), &body[..0]),
                    };
                    if let Some(made) = made {
                        self.parts(made, at, &mut homes);
                    }
                    homes.retain(|(_, home)| {
                        let (Home::At(place) | Home::Last(place)) = home;
                        self.known.deeds.same(self.p, self.known.f, after, place)
                    });
                    for (x, home) in homes {
                        let given = m.params.iter().position(|q| q.name == x).and_then(|i| args.get(i));
                        if let Some(ExprKind::Local(own)) = given.map(|a| &a.kind)
                            && !assigns(body, &x)
                        {
                            out.push((own.clone(), home));
                        }
                    }
                }
                self.into.borrow_mut().pop();
            }
            ExprKind::Items(items) => {
                let (Type::Array(elem) | Type::List(elem)) = &at.ty else { return };
                for (i, a) in items.iter().enumerate() {
                    let index = Expr { id: 0, ty: Type::I32, line: e.line, kind: ExprKind::Int(i as i64) };
                    self.parts(a, &element(at, index, elem), out);
                }
            }
            _ => {}
        }
    }

    /// The object at the place as one of its own class.
    fn seen_as(&self, at: &Expr, ty: &Type) -> Option<Expr> {
        if at.ty == *ty {
            return Some(at.clone());
        }
        let (Type::Class(wide, _), Type::Class(own, _)) = (&at.ty, ty) else { return None };
        // Where no other class can be there, there is nothing to test.
        let only = self.p.created.iter().filter(|c| self.p.extends(c, wide)).all(|c| c == own);
        only.then(|| Expr {
            id: 0,
            ty: ty.clone(),
            line: at.line,
            kind: ExprKind::Cast(Box::new(at.clone())),
        })
    }

    /// The field that a constructor keeps its parameter in.
    fn kept(&self, class: &str, ctor: &str, j: usize) -> Option<(String, String, Type)> {
        let m = self.p.methods.get(&(class.to_string(), ctor.to_string()))?;
        let name = &m.params.get(j)?.name;
        let body = m.body.as_deref()?;
        if assigns(body, name) {
            return None;
        }
        for (i, s) in body.iter().enumerate() {
            match &s.kind {
                StmtKind::Expr(e) => {
                    if let ExprKind::Assign { target, value } = &e.kind
                        && matches!(&value.kind, ExprKind::Local(n) if n == name)
                        && let ExprKind::Field { obj, class, name } = &target.kind
                        && matches!(obj.kind, ExprKind::This)
                    {
                        let still = self.known.deeds.still(self.p, self.known.f, &body[i + 1..], target);
                        return still.then(|| (class.clone(), name.clone(), target.ty.clone()));
                    }
                }
                StmtKind::Construct { on: Type::Class(up, _), ctor, args } => {
                    let j = args.iter().position(|a| matches!(&a.kind, ExprKind::Local(n) if n == name));
                    if let Some((owner, field, ty)) = j.and_then(|j| self.kept(up, ctor, j)) {
                        let this = Expr {
                            id: 0,
                            ty: Type::Class(class.to_string(), Vec::new()),
                            line: s.line,
                            kind: ExprKind::This,
                        };
                        let kind = ExprKind::Field {
                            obj: Box::new(this),
                            class: owner.clone(),
                            name: field.clone(),
                        };
                        let place = Expr { id: 0, ty: Type::Void, line: s.line, kind };
                        let still = self.known.deeds.still(self.p, self.known.f, &body[i + 1..], &place);
                        return still.then_some((owner, field, ty));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The one method that the call can run.
    fn runs(&self, call: &Expr) -> Option<(MethodKey, &'_ Method)> {
        let ExprKind::Call { class, method, direct, .. } = &call.kind else { return None };
        let owner = if *direct {
            class.clone()
        } else {
            let mut all: Vec<String> = self.p.targets(class, method).into_iter().map(|(_, o)| o).collect();
            all.dedup();
            let [owner] = &all[..] else { return None };
            owner.clone()
        };
        let key = (owner, method.clone());
        let m = self.p.methods.get(&key)?;
        Some((key, m))
    }

    /// The locals that a method keeps which it is called with, by the names that the caller has.
    fn taken(&self, call: &Expr, out: &mut Vec<(String, Home)>) {
        let ExprKind::Call { recv, args, .. } = &call.kind else { return };
        let Some((key, m)) = self.runs(call) else { return };
        // What a method gives itself is told by its other calls.
        if self.into.borrow().contains(&key) {
            return;
        }
        self.into.borrow_mut().push(key);
        let body = m.body.as_deref().unwrap_or_default();
        let outside = |place: &Expr| {
            let mut place = place.clone();
            let mut fine = true;
            rewrite(&mut place, &mut |e| {
                let with = match &e.kind {
                    ExprKind::This => recv.as_deref(),
                    ExprKind::Local(n) => {
                        m.params.iter().position(|p| p.name == *n).and_then(|i| args.get(i))
                    }
                    _ => return,
                };
                fine &= with.is_some_and(path);
                if let Some(with) = with {
                    *e = with.clone();
                }
            });
            fine.then_some(place)
        };
        for (i, s) in body.iter().enumerate() {
            let mut homes = Vec::new();
            self.stored(s, &mut homes);
            for (x, home) in homes {
                let Some(ExprKind::Local(own)) =
                    m.params.iter().position(|p| p.name == x).and_then(|j| args.get(j)).map(|a| &a.kind)
                else {
                    continue;
                };
                let (Home::At(place) | Home::Last(place)) = &home;
                let rest = &body[i + 1..];
                let again = matches!(home, Home::Last(_))
                    && self.known.deeds.grows(self.p, self.known.f, rest, place);
                if assigns(body, &x)
                    || again
                    || body[..i].iter().any(leaves)
                    || !self.known.deeds.still(self.p, self.known.f, rest, place)
                {
                    continue;
                }
                if let Some(place) = outside(place) {
                    let home = if matches!(home, Home::At(_)) { Home::At(place) } else { Home::Last(place) };
                    out.push((own.clone(), home));
                }
            }
        }
        self.into.borrow_mut().pop();
    }

    /// The place to use instead of the name in `named`, and the statement that gives its position a
    /// name if it needs one. `before`: what ran before the statement `s` in its block.
    fn place(
        &mut self,
        home: Home,
        x: &str,
        before: &[Stmt],
        s: &Stmt,
        named: &[Stmt],
    ) -> Option<(Expr, Option<Stmt>)> {
        let list = match home {
            Home::At(place) => {
                let mut fine = !mentions(&[Stmt { line: 0, kind: StmtKind::Expr(place.clone()) }], x);
                // Each step has to lead to the same object.
                walk_expr(&place, &mut |e| fine &= self.leads_on(e, named), &mut |_| {});
                return fine.then_some((place, None));
            }
            Home::Last(list) => list,
        };
        let line = s.line;
        let elem = match &list.ty {
            Type::List(t) | Type::Array(t) => (**t).clone(),
            _ => return None,
        };
        if self.known.f.exprs[list.id as usize].is_none()
            || !self.known.deeds.still(self.p, self.known.f, named, &list)
        {
            return None;
        }
        if let Some(n) = self.length(&list, before) {
            let index = self.new(ExprKind::Int(n), Type::I32, line);
            return Some((element(&list, index, &elem), None));
        }
        let name = self.free(format!("{x}Index"));
        let mut again = list.clone();
        rewrite(&mut again, &mut |e| self.number(e));
        let length = self.new(ExprKind::Op("len".into(), vec![again]), Type::I32, line);
        let one = self.new(ExprKind::Int(1), Type::I32, line);
        let last = ExprKind::Binary { op: BinOp::Sub, l: Box::new(length), r: Box::new(one) };
        let last = self.new(last, Type::I32, line);
        let kind = StmtKind::Let { name: name.clone(), ty: Type::I32, init: Some(last) };
        let index = self.new(ExprKind::Local(name), Type::I32, line);
        Some((element(&list, index, &elem), Some(Stmt { line, kind })))
    }

    /// Whether the step of a way to an object leads on to the same as long as the statements run.
    fn leads_on(&self, e: &Expr, named: &[Stmt]) -> bool {
        match &e.kind {
            ExprKind::Local(n) => !assigns(named, n) && !self.captured.contains(n),
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                !self.known.deeds.gives(self.p, self.known.f, named, &(class.clone(), name.clone()))
            }
            ExprKind::Index { array: list, .. } => self.keeps(list, named),
            ExprKind::Op(name, args) if name == "list.get" => self.keeps(&args[0], named),
            ExprKind::This | ExprKind::Cast(_) | ExprKind::Int(_) => true,
            _ => false,
        }
    }

    /// Whether the list, which was just made, keeps its elements in their places.
    fn keeps(&self, list: &Expr, named: &[Stmt]) -> bool {
        let node = match &list.kind {
            ExprKind::Field { class, name, .. } => {
                self.known.f.fields.get(&(class.clone(), name.clone())).copied()
            }
            ExprKind::Static { class, name } => {
                self.known.f.statics.get(&(class.clone(), name.clone())).copied()
            }
            ExprKind::Local(n) => {
                let mut found = None;
                let mut see = |e: &Expr| {
                    if matches!(&e.kind, ExprKind::Local(x) if x == n) {
                        found = found.or(self.known.f.exprs[e.id as usize]);
                    }
                };
                walk(named, &mut see, &mut |_| {});
                // A list that is not named again is not changed under its name.
                if found.is_none() {
                    return true;
                }
                found
            }
            _ => None,
        };
        node.is_some_and(|t| !self.known.deeds.moves(self.p, self.known.f, named, self.known.f.root(t.node)))
    }

    /// How many elements the list has, if what ran before in the block shows it.
    fn length(&self, list: &Expr, before: &[Stmt]) -> Option<i64> {
        let ExprKind::Local(l) = &list.kind else { return None };
        let start = before.iter().position(|s| matches!(&s.kind, StmtKind::Let { name, .. } if name == l))?;
        let StmtKind::Let { init: Some(init), .. } = &before[start].kind else { return None };
        let mut n = match &init.kind {
            ExprKind::Op(name, args) if name == "list.new" && args.is_empty() => 0,
            _ => return None,
        };
        for s in &before[start + 1..] {
            let one = std::slice::from_ref(s);
            if let StmtKind::Expr(e) = &s.kind
                && let ExprKind::Op(name, args) = &e.kind
                && name == "list.push"
                && matches!(&args[0].kind, ExprKind::Local(n) if n == l)
                && !mentions(&[Stmt { line: 0, kind: StmtKind::Expr(args[1].clone()) }], l)
            {
                n += 1;
            } else if self.known.deeds.grows(self.p, self.known.f, one, list)
                || !self.known.deeds.still(self.p, self.known.f, one, list)
            {
                return None;
            }
        }
        Some(n)
    }
}

/// Whether the operation keeps what it is given in the container that comes first.
fn stores(op: &str) -> bool {
    matches!(
        op,
        "list.push"
            | "list.push_value"
            | "list.push_first"
            | "list.insert"
            | "list.set"
            | "set.add"
            | "map.put"
            | "deque.push_back"
            | "deque.push_front"
            | "deque.offer"
            | "deque.offer_front"
    )
}

/// Whether the statement can end its method.
fn leaves(s: &Stmt) -> bool {
    let mut found = false;
    walk_stmt(s, &mut |_| {}, &mut |s| found |= matches!(s.kind, StmtKind::Return(_)));
    found
}

fn element(list: &Expr, index: Expr, elem: &Type) -> Expr {
    let (list, index) = (Box::new(list.clone()), Box::new(index));
    let line = list.line;
    let kind = if matches!(list.ty, Type::Array(_)) {
        ExprKind::Index { array: list, index }
    } else {
        ExprKind::Op("list.get".into(), vec![*list, *index])
    };
    Expr { id: 0, ty: elem.clone(), line, kind }
}
