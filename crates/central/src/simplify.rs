//! What the types of the closed program already decide: a test whose answer no object can change, a
//! branch that is never taken, a shortcut that only repeats what follows it, code after the end.
//! Then the methods that nothing calls any more go.

use crate::ir::*;
use crate::positions::Positions;
use crate::specialize::{Closed, MethodKey};
use crate::unions::VALUE;
use crate::worded::SAYS;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

pub fn simplify(p: &mut Closed) {
    crate::counts::counts(p);
    crate::walks::walks(p);
    crate::grown::grown(p);
    crate::entries::entries(p);
    let missing = caught(p, "Null");
    let caught = caught(p, "Cast");
    let strict = strict(p);
    let none = HashSet::new();
    let changing = crate::tested::changing(p);
    let itself = finding(p);
    let fixed = crate::subjects::fixed(p);
    let waits = crate::stretches::waits(p);
    let threads = crate::walked::threads(p);
    crate::bodies::rewrite(p, |p, k, body| {
        let m = &p.methods[k];
        let of = Of::method(k, &itself);
        let constructor = m.kind == MethodKind::Ctor;
        crate::laid::returns(body);
        crate::cached::cached(body);
        crate::again::again(&m.params, body);
        crate::early::early(body);
        crate::shifted::shifted(body);
        crate::subjects::subjects(body, &fixed);
        crate::tested::known(body);
        rewrite_stmts(body, &mut |e| expr(p, &strict, of, e));
        chains(if missing { &p.needed } else { &none }, body);
        crate::tested::usual(body);
        crate::tested::ends(body);
        crate::tested::starts(body);
        if !constructor {
            crate::tested::tested(&changing, body);
        }
        crate::laid::laid(p, body);
        stmts(body);
        let mut names = crate::tidy::names(&m.params, body);
        crate::sunk::sink(body, &mut names);
        Casts {
            p,
            changing: &changing,
            known: Vec::new(),
            there: None,
            checks: Vec::new(),
            caught,
            names: &mut names,
        }
        .stmts(body);
        let mut types: HashMap<String, Type> =
            m.params.iter().map(|q| (q.name.clone(), q.ty.clone())).collect();
        one_name(&p.needed, body, &mut types);
        let mut names = crate::tidy::names(&m.params, body);
        crate::apart::apart(constructor, &mut names, body);
        crate::peeked::peeked(body, missing);
        if !threads {
            crate::walked::walked(body);
        }
        if !waits {
            crate::stretches::stretches(body);
        }
        crate::fill::fill(p, constructor, body);
        if constructor {
            crate::apart::fields(&mut names, body);
        }
    });
    let mut statics = std::mem::take(&mut p.statics);
    for init in statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut |e| expr(p, &strict, Of::Other, e));
    }
    p.statics = statics;
    crate::tidy::tidy(p);
    number(p);
    prune(p);
}

/// Gives each expression a number of its own: new ones have none, and a copy has that of the one it
/// was made from, of which other things can be known where that is.
pub fn number(p: &mut Closed) {
    let mut next = p.exprs;
    let mut taken = vec![false; next as usize + 1];
    taken[0] = true;
    let (needed, untested) = (&mut p.needed, &mut p.untested);
    let mut renew = |e: &mut Expr| {
        if !std::mem::replace(&mut taken[e.id as usize], true) {
            return;
        }
        next += 1;
        for marked in [&mut *needed, &mut *untested] {
            if marked.contains(&e.id) {
                marked.insert(next);
            }
        }
        e.id = next;
    };
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut renew);
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|init| rewrite(init, &mut renew));
    p.exprs = next + 1;
}

pub fn make(ty: Type, line: u32, kind: ExprKind) -> Expr {
    Expr { id: 0, ty, line, kind }
}

/// The number of expressions in the statements.
pub fn size(body: &[Stmt]) -> usize {
    let mut n = 0;
    walk(body, &mut |_| n += 1, &mut |_| {});
    n
}

pub fn uses(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

pub fn take(e: &mut Expr) -> Expr {
    let line = e.line;
    std::mem::replace(e, make(Type::Null, line, ExprKind::Null))
}

/// `text.insert(0, "a").append("b").reverse()` on a text that has a name: each change becomes a
/// statement of its own. Chains that only append are one statement: they are one `write!`.
fn chains(needed: &HashSet<ExprId>, body: &mut Vec<Stmt>) {
    let mut out = Vec::with_capacity(body.len());
    for mut s in std::mem::take(body) {
        let mut before = Vec::new();
        match &mut s.kind {
            StmtKind::Let { init: Some(e), .. }
            | StmtKind::Return(Some(e))
            | StmtKind::Throw(e)
            | StmtKind::Yield(e) => first_chain(e, &mut before, false),
            StmtKind::Expr(e) => first_chain(e, &mut before, true),
            StmtKind::If { c, t, e } => {
                first_chain(c, &mut before, false);
                chains(needed, t);
                chains(needed, e);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => chains(needed, body),
            StmtKind::Try { body, catches, last, .. } => {
                chains(needed, body);
                catches.iter_mut().for_each(|c| chains(needed, &mut c.body));
                chains(needed, last);
            }
            _ => {}
        }
        inner_bodies(&mut s, &mut |body| chains(needed, body));
        let chain = !before.is_empty();
        out.extend(before);
        // What is left of a chain that was all of its statement.
        let nothing = |e: &Expr| {
            let mut free = pure(e) && !matches!(e.kind, ExprKind::Assign { .. });
            walk_expr(e, &mut |e| free &= !needed.contains(&e.id), &mut |_| {});
            free
        };
        if !chain || !matches!(&s.kind, StmtKind::Expr(e) if nothing(e)) {
            out.push(s);
        }
    }
    *body = out;
}

/// Takes the changes out of the chain that `e` starts with, if there is one. `whole`: it is all of
/// its statement.
fn first_chain(e: &mut Expr, before: &mut Vec<Stmt>, whole: bool) {
    let changes = |e: &Expr| {
        matches!(&e.kind, ExprKind::Op(name, _) if matches!(name.as_str(),
            "sb.push" | "sb.push_range" | "sb.insert" | "sb.reverse" | "sb.delete" | "sb.delete_at" | "sb.replace"))
    };
    if !changes(e) {
        let mut first = None;
        children_mut(e, &mut |x| first = first.or(Some(std::ptr::from_mut(x))), &mut |_| {});
        if let Some(x) = first {
            // SAFETY: a part of `e`, which nothing else looks at.
            first_chain(unsafe { &mut *x }, before, false);
        }
        return;
    }
    let (mut root, mut links, mut plain) = (&*e, 0, true);
    while changes(root) {
        let ExprKind::Op(name, args) = &root.kind else { return };
        plain &= name == "sb.push";
        links += 1;
        root = &args[0];
    }
    if whole && (plain || links < 2) || !pure(root) || matches!(root.kind, ExprKind::Null | ExprKind::Str(_))
    {
        return;
    }
    let root = root.clone();
    if plain {
        let line = e.line;
        before.push(Stmt { line, kind: StmtKind::Expr(std::mem::replace(e, root)) });
        return;
    }
    let mut steps = Vec::new();
    let mut at = std::mem::replace(e, root.clone());
    while changes(&at) {
        let ExprKind::Op(_, args) = &mut at.kind else { return };
        let inner = std::mem::replace(&mut args[0], root.clone());
        steps.push(Stmt { line: at.line, kind: StmtKind::Expr(at) });
        at = inner;
    }
    before.extend(steps.into_iter().rev());
}

/// A cast that a test before it proves is no more than a name for the object. One that nothing
/// proves becomes the test that Java makes, before the statement it is in.
struct Casts<'a> {
    p: &'a Closed,
    /// The fields that something other than a constructor gives values.
    changing: &'a HashSet<(String, String)>,
    /// The places whose class is known here, and the class: locals, and fields of what is known.
    known: Vec<(String, String)>,
    /// The local that is not missing here, by the test of the expression around.
    there: Option<String>,
    checks: Vec<Stmt>,
    /// Whether something catches the failure of a cast.
    caught: bool,
    /// The locals of the method, with the values that have got a name for a test before their statement.
    names: &'a mut BTreeSet<String>,
}

impl Casts<'_> {
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        let before = self.known.len();
        let mut out = Vec::with_capacity(body.len());
        for mut s in std::mem::take(body) {
            let outer = std::mem::take(&mut self.checks);
            let mut after = Vec::new();
            match &mut s.kind {
                StmtKind::If { c, t, e } => {
                    self.lead(c, None);
                    self.expr(c, true);
                    let (yes, no) = (self.proves(c, true), self.proves(c, false));
                    self.under(yes.clone(), |s| s.stmts(t));
                    self.under(no.clone(), |s| s.stmts(e));
                    if t.last().is_some_and(ends) {
                        after = no;
                    } else if e.last().is_some_and(ends) {
                        after = yes;
                    }
                }
                StmtKind::Loop { cond, update, body, after, .. } => {
                    self.forget(body);
                    self.forget(update);
                    let mut yes = Vec::new();
                    if let Some(c) = cond {
                        self.expr(c, false);
                        if !*after {
                            yes = self.proves(c, true);
                        }
                    }
                    self.under(yes, |s| s.stmts(body));
                    self.stmts(update);
                }
                StmtKind::Each { over, body, .. } => {
                    self.lead(over, None);
                    self.expr(over, true);
                    self.forget(body);
                    self.stmts(body);
                }
                StmtKind::Let { name, init: Some(e), .. } => {
                    self.lead(e, Some(name));
                    self.expr(e, true);
                }
                StmtKind::Let { .. } | StmtKind::Return(None) => {}
                StmtKind::Return(Some(e)) => {
                    self.lead(e, None);
                    self.expr(e, true);
                }
                StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) => {
                    self.lead(e, None);
                    self.expr(e, true);
                }
                StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => self.stmts(b),
                StmtKind::Try { resources, body, catches, last } => {
                    for r in resources {
                        self.expr(&mut r.init, false);
                    }
                    self.stmts(body);
                    catches.iter_mut().for_each(|c| self.stmts(&mut c.body));
                    self.stmts(last);
                }
                StmtKind::Construct { args, .. } => args.iter_mut().for_each(|e| self.expr(e, true)),
                StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
            }
            out.extend(std::mem::replace(&mut self.checks, outer));
            self.forget(std::slice::from_ref(&s));
            self.known.extend(after);
            out.push(s);
        }
        self.known.truncate(before);
        *body = out;
    }

    fn under(&mut self, known: Vec<(String, String)>, f: impl FnOnce(&mut Self)) {
        let before = self.known.len();
        self.known.extend(known);
        f(self);
        self.known.truncate(before);
    }

    fn forget(&mut self, body: &[Stmt]) {
        for k in &mut self.known {
            if crate::specialize::assigns(body, k.0.split('.').next().unwrap_or(&k.0)) {
                k.1.clear();
            }
        }
        walk(body, &mut |e| self.stirred(e), &mut |_| {});
    }

    /// Whether it is known that the object is of the class.
    fn proved(&self, e: &Expr, class: &str) -> bool {
        let is = |place: String| self.known.iter().any(|(k, c)| *k == place && self.p.extends(c, class));
        place(self.p, e).is_some_and(is)
    }

    /// Forgets the fields that working out `e` can give another value, apart from its parts.
    fn stirred(&mut self, e: &Expr) {
        for k in &mut self.known {
            if stirs(self.changing, e, &k.0) {
                k.1.clear();
            }
        }
    }

    /// The classes that `c` being `is` proves, of places that are not missing then.
    fn proves(&self, c: &Expr, is: bool) -> Vec<(String, String)> {
        let p = self.p;
        match &c.kind {
            ExprKind::Is { e, class: Type::Class(c, _) } if is => {
                let e = if let ExprKind::Assign { value, .. } = &e.kind { value } else { e };
                place(p, e).map(|n| (n, c.clone())).into_iter().collect()
            }
            ExprKind::Logic { and, l, r } if *and == is => {
                let mut all = self.proves(l, is);
                walk_expr(r, &mut |e| all.retain(|(n, _)| !stirs(self.changing, e, n)), &mut |_| {});
                all.extend(self.proves(r, is));
                all
            }
            // After `if (o != null && !(o instanceof T)) throw ..`, a cast of `o` cannot fail.
            ExprKind::Logic { and: true, l, r } => {
                let ExprKind::Binary { op: BinOp::Ne, l: of, r: null } = &l.kind else { return Vec::new() };
                let of = place(p, of).filter(|_| matches!(null.kind, ExprKind::Null));
                self.proves(r, false).into_iter().filter(|(n, _)| Some(n) == of.as_ref()).collect()
            }
            ExprKind::Unary { op: UnOp::Not, e } => self.proves(e, !is),
            _ => Vec::new(),
        }
    }

    /// Gives the value of `e` a name before the statement it is in, among the tests there.
    fn name(&mut self, e: &mut Expr, at: usize) -> String {
        let name = self.new_name("value");
        let (id, ty, line) = (e.id, e.ty.clone(), e.line);
        let kind = ExprKind::Local(name.clone());
        let init = std::mem::replace(e, Expr { id, ty: ty.clone(), line, kind });
        let kind = StmtKind::Let { name: name.clone(), ty, init: Some(Expr { id: 0, ..init }) };
        self.checks.insert(at, Stmt { line, kind });
        name
    }

    /// A name that hides none of the others.
    fn new_name(&mut self, base: &str) -> String {
        let taken = |n: &String| self.names.iter().any(|m| m.split('#').next() == Some(n));
        let mut name = base.to_string();
        let mut n = 2;
        while taken(&name) {
            name = format!("{base}{n}");
            n += 1;
        }
        name += "#cast";
        self.names.insert(name.clone());
        name
    }

    /// An object that the statement works out first, and takes for one of another class, gets a
    /// name, so that the test can come before the statement: the one that it is for, if there is one.
    fn lead(&mut self, e: &mut Expr, goal: Option<&str>) {
        let whole: *const Expr = e;
        let mut at = e;
        loop {
            let goal = goal.filter(|_| std::ptr::eq(at, whole));
            at = match &mut at.kind {
                ExprKind::Cast(inner) => {
                    if let (Type::Class(from, _), Type::Class(to, _)) = (&inner.ty, &at.ty)
                        && !matches!(inner.kind, ExprKind::Local(_) | ExprKind::Null)
                        && self.p.classes.get(to).is_some_and(|c| c.source.is_none())
                        && self.p.created.iter().any(|c| self.p.extends(c, from) && !self.p.extends(c, to))
                        && !self.proved(inner, to)
                    {
                        self.lead(inner, None);
                        self.expr(inner, true);
                        let own = goal.map(|n| format!("{n}#cast")).filter(|n| self.names.insert(n.clone()));
                        let name = own.unwrap_or_else(|| {
                            let mut base = self.p.classes[to].short.clone();
                            base[..1].make_ascii_lowercase();
                            self.new_name(&base)
                        });
                        let local = make(inner.ty.clone(), inner.line, ExprKind::Local(name.clone()));
                        let init = std::mem::replace(inner.as_mut(), local);
                        let kind = StmtKind::Let { name, ty: init.ty.clone(), init: Some(init) };
                        self.checks.push(Stmt { line: at.line, kind });
                        return;
                    }
                    inner
                }
                ExprKind::Field { obj, .. } => obj,
                ExprKind::Call { recv: Some(recv), .. } => recv,
                ExprKind::Index { array, .. } => array,
                ExprKind::Binary { l, .. } | ExprKind::Logic { l, .. } => l,
                ExprKind::Cond { c, .. } => c,
                ExprKind::Assign { target, value } if matches!(target.kind, ExprKind::Local(_)) => value,
                ExprKind::Op(_, args) if !args.is_empty() => &mut args[0],
                _ => return,
            };
        }
    }

    /// `first`: what the statement does before the expression can be done before the statement.
    fn expr(&mut self, e: &mut Expr, first: bool) {
        match &mut e.kind {
            ExprKind::Logic { and, l, r } => {
                self.expr(l, first);
                let yes = self.proves(l, *and);
                return self.under(yes, |s| s.expr(r, false));
            }
            ExprKind::Cond { c, t, e } => {
                self.expr(c, first);
                let (yes, no) = (self.proves(c, true), self.proves(c, false));
                self.under(yes, |s| s.expr(t, false));
                let there = match (&c.kind, &t.kind) {
                    (ExprKind::Binary { op: BinOp::Eq, l, r }, ExprKind::Null) if first => {
                        match (&l.kind, &r.kind) {
                            (ExprKind::Local(n), ExprKind::Null) => Some(n.clone()),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let outer = std::mem::replace(&mut self.there, there);
                self.under(no, |s| s.expr(e, false));
                self.there = outer;
                return;
            }
            _ => {}
        }
        let through: Vec<(String, String)> = let_through(e).into_iter().collect();
        let mut parts = Vec::new();
        let mut bodies = Vec::new();
        children_mut(e, &mut |e| parts.push(std::ptr::from_mut(e)), &mut |b| {
            bodies.push(std::ptr::from_mut(b))
        });
        let target = matches!(e.kind, ExprKind::Assign { .. } | ExprKind::Update { .. });
        let mut first = first;
        for (i, x) in parts.iter().enumerate() {
            let before = self.checks.len();
            let known = self.known.len();
            self.known.extend(through.iter().filter(|_| i == 1).cloned());
            // SAFETY: the parts of `e` are apart from one another, and nothing else looks at them.
            self.expr(unsafe { &mut **x }, first);
            if i == 1 && !through.is_empty() {
                self.known.truncate(known);
            }
            if target && i == 0 {
                first &= crate::infer::pure(unsafe { &**x });
            }
            // What tests in a part of `e` come after stays before them.
            let tests = self.checks.len();
            if self.caught && tests > before {
                let mut at = before;
                for (j, y) in parts[..i].iter().enumerate() {
                    // SAFETY: as above.
                    let y = unsafe { &mut **y };
                    if !(target && j == 0) && acts(y) {
                        self.name(y, at);
                        at += 1;
                    }
                }
            }
        }
        // What a function does, it does later.
        if matches!(e.kind, ExprKind::Lambda { .. }) {
            self.stirred(e);
        }
        for b in bodies {
            // SAFETY: as above.
            self.stmts(unsafe { &mut *b });
        }
        self.stirred(e);
        let ExprKind::Cast(inner) = &mut e.kind else { return };
        let (Type::Class(from, _), Type::Class(to, _)) = (&inner.ty, &e.ty) else { return };
        let made: Vec<&String> = self.p.created.iter().filter(|c| self.p.extends(c, from)).collect();
        let sure = made.iter().all(|c| self.p.extends(c, to));
        let local = path(self.p, inner);
        let proved = self.proved(inner, to);
        if !sure && !proved {
            if self.p.untested.contains(&e.id) {
                return;
            }
            // What takes the value out of a member of a union fails there if it is another.
            let of_union = |c: &str| self.p.classes.get(c).is_some_and(|c| c.source.is_some());
            if of_union(to) && self.p.supers(to).all(of_union) && !self.caught {
                return;
            }
            let there =
                self.there.clone().filter(|t| local.as_ref().is_some_and(|n| n.split('.').next() == Some(t)));
            let (true, Some(class)) = (first || there.is_some(), self.p.failures.get("Cast")) else { return };
            if local.is_none() && !self.caught {
                return;
            }
            // One that nothing would tell of is a mistake of the program, which ends it where it asks
            // the object for something that it has not.
            let tells = made.iter().filter(|c| self.p.extends(c, to)).all(|c| adds(self.p, c, to));
            let to = to.clone();
            let n = local.unwrap_or_else(|| self.name(inner, self.checks.len()));
            let there = there.filter(|t| *t != n);
            if self.caught || !tells {
                self.checks.push(self.check(inner, there, &to, class, e.line));
            }
            self.known.push((n, to));
        }
        let ty = e.ty.clone();
        let mut inner =
            std::mem::replace(inner.as_mut(), Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null });
        // A new object is of the class that it is made of.
        if !matches!(inner.kind, ExprKind::New { .. }) {
            inner.ty = ty;
        }
        *e = inner;
    }

    /// The test that Java makes when the object `of` is taken for a `to`. `there`: the local that
    /// `of` is a part of, if that can be missing.
    fn check(&self, of: &Expr, there: Option<String>, to: &str, class: &str, line: u32) -> Stmt {
        let make = |ty: Type, kind| Expr { id: 0, ty, line, kind };
        let it = || {
            let mut it = of.clone();
            crate::ir::rewrite(&mut it, &mut |e| e.id = 0);
            it
        };
        let logic = |l, r| make(Type::Bool, ExprKind::Logic { and: true, l: Box::new(l), r: Box::new(r) });
        let given = |x: Expr| {
            let null = make(Type::Null, ExprKind::Null);
            make(Type::Bool, ExprKind::Binary { op: BinOp::Ne, l: Box::new(x), r: Box::new(null) })
        };
        let is = ExprKind::Is { e: Box::new(it()), class: Type::Class(to.to_string(), Vec::new()) };
        let not = ExprKind::Unary { op: UnOp::Not, e: Box::new(make(Type::Bool, is)) };
        let mut c = logic(given(it()), make(Type::Bool, not));
        if let Some(n) = there {
            c = logic(given(make(of.ty.clone(), ExprKind::Local(n))), c);
        }
        let text = make(Type::Str, ExprKind::Str(crate::failures::OTHER_CLASS.into()));
        let failure = Type::Class(class.to_string(), Vec::new());
        let error = make(failure, ExprKind::New { ctor: "library".into(), args: vec![text] });
        let throw = Stmt { line, kind: StmtKind::Throw(error) };
        Stmt { line, kind: StmtKind::If { c, t: vec![throw], e: Vec::new() } }
    }
}

/// Whether an object of the class has a field that only objects of the class `to` have.
fn adds(p: &Closed, class: &str, to: &str) -> bool {
    p.extends(class, to)
        && (p.classes.get(class).is_some_and(|c| c.fields.iter().any(|f| !f.is_static))
            || p.supers(class).any(|s| adds(p, s, to)))
}

/// The parameter of a function on the elements of a stream, and the class that a filter just before
/// it lets through: `filter(x -> x instanceof Leaf).map(x -> ((Leaf) x).size)`.
fn let_through(e: &Expr) -> Option<(String, String)> {
    let ExprKind::Op(_, args) = &e.kind else { return None };
    let [stream, Expr { kind: ExprKind::Lambda { params, .. }, .. }, ..] = &args[..] else { return None };
    let (name, of) = match &stream.kind {
        ExprKind::Op(name, of) if name == "needed" => match &of[0].kind {
            ExprKind::Op(name, of) => (name, of),
            _ => return None,
        },
        ExprKind::Op(name, of) => (name, of),
        _ => return None,
    };
    let ([_, Expr { kind: ExprKind::Lambda { params: tested, body, .. }, .. }], [param]) =
        (&of[..], &params[..])
    else {
        return None;
    };
    let ([test], [one]) = (&body[..], &tested[..]) else { return None };
    match &test.kind {
        StmtKind::Return(Some(Expr { kind: ExprKind::Is { e, class: Type::Class(class, _) }, .. }))
            if name == "stream.filter" && matches!(&e.kind, ExprKind::Local(x) if *x == one.name) =>
        {
            Some((param.name.clone(), class.clone()))
        }
        _ => None,
    }
}

/// `Inner inner = (Inner) at;`, where a test before it says that it is one, or `Node top = root;`: the
/// object keeps the name that it had, for as long as that is the same object.
fn one_name(needed: &HashSet<ExprId>, body: &mut Vec<Stmt>, types: &mut HashMap<String, Type>) {
    let mut i = 0;
    while i < body.len() {
        let mut inner: Vec<*mut Vec<Stmt>> = Vec::new();
        match &mut body[i].kind {
            StmtKind::Let { name, ty, .. } => _ = types.insert(name.clone(), ty.clone()),
            StmtKind::Each { name, ty, body, .. } => {
                types.insert(name.clone(), ty.clone());
                one_name(needed, body, types);
            }
            StmtKind::If { t, e, .. } => {
                one_name(needed, t, types);
                one_name(needed, e, types);
            }
            StmtKind::Loop { body: b, .. } | StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => {
                one_name(needed, b, types)
            }
            StmtKind::Try { body, catches, last, .. } => {
                one_name(needed, body, types);
                catches.iter_mut().for_each(|c| one_name(needed, &mut c.body, types));
                one_name(needed, last, types);
            }
            _ => {}
        }
        inner_bodies(&mut body[i], &mut |b| inner.push(std::ptr::from_mut(b)));
        for b in inner {
            // SAFETY: each is a body of its own within the statement, and nothing else looks at it.
            one_name(needed, unsafe { &mut *b }, types);
        }
        let known = match &body[i].kind {
            StmtKind::Let { name, init: Some(of @ Expr { kind: ExprKind::Local(object), .. }), .. }
                if !of.ty.is_prim()
                    && !matches!(of.ty, Type::Str | Type::Boxed(_) | Type::Null | Type::Any)
                    && types.contains_key(object)
                    && !needed.contains(&of.id)
                    && !taken_over(&body[i + 1..], object, name)
                    && !crate::specialize::assigns(&body[i + 1..], name)
                    && stays(&body[i + 1..], name, object, &mut false) =>
            {
                Some((name.clone(), of.clone()))
            }
            _ => None,
        };
        let Some((name, of)) = known else {
            i += 1;
            continue;
        };
        body.remove(i);
        for s in &mut body[i..] {
            rewrite_stmt(s, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                    (e.ty, e.kind) = (of.ty.clone(), of.kind.clone());
                }
            });
        }
    }
}

/// Whether another variable takes over the name of `object`, which nothing can name from then on,
/// where `name` is still used.
fn taken_over(body: &[Stmt], object: &str, name: &str) -> bool {
    let takes = |s: &Stmt| matches!(&s.kind, StmtKind::Let { name, .. } if crate::again::before(name) == Some(object));
    let Some(at) = body.iter().position(|s| {
        let mut found = false;
        walk_stmt(s, &mut |_| {}, &mut |s| found |= takes(s));
        found
    }) else {
        return false;
    };
    uses(&body[if takes(&body[at]) { at + 1 } else { at }..], name)
}

/// Whether nothing uses `name` once `object` has got another value. `other`: whether it has one.
fn stays(body: &[Stmt], name: &str, object: &str, other: &mut bool) -> bool {
    if !crate::specialize::assigns(body, object) {
        return !*other || !uses(body, name);
    }
    let mut kept = false;
    let mut look = |e: &Expr| {
        if let ExprKind::Lambda { body, .. } = &e.kind {
            kept |= uses(body, name);
        }
    };
    walk(body, &mut look, &mut |_| {});
    if kept {
        return false;
    }
    let one = |e: &Expr| [Stmt { line: 0, kind: StmtKind::Expr(e.clone()) }];
    for s in body {
        match &s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if matches!(&target.kind, ExprKind::Local(n) if n == object) =>
            {
                let value = one(value);
                if crate::specialize::assigns(&value, object) || *other && uses(&value, name) {
                    return false;
                }
                *other = true;
            }
            StmtKind::If { c, t, e } if !crate::specialize::assigns(&one(c), object) => {
                if *other && uses(&one(c), name) {
                    return false;
                }
                let (mut a, mut b) = (*other, *other);
                if !stays(t, name, object, &mut a) || !stays(e, name, object, &mut b) {
                    return false;
                }
                *other |= a | b;
            }
            _ => {
                let part = std::slice::from_ref(s);
                let changes = crate::specialize::assigns(part, object);
                if (changes || *other) && uses(part, name) {
                    return false;
                }
                *other |= changes;
            }
        }
    }
    true
}

/// Whether the value of the expression can be another later on, or something sees when it is made.
fn acts(e: &Expr) -> bool {
    !matches!(e.kind, ExprKind::Local(_)) && !crate::infer::pure(e)
        || matches!(e.kind, ExprKind::Field { .. })
}

/// Whether something in the program catches the failure of the machine that Core calls `name`.
pub fn caught(p: &Closed, name: &str) -> bool {
    crate::failures::of_machine(p).contains(name)
}

/// The name of a class as the program wrote it: a class without a name has none.
pub fn simple(name: &str) -> &str {
    let name = name.split('<').next().unwrap_or(name);
    let last = name.rsplit('.').next().unwrap_or(name);
    match last.rsplit_once('$') {
        // The compiler numbers the classes that are inside of a method.
        Some((_, own)) if own.starts_with(|c: char| c.is_ascii_digit()) => {
            own.trim_start_matches(|c: char| c.is_ascii_digit())
        }
        _ => last,
    }
}

/// The JVM's name of a class: `$` between a class and one inside of it.
pub fn binary(name: &str) -> String {
    let name = name.split('<').next().unwrap_or(name);
    let mut out = String::new();
    let mut inside = false;
    for part in name.split('.') {
        if !out.is_empty() {
            out.push(if inside { '$' } else { '.' });
        }
        inside |= part.starts_with(char::is_uppercase);
        out.push_str(part);
    }
    out
}

/// The local that `e` is, or whose value of some kind it is, which only a new value of the local
/// changes.
fn path(p: &Closed, e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Local(n) => Some(n.clone()),
        ExprKind::Cast(e) if !e.ty.is_prim() => path(p, e),
        ExprKind::Field { obj, class, name } if name == VALUE && p.classes[class].source.is_some() => {
            path(p, obj).map(|n| format!("{n}.{VALUE}"))
        }
        _ => None,
    }
}

/// The same with the fields of objects, which `stirs` finds the end of.
fn place(p: &Closed, e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::This => Some("this".to_string()),
        ExprKind::Cast(e) if !e.ty.is_prim() => place(p, e),
        ExprKind::Field { obj, name, .. } => place(p, obj).map(|n| format!("{n}.{name}")),
        _ => path(p, e),
    }
}

/// Whether working out `e`, apart from its parts, can give a field in `place` another value.
fn stirs(changing: &HashSet<(String, String)>, e: &Expr, place: &str) -> bool {
    let through = |name: &str| place.split('.').skip(1).any(|n| n == name);
    match &e.kind {
        ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
            matches!(&target.kind, ExprKind::Field { name, .. } if through(name))
        }
        ExprKind::Call { .. } | ExprKind::New { .. } | ExprKind::Lambda { .. } => {
            changing.iter().any(|(_, n)| through(n))
        }
        _ => false,
    }
}

/// Whether every object of type `t` is a `class`: `None` where that depends on the object.
fn is(p: &Closed, t: &Type, class: &Type) -> Option<bool> {
    let known = |n: &str| p.classes.contains_key(n);
    if *t == Type::Null {
        // A parameter that every caller gives `null`.
        return Some(false);
    }
    if class.tests_numbers() {
        let one = bare(t).is_number() || matches!(t, Type::Any | Type::Var(_) | Type::Lib(_));
        return if one { None } else { Some(false) };
    }
    match (t, class) {
        (Type::Class(a, _), Type::Class(b, _)) if known(a) && known(b) => {
            let some = objects(p, a).any(|c| p.extends(c, a) && p.extends(c, b));
            if some { None } else { Some(false) }
        }
        (Type::Class(a, _), _) if known(a) && (solid(class) || matches!(class, Type::Array(_))) => {
            Some(false)
        }
        (_, Type::Class(b, _)) if known(b) && (solid(t) || matches!(t, Type::Array(_))) => Some(false),
        (a, b) if solid(a) && solid(b) && bare(a) != bare(b) => Some(false),
        (Type::Array(_), b) if solid(b) => Some(false),
        (a, Type::Array(_)) if solid(a) => Some(false),
        // A list is no array, and neither is a number or a text.
        (a, b) if holds(a) && (solid(b) || matches!(b, Type::Array(_))) => Some(false),
        (a, b) if holds(b) && (solid(a) || matches!(a, Type::Array(_))) => Some(false),
        // A text, a number or an array is no function.
        (Type::Fn(..), b) if solid(b) || matches!(b, Type::Array(_)) => Some(false),
        (a, Type::Fn(..)) if solid(a) || matches!(a, Type::Array(_)) => Some(false),
        // Arrays of plain values are of one kind.
        (Type::Array(a), Type::Array(b)) if (a.is_prim() || b.is_prim()) && a != b => Some(false),
        _ => None,
    }
}

/// The classes that objects of `class` can be of: also those of the failures that nothing in the
/// program makes itself.
fn objects<'a>(p: &'a Closed, class: &str) -> impl Iterator<Item = &'a String> {
    let raised = p.classes.get(class).is_some_and(|c| c.kind == ClassKind::Exception);
    p.created.iter().chain(p.failures.values().filter(move |_| raised))
}

/// Whether all objects that `t` can have are of the class.
fn every(p: &Closed, t: &Type, class: &Type) -> bool {
    match (t, class) {
        (a, b) if b.tests_numbers() => bare(a).is_number(),
        (Type::Class(a, _), Type::Class(b, _)) => {
            p.classes.contains_key(a) && objects(p, a).filter(|c| p.extends(c, a)).all(|c| p.extends(c, b))
        }
        (Type::Array(a), Type::Array(b)) => a.is_prim() && a == b,
        (a, b) => solid(a) && solid(b),
    }
}

fn bare(t: &Type) -> &Type {
    match t {
        Type::Boxed(t) => t,
        t => t,
    }
}

fn holds(t: &Type) -> bool {
    matches!(t, Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..))
}

/// A type that has values of its own kind only.
fn solid(t: &Type) -> bool {
    matches!(t, Type::Str | Type::Boxed(_) | Type::Builder) || t.is_prim()
}

pub fn pure(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_)
        | ExprKind::This
        | ExprKind::Null
        | ExprKind::Str(_)
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Char(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Unary { op: UnOp::Not, e } => pure(e),
        ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => pure(l) && pure(r),
        ExprKind::Field { obj, .. } => pure(obj),
        ExprKind::Assign { target, value } => matches!(target.kind, ExprKind::Local(_)) && pure(value),
        ExprKind::Cast(e) => pure(e),
        _ => false,
    }
}

/// How many bits a whole number of the type has.
fn bits(ty: &Type) -> Option<u32> {
    match ty {
        Type::I8 => Some(8),
        Type::I16 => Some(16),
        Type::I32 => Some(32),
        Type::I64 => Some(64),
        _ => None,
    }
}

/// The only class of objects that `t` can have.
fn only<'a>(p: &'a Closed, t: &Type) -> Option<&'a String> {
    let Type::Class(n, _) = t else { return None };
    let mut made = p.created.iter().filter(|c| p.extends(c, n));
    let one = made.next()?;
    made.next().is_none().then_some(one)
}

/// Whether `e` asks what class an object is of.
fn classed(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, args) if name == "class_of" && pure(&args[0]))
}

/// The class that `getClass()` gives for the object of the method, if it can only be one.
fn of_this(p: &Closed, e: &Expr) -> Option<Type> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let this = name == "class_of" && matches!(args[0].kind, ExprKind::This);
    let class = only(p, &args.first().filter(|_| this)?.ty)?;
    Some(Type::Class(class.clone(), Vec::new()))
}

/// What the method is whose code an expression is in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Of {
    Other,
    Equals,
    /// An `equals` that need not ask whether it is given its own object.
    EqualsItself,
}

impl Of {
    fn method(k: &MethodKey, itself: &HashSet<MethodKey>) -> Of {
        match k.1 == "equals/1" {
            true if itself.contains(k) => Of::EqualsItself,
            true => Of::Equals,
            false => Of::Other,
        }
    }
}

/// Each `equals` that need not ask whether it is given its own object.
fn finding(p: &Closed) -> HashSet<MethodKey> {
    let equals = p.methods.keys().filter(|k| k.1 == "equals/1");
    equals.filter(|k| crate::selfsame::finds_itself(p, k, 0)).cloned().collect()
}

/// The classes whose `equals` finds nothing equal that is not of their own.
fn strict(p: &Closed) -> BTreeSet<String> {
    let other = |e: &mut Expr| {
        if matches!(e.ty, Type::Class(..)) {
            e.ty = Type::Str;
        }
    };
    unequal(p, &other)
}

/// The classes whose `equals` says that nothing is equal to `null`.
pub fn refusing_null(p: &Closed) -> BTreeSet<String> {
    unequal(p, &|e: &mut Expr| (e.kind, e.ty) = (ExprKind::Null, Type::Null))
}

/// The classes whose `equals` is false for the parameter that `turned` makes of theirs.
fn unequal(p: &Closed, turned: &dyn Fn(&mut Expr)) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (k, m) in p.methods.iter().filter(|(k, m)| k.1 == "equals/1" && m.params.len() == 1) {
        let Some(mut body) = m.body.clone() else { continue };
        let param = &m.params[0].name;
        rewrite_stmts(&mut body, &mut |e| {
            if matches!(&e.kind, ExprKind::Local(n) if n == param) {
                turned(e);
            }
            expr(p, &BTreeSet::new(), Of::EqualsItself, e);
        });
        stmts(&mut body);
        let no = |e: &Expr| matches!(e.kind, ExprKind::Bool(false));
        if matches!(&body[..], [Stmt { kind: StmtKind::Return(Some(e)), .. }] if no(e)) {
            out.insert(k.0.clone());
        }
    }
    out
}

/// Whether the value is one that cannot be missing.
pub fn there(k: &ExprKind) -> bool {
    matches!(
        k,
        ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. }
            | ExprKind::This
            | ExprKind::Lambda { .. }
    )
}

/// `x == null ? a : f(x)`: the way where there is one goes first. And of what is needed of a value that
/// can be missing, the value is what has to be there.
pub fn there_first(p: &mut Closed) {
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            let used = match &mut e.kind {
                ExprKind::Op(name, args) if name == "non_null" || name.starts_with("num.to_") => {
                    args.first_mut()
                }
                ExprKind::Field { obj, .. } => Some(&mut **obj),
                ExprKind::Call { recv: Some(recv), .. } => Some(&mut **recv),
                _ => None,
            };
            if let Some(used) = used
                && let ExprKind::Op(map, of) = &mut used.kind
                && map == "null.map"
                && let Some(inside) = once(of)
            {
                *used = inside;
            }
            if let ExprKind::Cond { c, t, e: other } = &mut e.kind
                && let ExprKind::Binary { op: op @ BinOp::Eq, l, r } = &mut c.kind
                && matches!(r.kind, ExprKind::Null)
                && names(other, l)
                && !names(t, l)
            {
                *op = BinOp::Ne;
                std::mem::swap(t, other);
            }
        });
    }
}

/// Whether `e` reads the place.
fn names(e: &Expr, place: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= crate::generate::same_place(x, place), &mut |_| {});
    found
}

/// Whether the function only tells whether what it is given is there.
fn tests_there(f: &Expr) -> bool {
    let ExprKind::Lambda { params, body, .. } = &f.kind else { return false };
    let [Stmt { kind: StmtKind::Return(Some(test)), .. }] = &body[..] else { return false };
    let of = match &test.kind {
        ExprKind::Op(name, args) if name == "non_null_test" => &args[0],
        ExprKind::Binary { op: BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => &**l,
        _ => return false,
    };
    matches!(&of.kind, ExprKind::Local(n) if *n == params[0].name)
}

/// The `b` of `a - a / b * b`, where `r` is what is taken away.
fn rest_of<'a>(a: &Expr, r: &'a Expr) -> Option<&'a Expr> {
    let ExprKind::Binary { op: BinOp::Mul, l: times, r: by } = &r.kind else { return None };
    let of = |quotient: &Expr, by: &Expr| {
        matches!(&quotient.kind, ExprKind::Binary { op: BinOp::Div, l, r }
            if crate::fill::same(l, a) && crate::fill::same(r, by) && quotient.ty == a.ty)
    };
    if of(times, by) {
        Some(by)
    } else if of(by, times) {
        Some(times)
    } else {
        None
    }
}

pub fn expr(p: &Closed, strict: &BTreeSet<String>, within: Of, e: &mut Expr) {
    if let ExprKind::Logic { and, l, r } = &mut e.kind
        && !matches!(l.kind, ExprKind::Bool(_))
    {
        // `x == null || x != null && f(x)`: the second test asks what the first has said.
        asked_again(r, l, *and);
    }
    let kind = match &mut e.kind {
        ExprKind::Is { e: of, .. } if matches!(of.kind, ExprKind::Null) => Some(ExprKind::Bool(false)),
        ExprKind::Is { e: of, class } if pure(of) => match is(p, &of.ty, class) {
            // Every object that can be there is one.
            // `equals` is also given what is not of its class.
            None if within == Of::Other && every(p, &of.ty, class) => {
                let null = make(Type::Null, e.line, ExprKind::Null);
                Some(ExprKind::Binary { op: BinOp::Ne, l: Box::new(take(of)), r: Box::new(null) })
            }
            known => known.map(ExprKind::Bool),
        },
        // `mark.charValue()`: the conversion that Java makes where it is not said.
        ExprKind::Op(name, args)
            if name == "same_value" && e.ty != args[0].ty && *bare(&e.ty) == *bare(&args[0].ty) =>
        {
            Some(ExprKind::Cast(Box::new(args.remove(0))))
        }
        // `ratio.byteValue()` goes through `int`, as `(byte) ratio` does.
        ExprKind::Op(name, args)
            if matches!(name.as_str(), "num.to_i8" | "num.to_i16") && bare(&args[0].ty).is_prim() =>
        {
            let held = bare(&args[0].ty).clone();
            let mut of = args.remove(0);
            while let ExprKind::Cast(boxed) = &mut of.kind
                && boxed.ty == held
            {
                of = take(boxed);
            }
            Some(match of.kind {
                ExprKind::Int(n) if name == "num.to_i8" => ExprKind::Int((n as i8).into()),
                ExprKind::Int(n) => ExprKind::Int((n as i16).into()),
                _ if held == of.ty => ExprKind::Cast(Box::new(of)),
                _ => ExprKind::Cast(Box::new(make(held, e.line, ExprKind::Cast(Box::new(of))))),
            })
        }
        // Half of a character outside of the first 65,536 is only ever a number.
        ExprKind::Cast(of)
            if matches!(e.ty, Type::I32 | Type::I64)
                && matches!(of.kind, ExprKind::Char(c) if char::from_u32(c).is_none()) =>
        {
            let ExprKind::Char(c) = of.kind else { unreachable!("it was one") };
            Some(ExprKind::Int(c.into()))
        }
        // `(String) null` only says which method is called.
        ExprKind::Cast(of) if matches!(of.kind, ExprKind::Null) && !e.ty.is_prim() => {
            e.ty = Type::Null;
            Some(ExprKind::Null)
        }
        // `double tenth = 0.1f;` is not a tenth, but the `float` next to it.
        ExprKind::Cast(of) if of.ty == Type::F32 && e.ty == Type::F64 => match &of.kind {
            ExprKind::Float(n) => {
                let near = n.parse::<f32>().ok().filter(|n| n.is_finite());
                near.map(|n| ExprKind::Float(format!("{:?}", f64::from(n))))
            }
            _ => None,
        },
        // `filter(x -> x != null)` lets those through that are there.
        ExprKind::Op(name, args) if name == "stream.filter" && tests_there(&args[1]) => {
            args.truncate(1);
            Some(ExprKind::Op("stream.there".into(), std::mem::take(args)))
        }
        // The list of a set that has one thing.
        ExprKind::Op(name, args)
            if name == "list.copy"
                && matches!(&args[0].kind, ExprKind::Op(of, things) if of == "set.of" && things.len() == 1) =>
        {
            let ExprKind::Op(_, things) = &mut args[0].kind else { unreachable!("checked") };
            Some(ExprKind::Op("list.of".into(), std::mem::take(things)))
        }
        // `things.iterator().next()`, where the things are there already.
        ExprKind::Op(name, args) if name == "opt.need" && first_of(&args[0]).is_some() => {
            let things = first_of(&args[0]).expect("checked").clone();
            let op = if matches!(things.ty, Type::Set(_)) { "set.first" } else { "list.first" };
            Some(ExprKind::Op(op.into(), vec![things]))
        }
        // `new int[] {x, y}[0]`
        ExprKind::Index { array, index }
            if let (ExprKind::Items(items), ExprKind::Int(at)) = (&array.kind, &index.kind)
                && *at >= 0
                && (*at as usize) < items.len()
                && items.iter().enumerate().all(|(i, x)| i == *at as usize || crate::infer::pure(x)) =>
        {
            let ExprKind::Int(at) = index.kind else { unreachable!("it was one") };
            let ExprKind::Items(items) = &mut array.kind else { unreachable!("it was one") };
            Some(items.swap_remove(at as usize).kind)
        }
        // All of a text from a place on, and all of it.
        ExprKind::Op(name, args)
            if name == "str.sub"
                && pure(&args[0])
                && matches!(&args[2].kind, ExprKind::Op(len, of) if len == "str.len" && crate::fill::same(&of[0], &args[0])) =>
        {
            args.truncate(2);
            Some(ExprKind::Op("str.sub_from".into(), std::mem::take(args)))
        }
        ExprKind::Op(name, args)
            if name == "str.sub_from" && matches!(args[1].kind, ExprKind::Int(0)) && args[0].ty == e.ty =>
        {
            Some(take(&mut args[0]).kind)
        }
        // `text.indexOf(part, 0)`
        ExprKind::Op(name, args)
            if name == "str.index_of_from" && matches!(args[2].kind, ExprKind::Int(..=0)) =>
        {
            args.truncate(2);
            Some(ExprKind::Op("str.index_of".into(), std::mem::take(args)))
        }
        ExprKind::Op(name, _) if name == "sys.newline" => Some(ExprKind::Str("\n".into())),
        ExprKind::Op(name, args) if name == "sys.property" && matches!(args[0].kind, ExprKind::Str(_)) => {
            let ExprKind::Str(asked) = &args[0].kind else { unreachable!("checked") };
            match asked.as_str() {
                "line.separator" => Some(ExprKind::Str("\n".into())),
                "file.separator" => Some(ExprKind::Str("/".into())),
                "path.separator" => Some(ExprKind::Str(":".into())),
                "user.dir" | "user.home" | "java.io.tmpdir" | "os.name" => {
                    Some(ExprKind::Op("sys.known".into(), std::mem::take(args)))
                }
                "user.name" | "file.encoding" | "native.encoding" | "os.arch" => None,
                // What only an option of the JVM sets.
                _ => Some(ExprKind::Null),
            }
        }
        ExprKind::Op(name, args) if name == "str.len" && matches!(args[0].kind, ExprKind::Str(_)) => {
            let ExprKind::Str(text) = &args[0].kind else { unreachable!("checked") };
            Some(ExprKind::Int(text.chars().count() as i64))
        }
        ExprKind::Op(name, args) if name == "digest.size" && matches!(args[0].kind, ExprKind::Str(_)) => {
            let ExprKind::Str(text) = &args[0].kind else { unreachable!("checked") };
            Some(ExprKind::Int(crate::digests::named(text).map_or(0, |d| d.size)))
        }
        ExprKind::Op(name, args) if name == "str.is_empty" && matches!(args[0].kind, ExprKind::Str(_)) => {
            let ExprKind::Str(text) = &args[0].kind else { unreachable!("checked") };
            Some(ExprKind::Bool(text.is_empty()))
        }
        // `a - a / b * b` is what is left of the division.
        ExprKind::Binary { op: BinOp::Sub, l, r } if e.ty.is_int() && rest_of(l, r).is_some() => {
            let by = rest_of(l, r).expect("asked for").clone();
            Some(ExprKind::Binary { op: BinOp::Rem, l: Box::new(take(l)), r: Box::new(by) })
        }
        // The size of an array that is written out.
        ExprKind::Op(name, args)
            if matches!(name.as_str(), "len" | "array.len")
                && matches!(&args[0].kind, ExprKind::Items(items) if items.iter().all(pure)) =>
        {
            let ExprKind::Items(items) = &args[0].kind else { unreachable!("checked") };
            Some(ExprKind::Int(items.len() as i64))
        }
        // `Objects.hashCode(null)`, and `Objects.equals(null, null)`.
        ExprKind::Op(name, args)
            if name == "hash" && matches!(&args[..], [Expr { kind: ExprKind::Null, .. }]) =>
        {
            Some(ExprKind::Int(0))
        }
        ExprKind::Op(name, args)
            if name == "equals"
                && matches!(
                    &args[..],
                    [Expr { kind: ExprKind::Null, .. }, Expr { kind: ExprKind::Null, .. }]
                ) =>
        {
            Some(ExprKind::Bool(true))
        }
        ExprKind::Op(name, args)
            if name == "equals"
                && let [Expr { kind: ExprKind::Str(a), .. }, Expr { kind: ExprKind::Str(b), .. }] =
                    &args[..] =>
        {
            Some(ExprKind::Bool(a == b))
        }
        // `Objects.equals(x, null)`
        ExprKind::Op(name, args)
            if name == "equals"
                && matches!(&args[..], [a, b] if matches!(b.kind, ExprKind::Null) && !p.needed.contains(&a.id)) =>
        {
            let (r, l) = (args.pop().map(Box::new), args.pop().map(Box::new));
            l.zip(r).map(|(l, r)| ExprKind::Binary { op: BinOp::Eq, l, r })
        }
        // The text of a new array without elements, and how many it has.
        ExprKind::Op(name, args)
            if matches!(name.as_str(), "text" | "array.text" | "array.len" | "len")
                && args.len() == 1
                && empty(&args[0]) =>
        {
            Some(match (name.as_str(), &args[0].ty) {
                ("array.len" | "len", _) => ExprKind::Int(0),
                (_, Type::Array(of)) if **of == Type::Char => ExprKind::Str(String::new()),
                _ => ExprKind::Str("[]".into()),
            })
        }
        // What a new container has.
        ExprKind::Op(name, args)
            if matches!(name.as_str(), "len" | "is_empty") && args.len() == 1 && has_nothing(&args[0]) =>
        {
            Some(if name == "len" { ExprKind::Int(0) } else { ExprKind::Bool(true) })
        }
        // The smaller one of the same two.
        ExprKind::Op(name, args)
            if matches!(name.as_str(), "math.min" | "math.max")
                && matches!(&args[..], [a, b] if a.ty == b.ty && pure(a) && crate::fill::same(a, b)) =>
        {
            Some(take(&mut args[0]).kind)
        }
        // Values of different kinds are never equal.
        ExprKind::Op(name, args)
            if name == "equals"
                && matches!(&args[..], [a, b] if a.ty != Type::Null && pure(a) && pure(b) && is(p, &a.ty, &b.ty) == Some(false)) =>
        {
            Some(ExprKind::Bool(false))
        }
        ExprKind::Call { recv: Some(of), method, args, .. }
            if method == "equals/1"
                && (pure(of)
                    || matches!(&of.kind, ExprKind::Index { array, index } if pure(array) && pure(index)))
                && args[0].ty != Type::Null
                && pure(&args[0])
                && matches!(&of.ty, Type::Class(c, _) if p.created.iter().filter(|x| p.extends(x, c)).all(|x| {
                    p.implementation(x, method).is_none_or(|o| strict.contains(&o))
                }))
                && is(p, &of.ty, &args[0].ty) == Some(false) =>
        {
            let no = ExprKind::Bool(false);
            if pure(of) {
                Some(no)
            } else {
                // The element has to be there all the same.
                let null = Box::new(make(Type::Null, e.line, ExprKind::Null));
                let there = ExprKind::Binary { op: BinOp::Ne, l: Box::new(take(of)), r: null };
                let l = Box::new(make(Type::Bool, e.line, there));
                Some(ExprKind::Logic { and: true, l, r: Box::new(make(Type::Bool, e.line, no)) })
            }
        }
        // No class of these has an `equals` of its own: the objects are values, or only themselves.
        ExprKind::Call { class, recv: Some(of), method, args, direct: false, .. }
            if method == "equals/1"
                && p.made(class).next().is_some()
                && p.made(class).all(|c| p.implementation(c, method).is_none()) =>
        {
            Some(ExprKind::Op("equals".into(), vec![take(of), take(&mut args[0])]))
        }
        // `getClass() != other.getClass()`: `equals` is also given what is of another class.
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r }
            if within != Of::Other
                && (of_this(p, l).is_some() && classed(r) || of_this(p, r).is_some() && classed(l)) =>
        {
            let (class, of) = match of_this(p, l) {
                Some(class) => (class, r),
                None => (of_this(p, r).expect("checked"), l),
            };
            let ExprKind::Op(_, args) = &mut of.kind else { unreachable!("checked") };
            let is = ExprKind::Is { e: Box::new(args.remove(0)), class };
            Some(match op {
                BinOp::Eq => is,
                _ => ExprKind::Unary { op: UnOp::Not, e: Box::new(make(Type::Bool, e.line, is)) },
            })
        }
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r }
            if matches!((&l.kind, &r.kind), (ExprKind::Local(a), ExprKind::Local(b)) if a == b)
                && !l.ty.is_float() =>
        {
            Some(ExprKind::Bool(*op == BinOp::Eq))
        }
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => {
            // Nothing but null has the type of a class that no object is made of.
            let never = |x: &Expr| {
                matches!(&x.ty, Type::Class(c, _) if p.classes.get(c).is_some_and(|c| c.kind != ClassKind::Exception)
                    && !p.has_objects(c))
                    && pure(x)
            };
            let same = match (&l.kind, &r.kind) {
                (ExprKind::Null, ExprKind::Null) => Some(true),
                (ExprKind::Null, k) | (k, ExprKind::Null) if there(k) => Some(false),
                (ExprKind::Int(a), ExprKind::Int(b)) => Some(a == b),
                (ExprKind::Enum { class: a, name: x }, ExprKind::Enum { class: b, name: y }) => {
                    Some(a == b && x == y)
                }
                (ExprKind::Null, _) if never(r) => Some(true),
                (_, ExprKind::Null) if never(l) => Some(true),
                // `if (this == other) return true;`, before a comparison that finds the same.
                (ExprKind::This, ExprKind::Local(_)) | (ExprKind::Local(_), ExprKind::This)
                    if within == Of::EqualsItself =>
                {
                    Some(false)
                }
                (ExprKind::Op(a, x), ExprKind::Op(b, y))
                    if a == "class_of" && b == "class_of" && pure(&x[0]) && pure(&y[0]) =>
                {
                    match (only(p, &x[0].ty), only(p, &y[0].ty)) {
                        (Some(a), Some(b)) => Some(a == b),
                        _ if is(p, &x[0].ty, &y[0].ty) == Some(false) => Some(false),
                        _ => None,
                    }
                }
                _ if !matches!(l.ty, Type::F32 | Type::F64)
                    && pure(l)
                    && pure(r)
                    && crate::fill::same(l, r) =>
                {
                    Some(true)
                }
                _ => None,
            };
            same.map(|s| ExprKind::Bool(s == (*op == BinOp::Eq)))
        }
        ExprKind::Op(name, args)
            if let [Expr { kind: ExprKind::Int(a), .. }, Expr { kind: ExprKind::Int(b), .. }] = &args[..]
                && matches!(name.as_str(), "math.floor_div" | "math.floor_mod" | "math.ceil_div")
                && let (Some(quotient), Some(left)) = (a.checked_div(*b), a.checked_rem(*b)) =>
        {
            // The remainder has the sign of what is divided.
            let below = left != 0 && (left < 0) != (*b < 0);
            let n = match name.as_str() {
                "math.floor_div" => quotient - i64::from(below),
                "math.floor_mod" => left + if below { *b } else { 0 },
                _ => quotient + i64::from(left != 0 && !below),
            };
            bits(&e.ty).filter(|b| n == n << (64 - b) >> (64 - b)).map(|_| ExprKind::Int(n))
        }
        ExprKind::Binary { op, l, r } => match (&l.kind, &r.kind, &*op) {
            (ExprKind::Int(a), ExprKind::Int(b), BinOp::Lt) => Some(ExprKind::Bool(a < b)),
            (ExprKind::Int(a), ExprKind::Int(b), BinOp::Le) => Some(ExprKind::Bool(a <= b)),
            (ExprKind::Int(a), ExprKind::Int(b), BinOp::Gt) => Some(ExprKind::Bool(a > b)),
            (ExprKind::Int(a), ExprKind::Int(b), BinOp::Ge) => Some(ExprKind::Bool(a >= b)),
            // A product or a shift, like `60 * 60`, says more than what it comes to.
            (ExprKind::Int(a), ExprKind::Int(b), op) if l.ty == e.ty && r.ty == e.ty => {
                let n = match op {
                    BinOp::Add => a.checked_add(*b),
                    BinOp::Sub => a.checked_sub(*b),
                    BinOp::Div => a.checked_div(*b),
                    BinOp::Rem => a.checked_rem(*b),
                    _ => None,
                };
                let fits = |n: &i64| bits(&e.ty).is_some_and(|b| *n == n << (64 - b) >> (64 - b));
                n.filter(fits).map(ExprKind::Int)
            }
            (_, _, BinOp::Le | BinOp::Ge)
                if l.ty.is_int() && crate::infer::pure(l) && crate::fill::same(l, r) =>
            {
                Some(ExprKind::Bool(true))
            }
            (_, _, BinOp::Lt | BinOp::Gt)
                if l.ty.is_int() && crate::infer::pure(l) && crate::fill::same(l, r) =>
            {
                Some(ExprKind::Bool(false))
            }
            // `all & x`, where `all` is a constant.
            (ExprKind::Bool(on), other, BinOp::And | BinOp::Or)
            | (other, ExprKind::Bool(on), BinOp::And | BinOp::Or)
                if *on == (*op == BinOp::And) =>
            {
                Some(other.clone())
            }
            (ExprKind::Int(0), other, BinOp::And) | (other, ExprKind::Int(0), BinOp::And)
                if e.ty.is_int() && !matches!(other, ExprKind::Call { .. }) && pure(l) && pure(r) =>
            {
                Some(ExprKind::Int(0))
            }
            // `1 + (n - 1)`
            (ExprKind::Int(_), ExprKind::Binary { op: BinOp::Add | BinOp::Sub, l: x, r: n }, BinOp::Add)
                if e.ty.is_int()
                    && l.ty == e.ty
                    && r.ty == e.ty
                    && x.ty == e.ty
                    && matches!(n.kind, ExprKind::Int(_)) =>
            {
                Some(ExprKind::Binary { op: BinOp::Add, l: std::mem::replace(r, l.clone()), r: l.clone() })
            }
            // What changes nothing, where a constant took the place of a parameter.
            (_, ExprKind::Int(0), BinOp::Add | BinOp::Sub)
            | (_, ExprKind::Int(1), BinOp::Mul | BinOp::Div)
                if e.ty.is_int() && l.ty == e.ty =>
            {
                Some(take(l).kind)
            }
            (ExprKind::Int(0), _, BinOp::Add) | (ExprKind::Int(1), _, BinOp::Mul)
                if e.ty.is_int() && r.ty == e.ty =>
            {
                Some(take(r).kind)
            }
            // `start + count - start`
            (ExprKind::Binary { op: BinOp::Add, l: x, r: y }, _, BinOp::Sub)
                if e.ty.is_int()
                    && [&l.ty, &r.ty, &x.ty, &y.ty].iter().all(|t| **t == e.ty)
                    && (pure(x) && crate::fill::same(x, r) || pure(y) && crate::fill::same(y, r)) =>
            {
                Some(if crate::fill::same(x, r) { y.kind.clone() } else { x.kind.clone() })
            }
            // `i + 1 + 1`
            (
                ExprKind::Binary { op: first @ (BinOp::Add | BinOp::Sub), l: x, r: a },
                ExprKind::Int(b),
                op,
            ) if matches!(op, BinOp::Add | BinOp::Sub) && x.ty == e.ty && l.ty == e.ty => {
                let signed = |op: BinOp, n: i64| if op == BinOp::Add { n } else { -n };
                let small = |n: i64| (-1 << 16..1 << 16).contains(&n);
                match a.kind {
                    ExprKind::Int(a) if small(a) && small(*b) => {
                        let sum = signed(*first, a) + signed(*op, *b);
                        let by = make(e.ty.clone(), e.line, ExprKind::Int(sum.abs()));
                        let op = if sum < 0 { BinOp::Sub } else { BinOp::Add };
                        Some(match sum {
                            0 => x.kind.clone(),
                            _ => ExprKind::Binary { op, l: x.clone(), r: Box::new(by) },
                        })
                    }
                    _ => None,
                }
            }
            _ => None,
        },
        ExprKind::Unary { op: UnOp::Not, e } => match e.kind {
            ExprKind::Bool(b) => Some(ExprKind::Bool(!b)),
            _ => None,
        },
        ExprKind::Unary { op: UnOp::Neg, e: of } => match (&of.kind, bits(&e.ty)) {
            (ExprKind::Int(n), Some(bits)) if of.ty == e.ty && *n != i64::MIN >> (64 - bits) => {
                Some(ExprKind::Int(-n))
            }
            _ => None,
        },
        ExprKind::Op(name, args) if name == "char.of_code" && e.ty == Type::Char => match &mut args[0].kind {
            ExprKind::Cast(c) if c.ty == Type::Char => Some(take(c).kind),
            _ => None,
        },
        // The character of the number of a character.
        ExprKind::Cast(of)
            if e.ty == Type::Char
                && of.ty == Type::I32
                && matches!(&of.kind, ExprKind::Cast(c) if c.ty == Type::Char) =>
        {
            let ExprKind::Cast(c) = &mut of.kind else { unreachable!("checked") };
            Some(take(c).kind)
        }
        // The number of a character that was only made of a number, and may be none by itself.
        ExprKind::Cast(of)
            if e.ty == Type::I32
                && of.ty == Type::Char
                && matches!(&of.kind, ExprKind::Cast(n) if n.ty == Type::I32) =>
        {
            let ExprKind::Cast(n) = &mut of.kind else { unreachable!("checked") };
            let (id, line) = (of.id, of.line);
            let n = Box::new(take(n));
            let low = Expr { id, ty: Type::I32, line, kind: ExprKind::Int(0xffff) };
            Some(match n.kind {
                ExprKind::Int(n) => ExprKind::Int(n & 0xffff),
                _ => ExprKind::Binary { op: BinOp::And, l: n, r: Box::new(low) },
            })
        }
        ExprKind::Cast(of) => match (&mut of.kind, bits(&e.ty)) {
            (ExprKind::Int(n), Some(bits)) if of.ty.is_int() => {
                Some(ExprKind::Int(*n << (64 - bits) >> (64 - bits)))
            }
            // The number of a character, as a character.
            (ExprKind::Cast(c), None)
                if matches!((&e.ty, &of.ty, &c.ty), (Type::Char, Type::I32 | Type::I64, Type::Char)) =>
            {
                Some(take(c).kind)
            }
            _ => None,
        },
        ExprKind::Logic { l, r, .. } if pure(l) && crate::cached::same_test(l, r) => Some(take(l).kind),
        ExprKind::Logic { and, l, r } => match (&l.kind, &r.kind) {
            (ExprKind::Bool(b), _) if b == and => Some(std::mem::replace(&mut r.kind, ExprKind::Null)),
            (ExprKind::Bool(b), _) => Some(ExprKind::Bool(*b)),
            (_, ExprKind::Bool(b)) if b != and && (pure(l) || crate::infer::pure(l)) => {
                Some(ExprKind::Bool(*b))
            }
            (_, ExprKind::Bool(b)) if b == and => Some(std::mem::replace(&mut l.kind, ExprKind::Null)),
            _ => None,
        },
        ExprKind::Cond { c, t, e: other } => match c.kind {
            ExprKind::Bool(yes) => {
                let one = take(if yes { t } else { other });
                // What makes an object says by its type which one.
                if matches!((&one.ty, &e.ty), (Type::Class(..), Type::Class(..))) {
                    e.ty = one.ty;
                }
                Some(one.kind)
            }
            // `x == null ? null : x`
            ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), ref l, ref r }
                if matches!(r.kind, ExprKind::Null) && pure(l) =>
            {
                let (none, some) = if op == BinOp::Eq { (t, other) } else { (other, t) };
                let whole =
                    matches!(none.kind, ExprKind::Null) && some.ty == e.ty && crate::tidy::alike(l, some);
                whole.then(|| take(some).kind)
            }
            _ => None,
        },
        ExprKind::Op(name, args)
            if matches!(
                name.as_str(),
                "text" | "sb.push" | "out.print" | "out.println" | "err.print" | "err.println"
            ) =>
        {
            args.iter_mut().for_each(as_texts);
            None
        }
        ExprKind::Concat(parts) if parts.iter().any(|x| x.ty == Type::Any) => {
            parts.iter_mut().for_each(as_texts);
            None
        }
        // `"" + c`
        ExprKind::Concat(parts) if parts.len() == 2 => {
            let empty = |e: &Expr| matches!(&e.kind, ExprKind::Str(s) if s.is_empty());
            let at = parts.iter().position(empty).map(|i| 1 - i).filter(|i| parts[*i].ty == Type::Char);
            at.map(|i| ExprKind::Op("text".into(), vec![take(&mut parts[i])]))
        }
        ExprKind::Lambda { body, .. } => {
            stmts(body);
            None
        }
        ExprKind::Match { subject, arms } => {
            // One of them is what a method is always given: `match Rounding::Up { .. }`.
            if let Some(i) = arms.iter().position(|a| fits(subject, a) != Some(false))
                && fits(subject, &arms[i]) == Some(true)
            {
                *arms = vec![Arm { pats: vec![Pat::Default], ..arms.swap_remove(i) }];
            }
            let on = &subject.ty;
            arms.retain(|a| {
                let never = |x: &Pat| matches!(x, Pat::Type { class, .. } | Pat::Record { class, .. } if is(p, on, class) == Some(false));
                a.pats.is_empty() || !a.pats.iter().all(never)
            });
            let nothing =
                arms.iter().position(|a| a.guard.is_none() && a.pats.iter().any(|x| matches!(x, Pat::Null)));
            if let Some(i) = nothing.filter(|_| *on == Type::Null) {
                *arms = vec![Arm { pats: vec![Pat::Default], ..arms.swap_remove(i) }];
            }
            arms.iter_mut().for_each(|a| stmts(&mut a.body));
            if let Some(i) = the_arm(subject, arms) {
                let only = arms.swap_remove(i);
                *arms = vec![Arm { pats: vec![Pat::Default], ..only }];
            }
            match &mut arms[..] {
                [Arm { pats, guard: None, body }] if matches!(pats[..], [Pat::Default]) && pure(subject) => {
                    match &mut body[..] {
                        [Stmt { kind: StmtKind::Yield(value), .. }] if value.ty == e.ty => {
                            Some(take(value).kind)
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(kind) = kind {
        e.kind = kind;
    }
}

/// The arm for the value, where that is written out.
fn the_arm(subject: &Expr, arms: &[Arm]) -> Option<usize> {
    let is = |x: &Expr| match (&subject.kind, &x.kind) {
        (ExprKind::Enum { name: a, .. }, ExprKind::Enum { name: b, .. })
        | (ExprKind::Str(a), ExprKind::Str(b)) => Some(a == b),
        (ExprKind::Int(a), ExprKind::Int(b)) => Some(a == b),
        (ExprKind::Char(a), ExprKind::Char(b)) => Some(a == b),
        _ => None,
    };
    let mut rest = None;
    for (i, arm) in arms.iter().enumerate() {
        if arm.guard.is_some() {
            return None;
        }
        for pat in &arm.pats {
            match pat {
                Pat::Default => rest = Some(i),
                Pat::Null => {}
                Pat::Const(x) if is(x)? => return Some(i),
                Pat::Const(_) => {}
                _ => return None,
            }
        }
    }
    rest.filter(|_| {
        matches!(
            subject.kind,
            ExprKind::Enum { .. } | ExprKind::Str(_) | ExprKind::Int(_) | ExprKind::Char(_)
        )
    })
}

/// Whether the arm is the one for the constant; `None` where that shows only when the program runs.
fn fits(constant: &Expr, arm: &Arm) -> Option<bool> {
    let ExprKind::Enum { class, name } = &constant.kind else { return None };
    let is = |x: &Pat| match x {
        Pat::Default => Some(true),
        Pat::Null => Some(false),
        Pat::Const(Expr { kind: ExprKind::Enum { class: c, name: n }, .. }) => Some(c == class && n == name),
        _ => None,
    };
    let all: Option<Vec<bool>> = arm.pats.iter().map(is).collect();
    match all?.contains(&true) {
        true => arm.guard.is_none().then_some(true),
        false => Some(false),
    }
}

/// Makes a choice between two kinds of values, of which only the text is wanted, one between their
/// texts: `sb.append(n > 1 ? n : "")`.
fn as_texts(e: &mut Expr) {
    let whole = |e: &Expr| {
        let mut e = e;
        while let ExprKind::Cast(inner) = &e.kind
            && matches!(e.ty, Type::Any | Type::Boxed(_))
        {
            e = inner;
        }
        (e.ty.is_prim() || matches!(e.kind, ExprKind::Str(_))).then(|| e.clone())
    };
    let (Type::Any, ExprKind::Cond { t, e: other, .. }) = (&e.ty, &mut e.kind) else { return };
    let (Some(a), Some(b)) = (whole(t), whole(other)) else { return };
    for (place, value) in [(t, a), (other, b)] {
        **place = match value.ty {
            Type::Str => value,
            _ => make(Type::Str, value.line, ExprKind::Op("text".into(), vec![value])),
        };
    }
    e.ty = Type::Str;
}

/// The collection that `e` is the first of, if it is one that something has.
fn first_of(e: &Expr) -> Option<&Expr> {
    fn of<'a>(e: &'a Expr, op: &str) -> Option<&'a Expr> {
        match &e.kind {
            ExprKind::Op(name, args) if name == op => args.first(),
            _ => None,
        }
    }
    let things = of(of(e, "stream.first")?, "stream")?;
    let whole = matches!(things.ty, Type::List(_) | Type::Set(_)) && !matches!(things.kind, ExprKind::Op(..));
    whole.then_some(things)
}

/// Takes the test away that `e` asks first, if it is `test`, which has given `holds` right before;
/// says whether it was.
fn asked_again(e: &mut Expr, test: &Expr, holds: bool) -> bool {
    use crate::cached::same_test;
    let said = |e: &Expr| match &e.kind {
        ExprKind::Bool(b) => Some(*b),
        _ => None,
    };
    if same_test(e, test) || same_test(e, &crate::tidy::opposite(test)) {
        e.kind = ExprKind::Bool(same_test(e, test) == holds);
        return true;
    }
    match &mut e.kind {
        ExprKind::Unary { op: UnOp::Not, e: inner } => {
            let again = asked_again(inner, test, holds);
            if let Some(b) = said(inner).filter(|_| again) {
                e.kind = ExprKind::Bool(!b);
            }
            again
        }
        ExprKind::Logic { and, l, r } => {
            let again = asked_again(l, test, holds);
            match said(l).filter(|_| again) {
                Some(b) if b == *and => *e = take(r),
                Some(b) => e.kind = ExprKind::Bool(b),
                None => {}
            }
            again
        }
        _ => false,
    }
}

/// The program without the tests that ask whether a position is below zero: one that is a `usize`
/// never is.
pub fn decided(p: &Closed, positions: &Positions) -> Option<Closed> {
    let sized: HashSet<ExprId> = positions.sized.iter().copied().collect();
    // What ends a loop counts one step further than the positions that its body sees.
    let mut ends: HashSet<ExprId> = HashSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref()?, &mut |_| {}, &mut |s| {
            if let StmtKind::Loop { cond: Some(c), .. } = &s.kind {
                walk_expr(c, &mut |e| _ = ends.insert(e.id), &mut |_| {});
            }
        });
    }
    let answer = |k: &MethodKey, e: &Expr| {
        if ends.contains(&e.id) {
            return None;
        }
        let ExprKind::Binary { op, l, r } = &e.kind else { return None };
        let position = |x: &Expr| match &x.kind {
            _ if !x.ty.is_int() => false,
            ExprKind::Local(n) => positions.size(k, n),
            _ => pure(x) && sized.contains(&x.id),
        };
        let (op, n) = match (&l.kind, &r.kind) {
            (_, ExprKind::Int(n)) if position(l) => (*op, *n),
            (ExprKind::Int(n), _) if position(r) => (op.turned()?, *n),
            _ => return None,
        };
        match op {
            BinOp::Lt if n <= 0 => Some(ExprKind::Bool(false)),
            BinOp::Le | BinOp::Eq if n < 0 => Some(ExprKind::Bool(false)),
            BinOp::Ge if n <= 0 => Some(ExprKind::Bool(true)),
            BinOp::Gt | BinOp::Ne if n < 0 => Some(ExprKind::Bool(true)),
            BinOp::Le if n == 0 => {
                let (of, zero) = if matches!(r.kind, ExprKind::Int(_)) { (l, r) } else { (r, l) };
                Some(ExprKind::Binary { op: BinOp::Eq, l: of.clone(), r: zero.clone() })
            }
            _ => None,
        }
    };
    let mut some = Vec::new();
    for (k, m) in &p.methods {
        let mut found = false;
        walk(m.body.as_deref()?, &mut |e| found |= answer(k, e).is_some(), &mut |_| {});
        if found {
            some.push(k);
        }
    }
    if some.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let strict = strict(p);
    let itself = finding(p);
    for k in some {
        let body = out.methods.get_mut(k)?.body.as_mut()?;
        rewrite_stmts(body, &mut |e| {
            if let Some(known) = answer(k, e) {
                e.kind = known;
            }
            expr(p, &strict, Of::method(k, &itself), e);
        });
        stmts(body);
    }
    prune(&mut out);
    Some(out)
}

/// The local that is tested for `null`.
fn lacks(c: &Expr) -> Option<&str> {
    match &c.kind {
        ExprKind::Binary { op: BinOp::Eq, l, r } => match (&l.kind, &r.kind) {
            (ExprKind::Local(n), ExprKind::Null) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

/// `new int[0]`
fn empty(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::NewArray(sizes) if matches!(sizes[0].kind, ExprKind::Int(0)) && sizes.iter().all(crate::infer::pure))
}

/// Whether the expression makes a container with nothing in it, and does nothing else.
fn has_nothing(e: &Expr) -> bool {
    let ExprKind::Op(op, args) = &e.kind else { return false };
    let size = |a: &Expr| a.ty.is_int() && pure(a);
    if args.is_empty() && matches!(op.as_str(), "set.of" | "map.of") {
        return true;
    }
    crate::dissolve::made_empty(op)
        && op != "sb.new"
        && (args.is_empty() || op != "list.of" && args.iter().all(size))
}

/// What is known to be null where the test has said so is written as that: `if (x == null) return x;`.
/// `whole`: the condition that the test is a part of, which can give the local a value after that.
fn missing(whole: &Expr, test: &Expr, is: bool, body: &mut Vec<Stmt>) {
    match &test.kind {
        ExprKind::Logic { and, l, r } if *and == is => {
            missing(whole, l, is, body);
            missing(whole, r, is, body);
        }
        ExprKind::Binary { op, l, r }
            if *op == if is { BinOp::Eq } else { BinOp::Ne } && matches!(r.kind, ExprKind::Null) =>
        {
            let ExprKind::Local(name) = &l.kind else { return };
            let given = |e: &Expr| {
                let mut given = false;
                let mut see = |e: &Expr| {
                    given |= matches!(&e.kind, ExprKind::Assign { target, .. }
                        if matches!(&target.kind, ExprKind::Local(n) if n == name));
                };
                walk_expr(e, &mut see, &mut |_| {});
                given
            };
            if !crate::specialize::assigns(body, name) && !given(whole) {
                rewrite_stmts(body, &mut |e| {
                    if matches!(&e.kind, ExprKind::Local(n) if n == name) {
                        (e.kind, e.ty) = (ExprKind::Null, Type::Null);
                    }
                });
            }
        }
        _ => {}
    }
}

/// Takes the branches whose condition is known, and drops what follows an end.
pub fn stmts(body: &mut Vec<Stmt>) {
    let mut out: Vec<Stmt> = Vec::with_capacity(body.len());
    let mut left = std::mem::take(body).into_iter();
    while let Some(mut s) = left.next() {
        match &mut s.kind {
            StmtKind::Each { over, .. } if empty(over) => continue,
            // It has that value already.
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if crate::fill::same(target, value) && crate::infer::pure(target) =>
            {
                continue;
            }
            StmtKind::If { c, t, e } => {
                missing(c, c, true, t);
                missing(c, c, false, e);
                stmts(t);
                stmts(e);
                if let ExprKind::Bool(b) = c.kind {
                    out.append(if b { t } else { e });
                    if out.last().is_some_and(ends) {
                        break;
                    }
                    continue;
                }
                // `if (x == null) { x = f(); if (x == null) return; }`: what is after it has the value.
                if e.is_empty()
                    && let Some(Stmt { kind: StmtKind::If { c: again, t: gone, e: other }, .. }) = t.last()
                    && let (Some(a), Some(b)) = (lacks(c), lacks(again))
                    && a == b
                    && other.is_empty()
                    && leaves(gone)
                {
                    let again = t.pop();
                    if !t.is_empty() {
                        out.push(s);
                    }
                    out.extend(again);
                    continue;
                }
                // `if (x) { return; } else { a(); } b();`: no `else` is needed.
                if left.len() > 0 && !e.is_empty() && leaves(t) && !leaves(e) {
                    let e = std::mem::take(e);
                    out.push(s);
                    out.extend(e);
                    continue;
                }
                // `if (!all.isEmpty()) for (X x : all) ..`: over nothing, a loop does nothing.
                if e.is_empty()
                    && let [Stmt { kind: StmtKind::Each { over, .. }, .. }] = &t[..]
                    && let Some(of) = has_some(c)
                    && crate::fill::same(of, walked(over))
                {
                    out.append(t);
                    continue;
                }
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                if let (Some(Expr { kind: ExprKind::Bool(false), .. }), false) = (&cond, *after) {
                    continue;
                }
                stmts(update);
                stmts(body);
            }
            StmtKind::Each { over, body, .. } => {
                stmts(body);
                // What the loop did is gone.
                let container =
                    matches!(over.ty, Type::Array(_) | Type::List(_) | Type::Set(_) | Type::Deque(_));
                if container && body.is_empty() && pure(over) {
                    continue;
                }
            }
            StmtKind::Block(body) | StmtKind::Labeled { body, .. } => stmts(body),
            StmtKind::Try { body, catches, last, .. } => {
                stmts(body);
                catches.iter_mut().for_each(|c| stmts(&mut c.body));
                stmts(last);
            }
            StmtKind::Expr(Expr { kind: ExprKind::Bool(_), .. }) => continue,
            // `all.addAll(new ArrayList<>());`: nothing comes to it.
            StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. })
                if matches!(name.as_str(), "add_all" | "list.push_all" | "map.put_all")
                    && matches!(&args[..], [to, all] if pure(to) && has_nothing(all)) =>
            {
                continue;
            }
            // A choice that is made: what one arm does is what happens.
            StmtKind::Expr(Expr { kind: ExprKind::Match { subject, arms }, .. })
                if matches!(&arms[..], [Arm { pats, guard: None, .. }] if matches!(pats[..], [Pat::Default]))
                    && pure(subject) =>
            {
                out.append(&mut arms[0].body);
                if out.last().is_some_and(ends) {
                    break;
                }
                continue;
            }
            _ => {}
        }
        let end = ends(&s);
        out.push(s);
        if end {
            break;
        }
    }
    // A local that nothing gives a value or reads: what used it is gone.
    let unused: Vec<String> = out
        .iter()
        .filter_map(|s| match &s.kind {
            StmtKind::Let { name, init: None, .. } => Some(name.clone()),
            _ => None,
        })
        .filter(|n| {
            let mut found = false;
            walk(&out, &mut |e| found |= matches!(&e.kind, ExprKind::Local(x) if x == n), &mut |_| {});
            !found
        })
        .collect();
    out.retain(|s| !matches!(&s.kind, StmtKind::Let { name, init: None, .. } if unused.contains(name)));
    declared(&mut out);
    *body = out;
}

/// What the condition says that there is something in.
fn has_some(c: &Expr) -> Option<&Expr> {
    fn count(e: &Expr) -> Option<&Expr> {
        match &e.kind {
            ExprKind::Op(op, args) if matches!(op.as_str(), "len" | "array.len") => args.first(),
            _ => None,
        }
    }
    match &c.kind {
        ExprKind::Unary { op: UnOp::Not, e } => match &e.kind {
            ExprKind::Op(op, args) if op == "is_empty" => args.first(),
            _ => None,
        },
        ExprKind::Binary { op: BinOp::Gt | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Int(0)) => {
            count(l)
        }
        _ => None,
    }
}

/// The container that a loop over the expression goes through.
fn walked(over: &Expr) -> &Expr {
    match &over.kind {
        ExprKind::Op(op, args) if matches!(op.as_str(), "map.entries" | "map.keys" | "map.values") => {
            &args[0]
        }
        _ => over,
    }
}

/// `Parts copy; copy = made();` declares it where it gets its value, once nothing is between the two.
fn declared(body: &mut Vec<Stmt>) {
    let mut i = 0;
    while i < body.len() {
        i += 1;
        let StmtKind::Let { name, ty, init: None } = &body[i - 1].kind else { continue };
        let asks = |s: &Stmt| {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
            found
        };
        let Some(first) = body[i..].iter().position(asks).map(|at| at + i) else { continue };
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &body[first].kind else {
            continue;
        };
        let mut again = false;
        walk_expr(value, &mut |e| again |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
        if again || !matches!(&target.kind, ExprKind::Local(n) if n == name) {
            continue;
        }
        body[first].kind =
            StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some((**value).clone()) };
        i -= 1;
        body.remove(i);
    }
}

/// Whether nothing after the statements runs.
pub fn leaves(body: &[Stmt]) -> bool {
    body.last().is_some_and(|s| match &s.kind {
        StmtKind::If { t, e, .. } => leaves(t) && leaves(e),
        StmtKind::Block(body) => leaves(body),
        _ => ends(s),
    })
}

pub fn ends(s: &Stmt) -> bool {
    matches!(
        s.kind,
        StmtKind::Return(_)
            | StmtKind::Throw(_)
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Yield(_)
    )
}

/// Keeps the methods that can still run.
fn prune(p: &mut Closed) {
    let mut kept: BTreeSet<MethodKey> = BTreeSet::new();
    let mut work: Vec<MethodKey> = vec![p.entry.clone()];
    fn calls(p: &Closed, e: &Expr, work: &mut Vec<MethodKey>) {
        match &e.kind {
            ExprKind::Call { class, method, direct: true, .. } => {
                let owner = p.implementation(class, method).unwrap_or_else(|| class.clone());
                work.push((owner, method.clone()));
            }
            ExprKind::Call { class, method, .. } => {
                work.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty {
                    work.push((c.clone(), ctor.clone()));
                }
            }
            _ => {}
        }
    }
    for s in &p.statics {
        if let Some(e) = &s.init {
            walk_expr(e, &mut |e| calls(p, e, &mut work), &mut |_| {});
        }
    }
    for (name, c) in &p.classes {
        for k in &c.constants {
            work.push((name.clone(), k.ctor.clone()));
            for e in &k.args {
                walk_expr(e, &mut |e| calls(p, e, &mut work), &mut |_| {});
            }
        }
    }
    for c in &p.created {
        for m in ASKED {
            work.extend(p.implementation(c, m).map(|o| (o, m.to_string())));
        }
        // What an exception says of itself, until `worded` has it in what the exception is made with.
        if p.classes[c].kind == ClassKind::Exception {
            work.extend(p.implementation(c, SAYS).map(|o| (o, SAYS.to_string())));
        }
    }
    while let Some(k) = work.pop() {
        if !kept.insert(k.clone()) {
            continue;
        }
        if let Some(body) = p.methods.get(&k).and_then(|m| m.body.as_ref()) {
            walk(body, &mut |e| calls(p, e, &mut work), &mut |_| {});
        }
    }
    p.methods.retain(|k, m| kept.contains(k) || m.body.is_none());
}

/// What the function of a `null.map` makes of the value that it is given, where it only asks it once
/// for something, before anything else is done.
fn once(of: &mut [Expr]) -> Option<Expr> {
    let [value, Expr { kind: ExprKind::Lambda { params, body, .. }, .. }] = of else { return None };
    let ([param], [Stmt { kind: StmtKind::Return(Some(inside)), .. }]) = (&params[..], &mut body[..]) else {
        return None;
    };
    let (line, ty) = (value.line, value.ty.clone());
    let mut asked = Expr { id: 0, ty, line, kind: ExprKind::Op("non_null".into(), Vec::new()) };
    if !stands(inside, &param.name, &mut asked) {
        return None;
    }
    let mut out = take(inside);
    let mut value = Some(take(value));
    crate::ir::rewrite(&mut out, &mut |e| {
        if let ExprKind::Op(name, args) = &mut e.kind
            && name == "non_null"
            && args.is_empty()
        {
            args.extend(value.take());
        }
    });
    Some(out)
}

/// Puts `with` in the place of the local, where `e` only asks it for something.
fn stands(e: &mut Expr, local: &str, with: &mut Expr) -> bool {
    match &mut e.kind {
        ExprKind::Field { obj, .. } => return stands(obj, local, with),
        ExprKind::Cast(of) => return stands(of, local, with),
        ExprKind::Local(n) if n == local => {}
        _ => return false,
    }
    std::mem::swap(e, with);
    true
}
