//! Statements. What a body gives in the end is written as Rust writes it: as the value of its last
//! expression.

use super::exceptions::Fate;
use super::expr::*;
use super::*;
use crate::positions::{Counted, Numbers, counted, letters};

/// What the last statement of a body is for.
#[derive(Clone, Debug)]
pub enum Tail {
    /// Nothing: it is a statement like the others.
    None,
    /// What the function gives.
    Return,
    /// What the arm of a match gives, for a place of this type.
    Yield(Ty),
    /// The first value of a local.
    Assign(String),
}

/// What a function gives, and how it says so.
#[derive(Clone, Debug)]
pub enum Ret {
    Nothing,
    /// A value of its own.
    Value(Ty),
    /// A loan of something its caller can reach.
    Lent(Ty),
    /// The sign of the number, as an `Ordering`.
    Ordering,
    /// The text, written to `f`.
    Display,
    /// The object that a constructor made, named `this`.
    Made,
}

/// What a condition added to what is known, to take back after its scope.
pub struct Known {
    narrow: HashMap<String, Local>,
    aliases: Vec<(Expr, Local)>,
}

pub enum Then<'a> {
    Expr(&'a Expr),
    Body(&'a [Stmt]),
    /// The body of a loop, and what runs after it each time.
    Loop(&'a [Stmt], &'a [Stmt]),
}

fn walk_then<'a>(then: &Then<'a>, f: &mut dyn FnMut(&'a Expr)) {
    match then {
        Then::Expr(e) => walk_expr(e, f, &mut |_| {}),
        Then::Body(b) => walk(b, f, &mut |_| {}),
        Then::Loop(b, update) => {
            walk(b, f, &mut |_| {});
            walk(update, f, &mut |_| {});
        }
    }
}

/// How some code uses a place that a name could stand for.
#[derive(Default)]
struct Uses {
    /// How often it reads the place, and how often only to read a field of what is there.
    reads: usize,
    fields: Vec<(String, ExprId)>,
    /// A function that it makes reads the place, and can still run when the name is gone.
    kept: bool,
}

impl Uses {
    fn see(&mut self, e: &Expr, place: &Expr) {
        self.reads += usize::from(same_place(e, place));
        match &e.kind {
            ExprKind::Field { obj, name, .. } if same_place(obj, place) => {
                self.fields.push((name.clone(), e.id));
            }
            ExprKind::Lambda { body, .. } => {
                walk(body, &mut |x| self.kept |= same_place(x, place), &mut |_| {})
            }
            _ => {}
        }
    }

    /// The reads of the fields that are read once.
    fn once(&self) -> impl Iterator<Item = ExprId> + '_ {
        let single = |n: &str| self.fields.iter().filter(|(m, _)| m == n).count() == 1;
        self.fields.iter().filter(move |(n, _)| single(n)).map(|(_, id)| *id)
    }
}

/// What a loop that counts through a list gives in each round.
struct Element {
    /// How the program reads it.
    place: Expr,
    /// The name of its position, where that is used otherwise.
    position: Option<String>,
    /// Where the loop starts.
    first: usize,
}

/// How a loop that counts with `name` through `over` uses the two.
struct Elements<'a> {
    over: &'a Expr,
    name: &'a str,
    /// The element at the loop's position.
    at: Option<Expr>,
    reads: usize,
    positions: usize,
    /// It reads or writes the list in some other way.
    others: bool,
}

impl Elements<'_> {
    fn see(&mut self, e: &Expr) {
        let (list, index) = match &e.kind {
            ExprKind::Local(n) => {
                self.positions += usize::from(n == self.name);
                return;
            }
            ExprKind::Index { array, index } => (&**array, &**index),
            ExprKind::Op(op, args) if op == "list.get" => (&args[0], &args[1]),
            ExprKind::Op(op, args) => {
                let whole = op != "len" && op != "array.len";
                self.others |= whole && args.iter().any(|a| moves::same_spot(a, self.over));
                return;
            }
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                self.others |= matches!(&target.kind, ExprKind::Index { array, .. } if moves::same_spot(array, self.over));
                return;
            }
            _ => return,
        };
        if !moves::same_spot(list, self.over) {
            return;
        }
        if matches!(&index.kind, ExprKind::Local(n) if n == self.name) {
            self.reads += 1;
            self.at.get_or_insert_with(|| e.clone());
        } else {
            self.others = true;
        }
    }
}

/// Whether the code after `body` is never reached.
pub fn diverges(body: &[Stmt]) -> bool {
    body.last().is_some_and(|s| match &s.kind {
        StmtKind::Return(_)
        | StmtKind::Throw(_)
        | StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::Yield(_) => true,
        StmtKind::Block(b) => diverges(b),
        StmtKind::If { t, e, .. } => diverges(t) && diverges(e),
        StmtKind::Loop { cond, body, .. } => endless(cond.as_ref()) && !crate::infer::breaks(body),
        StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, ty: Type::Void, .. }) => {
            arms.iter().any(|a| a.pats.iter().any(|p| matches!(p, Pat::Default)))
                && arms.iter().all(|a| diverges(&a.body))
        }
        StmtKind::Expr(Expr { kind: ExprKind::Op(name, _), .. }) => name == "sys.exit",
        StmtKind::Try { body, catches, last, .. } => {
            diverges(last) || diverges(body) && catches.iter().all(|c| diverges(&c.body))
        }
        _ => false,
    })
}

fn endless(cond: Option<&Expr>) -> bool {
    cond.is_none_or(|c| matches!(c.kind, ExprKind::Bool(true)))
}

pub fn uses(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// The code of `exit` among the jumps out of a closure.
fn number(jumps: &mut Vec<Exit>, exit: Exit) -> usize {
    let at = jumps.iter().position(|j| *j == exit).unwrap_or_else(|| {
        jumps.push(exit);
        jumps.len() - 1
    });
    at + 1
}

/// Whether a `return` in `body` leaves the function with a value.
fn returns_value(body: &[Stmt]) -> bool {
    fn within(e: &Expr) -> bool {
        if matches!(e.kind, ExprKind::Lambda { .. }) {
            return false;
        }
        let found = std::cell::Cell::new(false);
        children(e, &mut |e| found.set(found.get() || within(e)), &mut |s| {
            found.set(found.get() || returns_value(std::slice::from_ref(s)))
        });
        found.get()
    }
    body.iter().any(|s| {
        let found = std::cell::Cell::new(matches!(s.kind, StmtKind::Return(Some(_))));
        stmt_children(s, &mut |e| found.set(found.get() || within(e)), &mut |s| {
            found.set(found.get() || returns_value(std::slice::from_ref(s)))
        });
        found.get()
    })
}

/// What the body of a `try` gives: its type, and the arms for when it did not fail.
struct Given {
    ty: String,
    done: String,
    returned: bool,
}

/// Whether something in `body` leaves it other than at its end.
fn leaves(body: &[Stmt]) -> bool {
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| {
        found |= matches!(s.kind, StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_))
    });
    found
}

impl Gen<'_> {
    /// The statements of a scope of its own, without braces.
    pub fn block(&mut self, body: &[Stmt], tail: &Tail) -> String {
        let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        let code = self.stmts(body, tail);
        self.leave(Known { narrow, aliases });
        self.locals = locals;
        code
    }

    pub fn stmts(&mut self, body: &[Stmt], tail: &Tail) -> String {
        let mut parts: Vec<(String, String, BTreeSet<String>)> = Vec::new();
        let mut i = 0;
        while i < body.len() {
            let rest = &body[i + 1..];
            let last = rest.is_empty();
            self.line = body[i].line;
            let outer = std::mem::take(&mut self.pre);
            let cleared = rest
                .first()
                .and_then(emptied)
                .filter(|n| matches!(&body[i].kind, StmtKind::Expr(e) if crate::infer::mentions_once(e, n)));
            self.cleared = cleared.map(str::to_string);
            let known: Vec<(String, String)> =
                self.narrow.iter().map(|(n, l)| (n.clone(), l.rust.clone())).collect();
            // A name for what a place holds ends where the place changes.
            let (kept, ended): (Vec<_>, Vec<_>) =
                std::mem::take(&mut self.aliases).into_iter().partition(|(p, _)| !self.moves_on(p, &body[i]));
            let last_use = ended.iter().filter(|(p, _)| self.takes_leave(p, &body[i])).cloned();
            self.aliases = kept.iter().cloned().chain(last_use).collect();
            let places = self.refilled(&body[i], rest);
            let emptied = std::mem::replace(&mut self.emptied, places);
            let (code, mut used) = self.stmt(&body[i], rest, if last { tail } else { &Tail::None });
            self.emptied = emptied;
            self.aliases.retain(|(p, _)| !ended.iter().any(|(k, _)| same_place(k, p)));
            // What the statement assigned, in one of its branches too, can be missing again.
            for (n, rust) in known {
                if self.narrow.get(&n).is_some_and(|l| l.rust == rust)
                    && crate::specialize::assigns(std::slice::from_ref(&body[i]), &n)
                {
                    self.narrow.remove(&n);
                }
            }
            if cleared.is_some() && self.cleared.take().is_none() {
                used += 1;
            }
            let pre = std::mem::replace(&mut self.pre, outer);
            // What a block could hide by its names, were it not one.
            let around = if code.starts_with('{') {
                let known = [&self.locals, &self.narrow, &self.built].into_iter();
                known.flat_map(|l| l.values()).map(|l| l.rust.clone()).collect()
            } else {
                BTreeSet::new()
            };
            parts.push((pre, code, around));
            i += 1 + used;
        }
        let mut out = String::new();
        for (pre, code, around) in parts.into_iter().rev() {
            let mut text = pre + &unwrapped(&code, &around, &out).unwrap_or(code);
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            out.insert_str(0, &text);
        }
        out
    }

    /// One statement, and how many of `rest` it took in.
    fn stmt(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> (String, usize) {
        let code = match &s.kind {
            StmtKind::Let { name, ty: _, init } => return self.let_(name, init.as_ref(), rest),
            StmtKind::Expr(e) => self.expr_stmt(e, tail),
            StmtKind::If { c, t, e } => return self.if_(c, t, e, rest, tail),
            StmtKind::Loop { label, cond, update, body, after } => {
                self.loop_(label.as_deref(), cond.as_ref(), update, body, *after)
            }
            StmtKind::Each { label, name, over, body, .. } => self.each(label.as_deref(), name, over, body),
            StmtKind::Return(e) => self.return_(e.as_ref(), matches!(tail, Tail::Return)),
            StmtKind::Yield(e) => {
                if let Tail::Yield(to) = tail {
                    self.top = true;
                    self.own(e, *to)
                } else if let Some((label, used, to, depth)) = self.yields.last_mut() {
                    *used = true;
                    let (label, to, depth) = (label.clone(), *to, *depth);
                    self.top = true;
                    let v = self.own(e, to);
                    self.yielded(&label, v, depth)
                } else {
                    self.error("a value for no match")
                }
            }
            StmtKind::Break(label) => self.jump(label.as_deref(), false),
            StmtKind::Continue(label) => self.jump(label.as_deref(), true),
            StmtKind::Throw(e) => self.throw(e, matches!(tail, Tail::Return)),
            StmtKind::Block(body) => {
                if let Some(code) = self.counted(body) {
                    code
                } else if matches!(body[..], [Stmt { kind: StmtKind::Let { .. }, .. }, ..])
                    || !matches!(tail, Tail::None)
                {
                    let code = self.block(body, tail);
                    // Names of a `for` that became a `while` stay in a scope of their own.
                    if rest.is_empty() { code } else { format!("{{\n{code}}}") }
                } else {
                    let code = self.block(body, tail);
                    if body.iter().any(|s| matches!(s.kind, StmtKind::Let { .. })) {
                        format!("{{\n{code}}}")
                    } else {
                        code
                    }
                }
            }
            StmtKind::Labeled { label, body } => {
                let rust = self.label_name(label);
                self.around.push(Around::Labeled { label: label.clone(), rust: rust.clone(), used: false });
                let code = self.block(body, &Tail::None);
                let used = matches!(self.around.pop(), Some(Around::Labeled { used: true, .. }));
                if used { format!("'{rust}: {{\n{code}}}") } else { format!("{{\n{code}}}") }
            }
            StmtKind::Try { resources, body, catches, last } => {
                self.try_(resources, body, catches, last, tail)
            }
            StmtKind::Construct { .. } | StmtKind::Fields => String::new(),
        };
        (code, 0)
    }

    // ---- what is known to be there

    pub fn leave(&mut self, known: Known) {
        self.narrow = known.narrow;
        self.aliases = known.aliases;
    }

    pub fn alias(&self, e: &Expr) -> Option<Local> {
        self.aliases.iter().rev().find(|(p, _)| moves::same_spot(p, e)).map(|(_, l)| l.clone())
    }

    /// What stands for the place, if something does.
    pub fn alias_val(&mut self, e: &Expr, write: bool) -> Option<Val> {
        let l = self.alias(e)?;
        if write && l.mode == Mode::Ref {
            let key = (self.method.clone(), format!("{}?", path_key(e)));
            self.d.changed |= self.d.exclusive_locals.insert(key);
        }
        Some(self.local_val(&l))
    }

    pub fn cond(&mut self, c: &Expr, then: &Expr) -> (String, Known) {
        self.condition(c, Then::Expr(then))
    }

    /// Notes the places that are there if the test gives `holds`, for the tests after it.
    pub fn shows_there(&mut self, test: &Expr, holds: bool) {
        fn calm(e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Index { array, index } => calm(array) && calm(index),
                ExprKind::Binary { op, l, r } => !matches!(op, BinOp::Div | BinOp::Rem) && calm(l) && calm(r),
                ExprKind::Logic { l, r, .. } => calm(l) && calm(r),
                ExprKind::Unary { e, .. } => calm(e),
                ExprKind::Op(name, args) if name == "equals" => args.iter().all(calm),
                _ => crate::infer::pure(e),
            }
        }
        if !calm(test) {
            // It can change them.
            self.there.clear();
            return;
        }
        match &test.kind {
            ExprKind::Logic { and, l, r } if *and == holds => {
                self.shows_there(l, holds);
                self.shows_there(r, holds);
            }
            ExprKind::Unary { op: UnOp::Not, e } => self.shows_there(e, !holds),
            ExprKind::Binary { op, l, r } if *op == if holds { BinOp::Ne } else { BinOp::Eq } => {
                match (&l.kind, &r.kind) {
                    (_, ExprKind::Null) => self.there.push((**l).clone()),
                    (ExprKind::Null, _) => self.there.push((**r).clone()),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// A condition, with what it shows to be there under a name in `then`.
    pub fn condition(&mut self, c: &Expr, then: Then) -> (String, Known) {
        fn flatten<'a>(c: &'a Expr, out: &mut Vec<&'a Expr>) {
            if let ExprKind::Logic { and: true, l, r } = &c.kind {
                flatten(l, out);
                flatten(r, out);
            } else {
                out.push(c);
            }
        }
        let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
        let mut tests = Vec::new();
        flatten(c, &mut tests);
        let mut out = Vec::new();
        let shown = self.there.len();
        for (i, t) in tests.iter().enumerate() {
            if i > 0 {
                self.shows_there(tests[i - 1], true);
            }
            let there = match &t.kind {
                ExprKind::Binary { op: BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => Some(l),
                ExprKind::Binary { op: BinOp::Ne, l, r } if matches!(l.kind, ExprKind::Null) => Some(r),
                _ => None,
            };
            if let Some(place) = there
                && let Some(code) = self.name_there(place, &tests[i + 1..], &then)
            {
                out.push(code);
                continue;
            }
            if let Some(code) = self.apart_there(t, &tests[i + 1..], &then) {
                out.push(code);
                continue;
            }
            let v = self.prim(t);
            if v.0 != "true" {
                out.push(if tests.len() > 1 { tight(&v.0, v.1, 46) } else { v.0 });
            }
        }
        self.there.truncate(shown);
        if out.is_empty() {
            out.push("true".into());
        }
        (out.join(" && "), known)
    }

    /// `let Shape::Circle { radius } = shape`, where all that follows reads the circle's fields.
    fn apart_there(&mut self, test: &Expr, later: &[&Expr], then: &Then) -> Option<String> {
        let ExprKind::Is { e: of, class: Type::Class(c, _) } = &test.kind else { return None };
        let ExprKind::Local(n) = &of.kind else { return None };
        let members = self.members_of(c);
        let class = if let [one] = &members[..] { one } else { c };
        let held = self.held_still(class);
        let flat = self.family(c).form == Form::Flat;
        if members.is_empty()
            || held.is_empty()
            || !flat && (members.len() > 1 || self.family(c).form != Form::Enum || self.pooled(c))
            || self.locals.get(n)?.fields.is_some()
        {
            return None;
        }
        let mut all = 0;
        let mut read = HashSet::new();
        let mut through = 0;
        let mut see = |e: &Expr| match &e.kind {
            ExprKind::Field { obj, name, class } if matches!(&obj.kind, ExprKind::Local(x) if x == n) => {
                if held.contains(&(class.clone(), name.clone())) {
                    through += 1;
                    read.insert(name.clone());
                }
            }
            ExprKind::Local(x) if x == n => all += 1,
            _ => {}
        };
        for t in later {
            walk_expr(t, &mut see, &mut |_| {});
        }
        walk_then(then, &mut see);
        let assigned = matches!(then, Then::Body(b) if crate::specialize::assigns(b, n));
        if through == 0 || all != through && !flat || read.is_empty() || assigned {
            return None;
        }
        let v = self.val(of, false);
        if flat && (v.null || v.boxed) {
            return None;
        }
        let base = if self.pooled(c) {
            let pool = self.pool(&self.type_name(c));
            self.world(1);
            Self::slot(&pool, &v.code, v.prec)
        } else {
            tight(&v.code, v.prec, ATOM)
        };
        let (pattern, fields) = self.taken_apart(class, &|name| read.contains(name));
        let (pattern, subject) = if v.null {
            let mark = if self.is_copy(v.ty) { "" } else { "&" };
            (format!("Some({mark}{pattern})"), self.adapt_ref(&v, true))
        } else if v.mode == Mode::Ref || v.mode == Mode::Mut {
            (pattern, format!("*{base}"))
        } else {
            (pattern, base)
        };
        if flat {
            // The object keeps its name: only what its kind holds has names of its own.
            let l = self.narrow.get(n).or(self.locals.get(n))?.clone();
            self.narrow.insert(n.clone(), Local { fields: Some(fields), ..l });
            let subject = subject.trim_start_matches('*');
            return Some(format!("let {pattern} = {subject}.kind"));
        }
        let l = Local { fields: Some(fields), null: false, ..Local::new("", Mode::Ref, v.ty) };
        self.narrow.insert(n.clone(), l);
        Some(format!("let {pattern} = {subject}"))
    }

    /// `let Some(x) = x`, if anything after it uses `x`.
    fn name_there(&mut self, place: &Expr, later: &[&Expr], then: &Then) -> Option<String> {
        let mut found = 0;
        let mut see = |e: &Expr, narrowed: &HashSet<ExprId>| {
            found += usize::from(match &place.kind {
                ExprKind::Local(_) => same_place(e, place) && narrowed.contains(&e.id),
                _ => same_place(e, place),
            });
        };
        for t in later {
            walk_expr(t, &mut |e| see(e, &self.f.narrowed), &mut |_| {});
        }
        walk_then(then, &mut |e| see(e, &self.f.narrowed));
        if found == 0 {
            return None;
        }
        match &place.kind {
            ExprKind::Local(n) => {
                if self.narrow.contains_key(n) || !self.locals.get(n)?.null {
                    return None;
                }
                let assigned = match then {
                    Then::Body(b) => crate::specialize::assigns(b, n),
                    Then::Loop(b, update) => {
                        crate::specialize::assigns(b, n) || crate::specialize::assigns(update, n)
                    }
                    Then::Expr(_) => false,
                };
                let l = self.locals[n].clone();
                let name = if assigned { self.other_name(l.ty) } else { l.rust.clone() };
                let key = format!("{n}?");
                let (subject, mode) = self.lent_option(place, &key);
                let boxed = mode == Mode::Own && l.boxed;
                let l = Local { rust: name.clone(), mode, null: false, boxed, fields: None, ..l };
                self.narrow.insert(n.clone(), l);
                let word = if mode == Mode::Own { self.mut_word(&key) } else { "" };
                Some(format!("let Some({word}{name}) = {subject}"))
            }
            ExprKind::Field { .. } => {
                if later.iter().any(|t| self.changes(&Then::Expr(t), place)) {
                    return None;
                }
                match then {
                    // The name is there for the body alone.
                    Then::Body(b) | Then::Loop(b, []) => self.name_field(place, b, later),
                    _ if self.changes(then, place) => None,
                    Then::Loop(b, _) => self.name_field(place, b, later),
                    Then::Expr(e) => self.name_field(place, &[], &[later, &[e]].concat()),
                }
            }
            _ => None,
        }
    }

    /// `let Some(name) = place`, where `body` runs next and reads the place before it changes it.
    fn name_field(&mut self, place: &Expr, body: &[Stmt], later: &[&Expr]) -> Option<String> {
        let ExprKind::Field { name, .. } = &place.kind else { return None };
        let key = format!("{}?", path_key(place));
        let unnamed = Repair::Unnamed(self.method.clone(), key.clone());
        if !crate::infer::pure(place) || self.alias(place).is_some() || self.d.has(&unnamed) {
            return None;
        }
        let v = self.val(place, false);
        if !v.null {
            return None;
        }
        let end = body.iter().position(|s| self.moves_on(place, s)).unwrap_or(body.len());
        let taken =
            later.is_empty() && body.get(end).is_some_and(|s| self.leaves_for_good(place, &body[..end], s));
        let through = body.get(end).is_some_and(|s| {
            self.takes_leave(place, s) && (taken || self.is_copy(v.ty) || !self.refills_itself(place, s))
        });
        let region = &body[..end + usize::from(through)];
        let mut uses = Uses::default();
        for t in later {
            walk_expr(t, &mut |e| uses.see(e, place), &mut |_| {});
        }
        walk(region, &mut |e| uses.see(e, place), &mut |_| {});
        if uses.reads == 0 || uses.kept {
            return None;
        }
        let ty = v.ty;
        let rust = self.free_name(&snake(name));
        if taken {
            let word = self.mut_word(&key);
            let l = Local { null: false, boxed: v.boxed, ..Local::new(&rust, Mode::Own, ty) };
            self.aliases.push((place.clone(), l));
            self.parting.extend(uses.once());
            return Some(format!("let Some({word}{rust}) = {}.take()", tight(&v.code, v.prec, ATOM)));
        }
        let (subject, mode) = self.lent_option(place, &key);
        let mark = if mode == Mode::Own { String::new() } else { self.mark(unnamed) };
        self.aliases.push((place.clone(), Local { null: false, ..Local::new(&rust, mode, ty) }));
        Some(format!("let Some({rust}) = {mark}{subject}"))
    }

    /// Whether the statement can change what the place is.
    fn moves_on(&self, place: &Expr, s: &Stmt) -> bool {
        self.changes(&Then::Body(std::slice::from_ref(s)), place)
    }

    /// Whether the statement reads the place, if at all, before it changes it: `place = place.next;`.
    fn takes_leave(&self, place: &Expr, s: &Stmt) -> bool {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else {
            return false;
        };
        let mut on_the_way = false;
        walk_expr(place, &mut |x| on_the_way |= same_place(x, target), &mut |_| {});
        on_the_way && !matches!(value.kind, ExprKind::Concat(_)) && !self.changes(&Then::Expr(value), place)
    }

    fn refills_itself(&self, place: &Expr, s: &Stmt) -> bool {
        matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) if self.refills(place, value))
    }

    fn other_name(&mut self, ty: Ty) -> String {
        let base = match self.f.shape(ty) {
            Shape::Class(c) => snake(&self.p.classes[c].short),
            _ => "current".to_string(),
        };
        self.free_name(&base)
    }

    /// The place as an `Option` of what a pattern can bind, and how the name then holds it.
    fn lent_option(&mut self, place: &Expr, key: &str) -> (String, Mode) {
        let name = (self.method.clone(), key.to_string());
        let write = self.d.exclusive_locals.contains(&name);
        let v = self.val(place, write);
        if self.is_copy(v.ty) {
            return (v.code, Mode::Own);
        }
        let lend = Repair::Lend(name.0.clone(), name.1.clone());
        if self.d.moved_names.contains(&name) && !self.d.has(&lend) {
            return (format!("{}{}", self.mark(lend), v.code), Mode::Own);
        }
        let base = tight(&v.code, v.prec, ATOM);
        match v.mode {
            // The loan itself goes to the new name, as a cursor's does before it takes its next step.
            Mode::Mut if write && matches!(place.kind, ExprKind::Local(_)) && !self.d.has(&lend) => {
                (format!("{}{}", self.mark(lend), v.code), Mode::Mut)
            }
            Mode::Ref | Mode::Mut if write => (format!("{base}.as_deref_mut()"), Mode::Mut),
            Mode::Ref => (v.code, Mode::Ref),
            Mode::Mut => (format!("{base}.as_deref()"), Mode::Ref),
            _ if write => {
                (if v.boxed { format!("{base}.as_deref_mut()") } else { format!("&mut {base}") }, Mode::Mut)
            }
            _ => (
                if v.boxed || self.is_text(v.ty) { format!("{base}.as_deref()") } else { format!("&{base}") },
                Mode::Ref,
            ),
        }
    }

    /// Whether running `then` can assign the place, or something on the way to it.
    pub fn changes(&self, then: &Then, place: &Expr) -> bool {
        let mut fields = HashSet::new();
        let mut locals = HashSet::new();
        walk_expr(
            place,
            &mut |e| match &e.kind {
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    fields.insert((class.clone(), name.clone()));
                }
                ExprKind::Local(n) => {
                    locals.insert(n.clone());
                }
                _ => {}
            },
            &mut |_| {},
        );
        let mut found = false;
        walk_then(then, &mut |e| {
            let unseen = match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    found |= matches!(&target.kind, ExprKind::Local(n) if locals.contains(n));
                    false
                }
                ExprKind::Op(name, args) => crate::plan::opaque(self.p, self.f, name, args),
                ExprKind::Concat(args) => crate::plan::opaque(self.p, self.f, "concat", args),
                _ => false,
            };
            found |= !fields.is_disjoint(&self.plan.assigned_by(self.p, e))
                || unseen && !fields.is_disjoint(&self.plan.unseen_assigns);
        });
        found
    }

    // ---- locals

    /// Whether the method assigns the local anywhere.
    fn assigned(&self, n: &str) -> bool {
        self.assignments.contains_key(n)
    }

    pub fn declare(&mut self, core: &str, mut l: Local) -> String {
        let base = self.local_name(core);
        let taken = |g: &Self, n: &str| {
            g.locals.iter().any(|(k, l)| k != core && l.rust == n)
                || g.names_used.contains(n)
                || g.built.values().any(|l| l.rust.trim_start_matches('*') == n)
        };
        let mut name = base.clone();
        let mut i = 2;
        while taken(self, &name) {
            name = format!("{base}{i}");
            i += 1;
        }
        l.rust = name.clone();
        l.boxed |= l.mode == Mode::Own && self.in_box(l.ty, l.null);
        self.locals.insert(core.to_string(), l);
        name
    }

    pub fn mut_word(&self, core: &str) -> &'static str {
        if self.d.mutable_locals.contains(&(self.method.clone(), core.to_string())) { "mut " } else { "" }
    }

    fn let_(&mut self, core: &str, init: Option<&Expr>, rest: &[Stmt]) -> (String, usize) {
        let ty = self.f.locals[&(self.method.clone(), core.to_string())];
        let mut null = self.f.null(ty);
        if let Some(e) = init
            && let ExprKind::Op(op, args) = &e.kind
            && (op == "entry.key" || op == "entry.value")
            && let ExprKind::Local(n) = &args[0].kind
            && let Some((k, v)) = self.locals.get(n).and_then(|l| l.entry.clone())
            && !self.assigned(core)
        {
            // Another name for a part of an entry that the loop has already taken apart.
            let l = if op == "entry.key" { *k } else { *v };
            self.locals.insert(core.to_string(), l);
            return (String::new(), 0);
        }
        if init.is_none() || matches!(init.map(|e| &e.kind), Some(ExprKind::Null)) && self.assigned(core) {
            // `let x = if c { a } else { b };`
            if let Some(next) = rest.first()
                && assigns_whole(next, core)
                && !self.reassigned(core, next)
            {
                self.declare_local(core, ty, null, true);
                let code = self.stmt(next, &[], &Tail::Assign(core.to_string())).0;
                let l = self.locals[core].rust.clone();
                let word = self.mut_word(core);
                return (format!("let {word}{l} = {code};"), 1);
            }
        }
        let Some(e) = init else {
            let name = self.declare_local(core, ty, null, false);
            let t = self.ty(ty);
            if !self.reads.contains(core) && !self.assigned(core) {
                return (String::new(), 0);
            }
            // Assigned in several places: Rust wants to see that one of them ran.
            if self.d.has(&Repair::Start(self.method.clone(), core.to_string())) {
                let empty = self.empty_value(ty, null);
                self.locals.get_mut(core).expect("just declared").declared = true;
                return (format!("let mut {name}: {t} = {empty};"), 0);
            }
            let mark = self.mark(Repair::Start(self.method.clone(), core.to_string()));
            // rustc says where `mut` is not needed.
            return (format!("{mark}let mut {name}: {t};"), 0);
        };
        if let ExprKind::Op(op, args) = &e.kind
            && (op == "iter" || op == "deque.iter_back")
            && *self.f.shape(ty) == Shape::Iter
        {
            return (self.cursor(core, ty, op, &args[0]), 0);
        }
        if let Some(code) = self.table(core, e, ty).or_else(|| self.parts(core, e, ty)) {
            return (code, 0);
        }
        if let Some(code) = self.replaced(core, ty, null, e, rest) {
            return (code, 1);
        }
        // `T x = m.get(k); if (x == null) { return ..; }`
        let mut otherwise = None;
        if null
            && !self.assigned(core)
            && let Some(Stmt { kind: StmtKind::If { c, t, e: none }, .. }) = rest.first()
            && none.is_empty()
            && is_null_test(c, core)
            && diverges(t)
        {
            otherwise = Some(t);
        }
        if self.is_position(core) && (self.reads.contains(core) || self.assigned(core)) {
            let code = self.index(e);
            let name =
                self.declare(core, Local { size: true, declared: true, ..Local::new("", Mode::Own, ty) });
            let word = self.mut_word(core);
            let (mark, kind) = self.number_kind(core, ty, e);
            let kind = if kind.is_empty() { "" } else { ": usize" };
            return (format!("{mark}let {word}{name}{kind} = {code};"), 0);
        }
        let copy = self.is_copy(ty);
        let write = self.d.exclusive_locals.contains(&(self.method.clone(), core.to_string()));
        let owned = self.d.has(&Repair::Own(self.method.clone(), core.to_string()));
        self.top = true;
        let mut v = self.val(e, write);
        self.top = false;
        if v.null && null && !copy && !self.assigned(core) && self.there(core, rest) {
            v = self.solid(v, write);
            null = false;
        }
        let literal_none = matches!(e.kind, ExprKind::Null);
        let taken = !copy && self.emptied.iter().any(|p| moves::same_spot(p, e) || moves::goes_on_from(e, p));
        let lent = !copy
            && !owned
            && !taken
            && (v.mode != Mode::Own || literal_none && self.assigned(core))
            && !matches!(self.f.shape(ty), Shape::Fn)
            && !(self.assigned(core) && *self.f.shape(ty) == Shape::Builder);
        if !self.reads.contains(core) && !self.assigned(core) {
            // Nothing reads it.
            self.declare_local(core, ty, null, true);
            return if crate::infer::pure(e) {
                (String::new(), 0)
            } else {
                (format!("let _ = {};", v.code), 0)
            };
        }
        if let Some(t) = otherwise {
            let (code, mode, null_from) = if lent {
                let mark = self.local_mark(core, ty);
                let code = if write { self.adapt_mut(v.clone(), true) } else { self.adapt_ref(&v, true) };
                (format!("{mark}{code}"), if write { Mode::Mut } else { Mode::Ref }, true)
            } else {
                let dynamic = self.f.dynamic(ty);
                (self.to_own(v.clone(), Some(e), true, dynamic).0, Mode::Own, true)
            };
            let _ = null_from;
            let other = self.block(t, &Tail::None);
            null = false;
            let boxed = mode == Mode::Own && self.in_box(ty, true);
            let name = self.declare(core, Local { null, boxed, declared: true, ..Local::new("", mode, ty) });
            let word = if mode == Mode::Own { self.mut_word(core) } else { "" };
            return (format!("let Some({word}{name}) = {code} else {{\n{other}}};"), 1);
        }
        if lent {
            let mark = self.local_mark(core, ty);
            let code = if write { self.adapt_mut(v, null) } else { self.strict_ref(&v, null) };
            let mode = if write { Mode::Mut } else { Mode::Ref };
            let name = self.declare(core, Local { null, declared: true, ..Local::new("", mode, ty) });
            let word = self.mut_word(core);
            let kind = if literal_none { format!(": {}", self.param_ty(ty, write)) } else { String::new() };
            return (format!("let {word}{name}{kind} = {mark}{code};"), 0);
        }
        let dynamic = self.f.dynamic(ty);
        let natural = !self.assigned(core) && self.natural(e);
        let mut annotate = self.annotated(e, ty, null, &v);
        let mut mark = String::new();
        if annotate.is_empty() {
            (mark, annotate) = self.number_kind(core, ty, e);
        }
        let code = self.to_own(v, Some(e), null, dynamic).0;
        let name =
            self.declare(core, Local { null, natural, declared: true, ..Local::new("", Mode::Own, ty) });
        let word = self.mut_word(core);
        (format!("{mark}let {word}{name}{annotate} = {code};"), 0)
    }

    /// Whether the statements need the value of the local wherever they name it, and come to that
    /// in any case: then it can be asked for once, where the local gets it.
    fn there(&self, core: &str, rest: &[Stmt]) -> bool {
        fn needs(e: &Expr, n: &str) -> bool {
            let it = |e: &Expr| matches!(&e.kind, ExprKind::Local(m) if m == n);
            match &e.kind {
                ExprKind::Field { obj, .. } => it(obj),
                ExprKind::Call { recv: Some(r), .. } => it(r),
                _ => false,
            }
        }
        /// Whether working `e` out always comes to a use of the local.
        fn always(e: &Expr, n: &str) -> bool {
            if needs(e, n) {
                return true;
            }
            match &e.kind {
                ExprKind::Logic { l, .. } => always(l, n),
                ExprKind::Cond { c, .. } => always(c, n),
                ExprKind::Match { subject, .. } => always(subject, n),
                ExprKind::Lambda { .. } => false,
                _ => {
                    let mut found = false;
                    children(e, &mut |e| found |= always(e, n), &mut |_| {});
                    found
                }
            }
        }
        if crate::simplify::caught(self.p, "Null") {
            return false;
        }
        let (mut named, mut needed) = (0, 0);
        walk(
            rest,
            &mut |e| {
                named += usize::from(matches!(&e.kind, ExprKind::Local(m) if m == core));
                needed += usize::from(needs(e, core));
            },
            &mut |_| {},
        );
        named == needed
            && rest
                .iter()
                .map_while(|s| match &s.kind {
                    StmtKind::Expr(e) | StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) => {
                        Some(always(e, core))
                    }
                    StmtKind::If { c, .. } if always(c, core) => Some(true),
                    StmtKind::Let { .. } => Some(false),
                    _ => None,
                })
                .any(|always| always)
    }

    /// The type of a number, or of a list of them, where rustc has asked for it; else the mark by
    /// which it can.
    fn number_kind(&mut self, core: &str, ty: Ty, e: &Expr) -> (String, String) {
        let mut inner = ty;
        while matches!(self.f.shape(inner), Shape::Array | Shape::List | Shape::Opt) {
            inner = self.f.arg(inner, 0);
        }
        let number = matches!(self.f.shape(inner), Shape::Prim(t) if t.is_number());
        if !number
            || matches!(e.kind, ExprKind::Call { .. } | ExprKind::Field { .. } | ExprKind::Static { .. })
        {
            return Default::default();
        }
        let typed = Repair::Typed(self.method.clone(), core.to_string());
        if self.d.has(&typed) {
            (String::new(), format!(": {}", self.ty_with(ty, self.f.null(ty))))
        } else {
            (self.mark(typed), String::new())
        }
    }

    /// `T old = place; place = value;` is `let old = std::mem::replace(&mut place, value);`.
    fn replaced(&mut self, core: &str, ty: Ty, null: bool, e: &Expr, rest: &[Stmt]) -> Option<String> {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &rest.first()?.kind
        else {
            return None;
        };
        let place = matches!(e.kind, ExprKind::Field { .. } | ExprKind::Index { .. });
        // What has an empty value is taken instead.
        if !place
            || self.is_copy(ty)
            || !moves::same_spot(e, target)
            || !self.emptied.is_empty()
            || !self.replaceable(e, value)
            || mentions_local(value, core)
            || !self.reads.contains(core)
        {
            return None;
        }
        let v = self.val(e, true);
        if v.mode != Mode::Place || v.null != null || v.boxed && !null {
            return None;
        }
        let new = self.own_in(value, v.null, v.boxed, self.f.dynamic(v.ty)).0;
        let name = self.declare(core, Local { null, declared: true, ..Local::new("", Mode::Own, ty) });
        let word = self.mut_word(core);
        Some(format!("let {word}{name} = std::mem::replace(&mut {}, {new});", v.code))
    }

    /// A loan whose type is exactly the one that a parameter would have.
    fn strict_ref(&mut self, v: &Val, null: bool) -> String {
        if self.is_text(v.ty) && !self.is_copy(v.ty) && !v.null && !null && v.mode == Mode::Place {
            return format!("{}.as_str()", tight(&v.code, v.prec, ATOM));
        }
        self.adapt_ref(v, null)
    }

    fn declare_local(&mut self, core: &str, ty: Ty, null: bool, declared: bool) -> String {
        self.declare(core, Local { null, declared, ..Local::new("", Mode::Own, ty) })
    }

    /// Whether anything but `first` assigns the local.
    fn reassigned(&self, core: &str, first: &Stmt) -> bool {
        let mut inside = 0;
        walk_stmt(first, &mut |e| inside += usize::from(assigns_it(e, core)), &mut |_| {});
        self.assignments.get(core).copied().unwrap_or(0) > inside
    }

    /// `: T` where Rust could not tell, or a reader would wonder.
    fn annotated(&mut self, e: &Expr, ty: Ty, null: bool, v: &Val) -> String {
        let needed = match &e.kind {
            ExprKind::Null => true,
            ExprKind::Int(_) => !matches!(self.f.shape(ty), Shape::Prim(Type::I32)) || null,
            ExprKind::Cast(inner) if matches!(inner.kind, ExprKind::Int(_)) => {
                !matches!(self.f.shape(ty), Shape::Prim(Type::I32 | Type::F64)) || null
            }
            ExprKind::Float(_) => matches!(self.f.shape(ty), Shape::Prim(Type::F32)),
            ExprKind::Op(name, _) => {
                name.contains("new")
                    && !matches!(name.as_str(), "sb.new" | "entry.new" | "rand.new" | "input.new")
                    || name == "opt.none"
                    || matches!(name.as_str(), "list.of" | "set.of" | "map.of")
                        && !v.code.starts_with("vec![")
                    || v.code.contains("collect()")
            }
            ExprKind::NewArray(_) => {
                v.code.contains("collect()")
                    || v.code.contains("Default::default()")
                    || self.f.null(self.f.arg(ty, 0))
            }
            ExprKind::Items(items) => {
                items.is_empty()
                    || matches!(
                        self.f.shape(self.f.arg(ty, 0)),
                        Shape::Prim(Type::I64 | Type::I8 | Type::I16 | Type::F32)
                    )
            }
            _ => false,
        };
        if needed { format!(": {}", self.ty_with(ty, null)) } else { String::new() }
    }

    // ---- simple statements

    fn expr_stmt(&mut self, e: &Expr, tail: &Tail) -> String {
        if let ExprKind::Match { subject, arms } = &e.kind {
            return self.match_(subject, arms, tail, false);
        }
        if let (Tail::Assign(n), ExprKind::Assign { target, value }) = (tail, &e.kind)
            && matches!(&target.kind, ExprKind::Local(m) if m == n)
        {
            let ty = self.f.locals[&(self.method.clone(), n.clone())];
            self.top = true;
            return self.own(value, ty);
        }
        self.top = true;
        let code = self.effect(e);
        self.top = false;
        let code = code.trim_end_matches(';').to_string();
        if code.is_empty()
            || code.ends_with('}')
                && (code.starts_with("if ") || code.starts_with("for ") || code.starts_with('{'))
        {
            code
        } else {
            format!("{code};")
        }
    }

    /// `e` for what it does; its value is not wanted.
    pub fn effect(&mut self, e: &Expr) -> String {
        self.doing.push(e.id);
        let code = self.effect_of(e);
        self.doing.pop();
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
            // What was chosen for writing to the place was chosen for the place.
            let mut chosen = self.chosen.borrow_mut();
            let mine: Vec<String> = chosen.iter().filter(|c| c.0 == e.id).map(|c| c.1.clone()).collect();
            chosen.extend(mine.into_iter().map(|c| (target.id, c)));
        }
        code
    }

    fn effect_of(&mut self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Assign { target, value } => self.assign(target, value),
            ExprKind::Update { target, op, value, at, .. } => self.update(target, *op, value, at),
            ExprKind::Op(name, args) => self.op_effect(e, name, args),
            ExprKind::Cond { c, t, e: other } => {
                let c = self.cond(c, t);
                let a = self.effect(t);
                self.leave(c.1);
                let b = self.effect(other);
                format!("if {} {{ {a}; }} else {{ {b}; }}", c.0)
            }
            ExprKind::Cast(inner) => self.effect(inner),
            _ if crate::infer::pure(e) => String::new(),
            _ => self.val(e, false).code,
        }
    }

    pub fn ret_value(&mut self, e: &Expr) -> String {
        match self.ret.clone() {
            Ret::Nothing | Ret::Made => {
                let code = self.effect(e);
                format!("{{ {code}; }}")
            }
            Ret::Value(ty) => {
                self.top = true;
                let code = self.own(e, ty);
                self.top = false;
                code
            }
            Ret::Lent(ty) => {
                let write = self.d.mutable_returns.contains(&self.group);
                let null = self.f.null(ty);
                self.top = true;
                let v = self.val(e, write);
                self.top = false;
                let literal = matches!(e.kind, ExprKind::Null) || self.is_copy(v.ty);
                let local = matches!(&e.kind, ExprKind::Local(n) if self.locals.get(n).is_some_and(|l| l.mode == Mode::Own && !self.is_copy(l.ty)));
                if v.mode == Mode::Own && !literal || local {
                    self.d.repair(Repair::Return(self.group.clone()));
                }
                let mark = self.mark(Repair::Return(self.group.clone()));
                let code =
                    if write && matches!(e.kind, ExprKind::Local(_)) && v.mode == Mode::Mut && v.null == null
                    {
                        v.code
                    } else if write && !literal {
                        self.adapt_mut(v, null)
                    } else {
                        self.adapt_ref(&v, null)
                    };
                format!("{mark}{code}")
            }
            Ret::Ordering => self.ordering(e).0,
            Ret::Display => self.write_text(e),
        }
    }

    fn return_(&mut self, e: Option<&Expr>, tail: bool) -> String {
        let made = matches!(self.ret, Ret::Made);
        let Some(e) = e else { return self.leave_with(if made { "this" } else { "" }, tail) };
        let value = self.ret_value(e);
        if self.last_steps().is_empty() {
            return match self.handed_on(e, &value) {
                Some(call) if tail => call.to_string(),
                Some(call) => format!("return {call};"),
                None => self.leave_with(&value, tail),
            };
        }
        let name = self.free_name("result");
        self.names_used.insert(name.clone());
        let leave = self.leave_with(&name, tail);
        format!("let {name} = {value};\n{leave}")
    }

    /// What has to run before the function, or the closure around, is left, innermost first.
    fn last_steps(&self) -> Vec<Vec<Stmt>> {
        let mut out = Vec::new();
        for a in self.around.iter().rev() {
            match a {
                Around::Finally(f) => out.push(f.clone()),
                Around::Function | Around::Closure { .. } => break,
                _ => {}
            }
        }
        out
    }

    /// Leaves the function with `value`, which is there already.
    fn leave_with(&mut self, value: &str, tail: bool) -> String {
        let last = self.last_steps();
        let fails = self.fails_here();
        let closure = self.around.iter_mut().rev().find_map(|a| match a {
            Around::Closure { exits, .. } => Some(Some(exits)),
            Around::Function => Some(None),
            _ => None,
        });
        let given = match closure.flatten() {
            Some(Exits::Value) => format!("Ok({value})"),
            Some(Exits::Some) => format!("Ok(Some({value}))"),
            Some(Exits::Jumps(jumps)) => format!("Ok({})", number(jumps, Exit::Return)),
            None if fails => format!("Ok({})", if value.is_empty() { "()" } else { value }),
            None => value.to_string(),
        };
        let mut before = String::new();
        let saved = self.around.clone();
        for f in &last {
            // They run outside of the try they belong to.
            while !matches!(self.around.pop(), Some(Around::Finally(_)) | None) {}
            before.push_str(&self.block(f, &Tail::None));
        }
        self.around = saved;
        if tail {
            format!("{before}{given}")
        } else {
            format!("{before}return {given};").replace("return ;", "return;")
        }
    }

    /// Whether what is being written gives a `Result`.
    pub fn fails_here(&self) -> bool {
        !self.around.iter().any(|a| matches!(a, Around::Function))
            && self.failures.fails.contains(&self.group)
            && matches!(self.ret, Ret::Nothing | Ret::Value(_) | Ret::Lent(_) | Ret::Made)
    }

    /// What every way out of a fallible function without a value ends with.
    pub fn throw(&mut self, e: &Expr, tail: bool) -> String {
        self.top = true;
        let v = self.val(e, false);
        self.top = false;
        let error = self.to_own(v, Some(e), false, true).0;
        let fate = match &e.ty {
            Type::Class(c, _) => self.fate(c, false),
            _ => Fate::End,
        };
        self.raise(error, Some(e), fate, tail)
    }

    pub fn raise(&mut self, error: String, e: Option<&Expr>, fate: Fate, tail: bool) -> String {
        if fate == Fate::Value {
            for a in self.around.iter().rev() {
                match a {
                    Around::Block { label, .. } => return format!("break '{label} Err({error});"),
                    Around::Closure { .. } => return format!("return Err({error});"),
                    Around::Function => break,
                    _ => {}
                }
            }
            let (open, close) = if tail { ("", "") } else { ("return ", ";") };
            return format!("{open}Err({error}){close}");
        }
        if fate != Fate::End {
            return format!("panic_any({error}){}", if tail { "" } else { ";" });
        }
        self.panics = true;
        // Nothing catches it: the program ends, saying what was wrong.
        if let Some(e) = e
            && let Some(code) = self.panic_text(e)
        {
            return format!("panic!({code}){}", if tail { "" } else { ";" });
        }
        format!("panic!(\"{{}}\", {error}){}", if tail { "" } else { ";" })
    }

    // ---- jumps

    fn label_name(&mut self, core: &str) -> String {
        let base = snake(core.split('#').next().unwrap_or(core));
        self.fresh_label(&base)
    }

    fn fresh_label(&mut self, base: &str) -> String {
        let used = |g: &Self, n: &str| {
            g.around.iter().any(|a| match a {
                Around::Loop { rust, next, .. } => rust == n || next.as_ref().is_some_and(|x| x.0 == n),
                Around::Labeled { rust, .. } => rust == n,
                Around::Block { label, .. } => label == n,
                _ => false,
            })
        };
        let mut name = base.to_string();
        let mut i = 2;
        while used(self, &name) {
            name = format!("{base}{i}");
            i += 1;
        }
        name
    }

    /// Leaves a match with its value, after what has to run first. `depth`: what is around the match.
    fn yielded(&mut self, label: &str, v: String, depth: usize) -> String {
        let inside = &self.around[depth.min(self.around.len())..];
        if inside.iter().any(|a| matches!(a, Around::Closure { .. })) {
            return self
                .error("a yield out of a try that catches a failure of the machine, such as an index");
        }
        let last: Vec<Vec<Stmt>> = inside
            .iter()
            .rev()
            .filter_map(|a| if let Around::Finally(f) = a { Some(f.clone()) } else { None })
            .collect();
        if last.is_empty() {
            return format!("break '{label} {v};");
        }
        let saved = self.around.clone();
        let mut before = String::new();
        for f in &last {
            while !matches!(self.around.pop(), Some(Around::Finally(_)) | None) {}
            before.push_str(&self.block(f, &Tail::None));
        }
        self.around = saved;
        let name = self.free_name("result");
        format!("let {name} = {v};\n{before}break '{label} {name};")
    }

    fn jump(&mut self, label: Option<&str>, again: bool) -> String {
        let mut last: Vec<Vec<Stmt>> = Vec::new();
        let mut blocks = false;
        let mut out = None;
        for a in self.around.iter_mut().rev() {
            match a {
                Around::Finally(f) => last.push(f.clone()),
                Around::Block { .. } => blocks = true,
                Around::Closure { exits: Exits::Jumps(jumps), .. } => {
                    let n = number(jumps, Exit::Jump(label.map(str::to_string), again));
                    out = Some(Ok(format!("return Ok({n});")));
                    break;
                }
                Around::Closure { .. } => {
                    out = Some(Err(()));
                    break;
                }
                Around::Function => break,
                Around::Labeled { label: l, rust, used } => {
                    if Some(l.as_str()) == label {
                        *used = true;
                        out = Some(Ok(format!("break '{rust};")));
                        break;
                    }
                    blocks = true;
                }
                Around::Loop { label: l, rust, used, next } => {
                    if label.is_none() || l.as_deref() == label {
                        if again && let Some((next, used)) = next {
                            *used = true;
                            out = Some(Ok(format!("break '{next};")));
                            break;
                        }
                        let named = label.is_some() || blocks || next.is_some();
                        *used |= named;
                        let word = if again { "continue" } else { "break" };
                        out = Some(Ok(if named { format!("{word} '{rust};") } else { format!("{word};") }));
                        break;
                    }
                    blocks = true;
                }
            }
        }
        let code = match out {
            Some(Ok(code)) => code,
            Some(Err(())) => {
                return self.error(
                    "a jump out of a try that catches a failure of the machine, such as an index, and that \
                     a value is returned from, too",
                );
            }
            None => return self.error("a jump to nowhere"),
        };
        let saved = self.around.clone();
        let mut before = String::new();
        for f in &last {
            while !matches!(self.around.pop(), Some(Around::Finally(_)) | None) {}
            before.push_str(&self.block(f, &Tail::None));
        }
        self.around = saved;
        format!("{before}{code}")
    }

    // ---- branches

    fn if_(&mut self, c: &Expr, t: &[Stmt], e: &[Stmt], rest: &[Stmt], tail: &Tail) -> (String, usize) {
        // `if (x == null) { return; }`: from here on, `x` is there.
        if e.is_empty()
            && diverges(t)
            && let Some(n) = null_local(c)
            && self.locals.get(&n).is_some_and(|l| l.null)
            && !self.narrow.contains_key(&n)
            && !crate::specialize::assigns(rest, &n)
        {
            let mut used = false;
            walk(
                rest,
                &mut |x| {
                    used |=
                        matches!(&x.kind, ExprKind::Local(m) if *m == n) && self.f.narrowed.contains(&x.id)
                },
                &mut |_| {},
            );
            let l = self.locals[&n].clone();
            let key = format!("{n}?");
            if used && (l.mode != Mode::Own || self.is_copy(l.ty) || self.bind_by_move(&n)) {
                let place = local_of(c, &n);
                let (subject, mode) = self.lent_option(&place, &key);
                let other = self.block(t, &Tail::None);
                let boxed = mode == Mode::Own && l.boxed;
                self.narrow.insert(n.clone(), Local { mode, null: false, boxed, ..l.clone() });
                let word = if mode == Mode::Own { self.mut_word(&key) } else { "" };
                return (format!("let Some({word}{}) = {subject} else {{\n{other}}};", l.rust), 0);
            }
        }
        if e.is_empty()
            && diverges(t)
            && let ExprKind::Binary { op: BinOp::Eq, l, r } = &c.kind
            && let (place @ Expr { kind: ExprKind::Field { .. }, .. }, Expr { kind: ExprKind::Null, .. })
            | (Expr { kind: ExprKind::Null, .. }, place @ Expr { kind: ExprKind::Field { .. }, .. }) =
                (&**l, &**r)
        {
            let before = self.aliases.clone();
            if !rest.is_empty()
                && let Some(code) = self.name_field(place, rest, &[])
            {
                let after = std::mem::replace(&mut self.aliases, before);
                let other = self.block(t, &Tail::None);
                self.aliases = after;
                return (format!("{code} else {{\n{other}}};"), 0);
            }
        }
        // With both branches, the one where the value is there goes first.
        if !e.is_empty()
            && let ExprKind::Binary { op: BinOp::Eq, l, r } = &c.kind
            && (matches!(r.kind, ExprKind::Null) || matches!(l.kind, ExprKind::Null))
        {
            let there =
                Expr { kind: ExprKind::Binary { op: BinOp::Ne, l: l.clone(), r: r.clone() }, ..c.clone() };
            let test = self.condition(&there, Then::Body(e));
            if test.0.starts_with("let ") {
                let b = self.block(e, tail);
                self.leave(test.1);
                let a = self.block(t, tail);
                return (format!("if {} {{\n{b}}} else {{\n{a}}}", test.0), 0);
            }
            self.leave(test.1);
        }
        let outer = std::mem::take(&mut self.pre);
        let test = self.condition(c, Then::Body(t));
        let a = self.block(t, tail);
        self.leave(test.1);
        self.pre = outer;
        // One that what is known of the objects decides.
        if test.0 == "true" || test.0 == "false" {
            let (run, code) = if test.0 == "true" { (t, a) } else { (e, self.block(e, tail)) };
            let after = if diverges(run) { rest.len() } else { 0 };
            let names = run.iter().any(|s| matches!(s.kind, StmtKind::Let { .. })) && after == 0;
            let code = if names && !rest.is_empty() { format!("{{\n{code}}}") } else { code };
            return (code.trim_end().to_string(), after);
        }
        if e.is_empty() {
            return (format!("if {} {{\n{a}}}", test.0), 0);
        }
        let b = self.block(e, tail);
        let chained = e.len() == 1 && matches!(e[0].kind, StmtKind::If { .. }) && b.starts_with("if ");
        if chained {
            return (format!("if {} {{\n{a}}} else {}", test.0, b.trim_end()), 0);
        }
        (format!("if {} {{\n{a}}} else {{\n{b}}}", test.0), 0)
    }

    // ---- loops

    /// Writes a loop's body with its label where a jump needs it. What comes first is all that goes
    /// before the loop: the label is the last of it. The header is what the loop walks or tests.
    fn looped(
        &mut self,
        label: Option<&str>,
        header: &[&Expr],
        body: &[Stmt],
        update: &[Stmt],
    ) -> (String, String) {
        let rust = match label {
            Some(l) => self.label_name(l),
            None => self.fresh_label("outer"),
        };
        let (before, after) = self.released(header, body, update);
        let steps = (!update.is_empty() || !after.is_empty()) && continues(body, true);
        let next = steps.then(|| (self.fresh_label("next"), false));
        self.around.push(Around::Loop {
            label: label.map(str::to_string),
            rust: rust.clone(),
            used: false,
            next,
        });
        let mut code = self.block(body, &Tail::None);
        let Some(Around::Loop { used, next, .. }) = self.around.pop() else { unreachable!("pushed above") };
        if let Some((next, true)) = next {
            code = format!("'{next}: {{\n{code}}}\n");
        }
        if !update.is_empty() {
            let step = self.stmts(update, &Tail::None);
            code.push_str(&step);
        }
        if !super::body::diverges(body) || steps {
            code.push_str(&after);
        }
        (if used { format!("{before}'{rust}: ") } else { before }, code)
    }

    fn loop_(
        &mut self,
        label: Option<&str>,
        cond: Option<&Expr>,
        update: &[Stmt],
        body: &[Stmt],
        after: bool,
    ) -> String {
        let mut assigned: Vec<String> = Vec::new();
        for n in self.narrow.keys() {
            if crate::specialize::assigns(body, n) || crate::specialize::assigns(update, n) {
                assigned.push(n.clone());
            }
        }
        for n in assigned {
            self.narrow.remove(&n);
        }
        let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
        let code = if endless(cond) {
            let (name, code) = self.looped(label, &[], body, update);
            format!("{name}loop {{\n{code}}}")
        } else if after {
            let cond = cond.expect("an endless loop has none");
            // The condition can use what the body declares only by Rust's rules, not by the program's.
            let steps = continues(body, true);
            let marker =
                if steps { vec![Stmt { line: 0, kind: StmtKind::Block(Vec::new()) }] } else { Vec::new() };
            let (name, code) = self.looped(label, &[cond], body, &marker);
            let test = self.negated(cond).0;
            format!("{name}loop {{\n{code}if {test} {{ break; }}\n}}")
        } else {
            let cond = cond.expect("an endless loop has none");
            if let Some(code) = self.drain(label, cond, update, body) {
                return code;
            }
            if let Some(code) = self.cursor_loop(label, cond, update, body) {
                return code;
            }
            let outer = std::mem::take(&mut self.pre);
            let test = self.condition(cond, Then::Loop(body, update));
            self.pre = outer;
            let (name, code) = self.looped(label, &[cond], body, update);
            self.leave(test.1);
            format!("{name}while {} {{\n{code}}}", test.0)
        };
        self.leave(known);
        code
    }

    /// `while (!q.isEmpty()) { T x = q.poll(); .. }` is `while let Some(x) = q.pop_front() { .. }`.
    fn drain(&mut self, label: Option<&str>, cond: &Expr, update: &[Stmt], body: &[Stmt]) -> Option<String> {
        let ExprKind::Unary { op: UnOp::Not, e } = &cond.kind else { return None };
        let ExprKind::Op(name, args) = &e.kind else { return None };
        let [Stmt { kind: StmtKind::Let { name: x, init: Some(init), .. }, .. }, rest @ ..] = body else {
            return None;
        };
        let ExprKind::Op(take, from) = &init.kind else { return None };
        let takes = matches!(
            take.as_str(),
            "deque.poll_front"
                | "deque.pop_front"
                | "deque.poll_back"
                | "deque.pop_back"
                | "list.remove_last"
        );
        if name != "is_empty"
            || !takes
            || !same_place(&args[0], &from[0])
            || self.assigned(x)
            || !update.is_empty()
        {
            return None;
        }
        let ty = self.f.locals[&(self.method.clone(), x.clone())];
        if self.f.null(self.f.arg(self.f.of(&args[0]), 0)) {
            return None;
        }
        let q = self.container(&args[0], true);
        let code = self.take_code(take, &q);
        let locals = self.locals.clone();
        let name = self.declare(x, Local { declared: true, ..Local::new("", Mode::Own, ty) });
        let word = self.mut_word(x);
        let (mark, code) = (self.looped(label, &[cond, init], rest, &[]), code);
        self.locals = locals;
        Some(format!("{}while let Some({word}{name}) = {code} {{\n{}}}", mark.0, mark.1))
    }

    /// `for (int i = a; i < b; i++)` as a range, where nothing else moves `i` or `b`.
    fn counted(&mut self, body: &[Stmt]) -> Option<String> {
        if let Some(l) = letters(body) {
            let (from, to) = (self.prim(l.first).0, self.prim(l.last).0);
            let ty = self.f.locals[&(self.method.clone(), l.name.to_string())];
            let locals = self.locals.clone();
            let rust = self.declare(l.name, Local { declared: true, ..Local::new("", Mode::Own, ty) });
            let (mark, code) = self.looped(l.label, &[l.first, l.last], l.body, &[]);
            self.locals = locals;
            let rust = if uses(l.body, l.name) { rust } else { "_".to_string() };
            let to = if l.whole { format!("={to}") } else { to };
            return Some(format!("{mark}for {rust} in {from}..{to} {{\n{code}}}"));
        }
        let c = counted(body)?;
        if !self.steady(c.bound, c.body) {
            return None;
        }
        // A range that goes down names its bound first, but the start is worked out first.
        let begin = Stmt { line: c.start.line, kind: StmtKind::Expr(c.start.clone()) };
        if !c.up && !self.steady(c.bound, &[begin]) {
            return None;
        }
        // Past the bound, `i != b` holds for ever.
        if c.test == BinOp::Ne && !(matches!(c.start.kind, ExprKind::Int(0)) && self.natural(c.bound)) {
            return None;
        }
        let Counted { name, start, bound: r, test, by, up, label, body, .. } = c;
        let ty = self.f.locals[&(self.method.clone(), name.to_string())];
        let size = self.is_position(name);
        // Where the bound has a name, its type is said with that.
        let named = if let ExprKind::Local(bound) = &r.kind { bound } else { name };
        let kind = Repair::Typed(self.method.clone(), named.to_string());
        let typed = self.d.has(&kind);
        let range = if size {
            self.size_range(&c, typed)
        } else {
            let a = self.prim(start);
            let b = self.prim(r);
            let (a, b) = (tight(&a.0, a.1, 36), tight(&b.0, b.1, 36));
            let a = if (typed || *self.f.shape(ty) != Shape::Prim(Type::I32))
                && a.chars().all(|c| c.is_ascii_digit())
                && b.chars().all(|c| c.is_ascii_digit())
            {
                format!("{a}_{}", prim(&start.ty))
            } else {
                a
            };
            match (up, test) {
                (true, BinOp::Le) => format!("{a}..={b}"),
                (true, _) => format!("{a}..{b}"),
                (false, BinOp::Ge) => format!("({b}..={a}).rev()"),
                (false, _) => match r.kind {
                    ExprKind::Int(n) => format!("({}..={a}).rev()", n + 1),
                    _ => format!("({b} + 1..={a}).rev()"),
                },
            }
        };
        let range = if by == 1 {
            range
        } else if range.ends_with(')') {
            format!("{range}.step_by({by})")
        } else {
            format!("({range}).step_by({by})")
        };
        // Going down in steps starts at the top, as `rev` of the whole range does.
        let locals = self.locals.clone();
        // With `<=` there is a round more than there are characters.
        if test != BinOp::Le
            && let Some(code) = self.each_position(label, name, start, r, body, by, up)
        {
            self.locals = locals;
            return Some(code);
        }
        if test == BinOp::Lt
            && up
            && by == 1
            && let ExprKind::Int(first) = start.kind
            && let ExprKind::Op(length, args) = &r.kind
            && matches!(length.as_str(), "len" | "array.len")
            && let Some(code) = self.each_element(label, name, first as usize, &args[0], body)
        {
            self.locals = locals;
            return Some(code);
        }
        let limits = self.limits.len();
        self.limits.extend(self.limit(&c));
        let natural = up && self.natural(start);
        let rust =
            self.declare(name, Local { size, natural, declared: true, ..Local::new("", Mode::Own, ty) });
        let (mark, code) = self.looped(label, &[r], body, &[]);
        self.limits.truncate(limits);
        self.locals = locals;
        let rust = if uses(body, name) { rust } else { "_".to_string() };
        let vague = if typed { String::new() } else { self.mark(kind) };
        Some(format!("{mark}for {vague}{rust} in {range} {{\n{code}}}"))
    }

    /// `for (int i = 0; i < v.length; i++)` that reads of `v` only `v[i]`: the elements themselves,
    /// with their positions if those are used, too. Nothing can change `v` while the loop lends
    /// its elements; rustc says so where something would.
    fn each_element(
        &mut self,
        label: Option<&str>,
        name: &str,
        first: usize,
        over: &Expr,
        body: &[Stmt],
    ) -> Option<String> {
        if !matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array)
            || first > 9
            || !crate::infer::pure(over)
            || self.d.has(&Repair::ByIndex(over.id))
            || self.edited(body, over)
        {
            return None;
        }
        let mut seen = Elements { over, name, at: None, reads: 0, positions: 0, others: false };
        walk(body, &mut |e| seen.see(e), &mut |_| {});
        let Elements { at: Some(at), reads, positions, others: false, .. } = seen else { return None };
        // `T x = v[i];` names it.
        let named = match body.first().map(|s| &s.kind) {
            Some(StmtKind::Let { name: n, init: Some(init), .. })
                if moves::same_spot(init, &at) && !self.assigned(n) && self.reads.contains(n) =>
            {
                Some(n.clone())
            }
            _ => None,
        };
        let used = positions > reads;
        let ty = self.f.of(&at);
        let core = match &named {
            Some(n) => n.clone(),
            None => format!("{}#{}?", self.element_name(over, ty), path_key(&at)),
        };
        let body = if named.is_some() { &body[1..] } else { body };
        if named.is_some() && !used && first == 0 && reads == 1 {
            return Some(self.each(label, &core, over, body));
        }
        let position = used.then(|| {
            let ty = self.f.locals[&(self.method.clone(), name.to_string())];
            let l = Local { size: true, natural: true, declared: true, ..Local::new("", Mode::Own, ty) };
            self.declare(name, l)
        });
        Some(self.each_of(label, &core, ty, over, body, Some(Element { place: at, position, first })))
    }

    /// What to call an element of the list.
    fn element_name(&mut self, over: &Expr, ty: Ty) -> String {
        let list = match &over.kind {
            ExprKind::Local(n) => self.local_name(n),
            ExprKind::Field { name, .. } | ExprKind::Static { name, .. } => snake(name),
            _ => String::new(),
        };
        let one = match list.strip_suffix("ies") {
            Some(stem) if stem.len() > 1 => format!("{stem}y"),
            _ => match list.strip_suffix('s') {
                Some(stem) if stem.len() > 2 && !stem.ends_with(['a', 'i', 's', 'u']) => stem.to_string(),
                _ => String::new(),
            },
        };
        if !one.is_empty() && !one.contains('_') {
            return one;
        }
        match self.f.shape(ty) {
            Shape::Class(c) => return snake(&self.p.classes[c].short),
            Shape::List | Shape::Array => "row",
            Shape::Prim(Type::Char) => "c",
            Shape::Prim(Type::Bool) => "flag",
            Shape::Prim(_) => "x",
            Shape::Str => "text",
            _ => "item",
        }
        .to_string()
    }

    /// `for (int i = 0; i < v.length; i++)` where `i` only serves to read `v[i]`: the elements
    /// themselves, with their positions if those are used, too.
    #[allow(clippy::too_many_arguments)]
    fn each_position(
        &mut self,
        label: Option<&str>,
        name: &str,
        start: &Expr,
        bound: &Expr,
        body: &[Stmt],
        by: i64,
        up: bool,
    ) -> Option<String> {
        let ExprKind::Op(length, args) = &bound.kind else { return None };
        if self.holds_parts(args.first()?) {
            return None;
        }
        if !matches!(start.kind, ExprKind::Int(0)) || by != 1 || !up || length != "str.len" {
            return None;
        }
        let text = &args[0];
        let mut reads = 0;
        let mut others = 0;
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Op(op, a)
                    if op == "str.char_at"
                        && same_place(&a[0], text)
                        && matches!(&a[1].kind, ExprKind::Local(n) if n == name) =>
                {
                    reads += 1
                }
                ExprKind::Local(n) if n == name => others += 1,
                _ => {}
            },
            &mut |_| {},
        );
        if reads == 0 || !crate::infer::pure(text) || !self.steady(text, body) || self.edited(body, text) {
            return None;
        }
        let v = self.val(text, false);
        let v = self.solid(v, false);
        if self.f.wide(self.f.of(text)) && (others > reads || self.f.paired) {
            return None;
        }
        let ty = self.f.locals[&(self.method.clone(), name.to_string())];
        // `char c = s.charAt(i);` names it.
        let named = match body.first().map(|s| &s.kind) {
            Some(StmtKind::Let { name: c, init: Some(Expr { kind: ExprKind::Op(op, a), .. }), .. })
                if op == "str.char_at"
                    && matches!(&a[1].kind, ExprKind::Local(n) if n == name)
                    && same_place(&a[0], text) =>
            {
                Some(c.clone())
            }
            _ => None,
        };
        let mutable = named.as_ref().is_some_and(|c| self.assigned(c));
        let c = match &named {
            Some(c) => snake(c.split('#').next().unwrap_or(c)),
            None => "c".to_string(),
        };
        let c = self.free_name(&c);
        let char_ty = {
            let mut found = None;
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Op(op, _) = &e.kind
                        && op == "str.char_at"
                    {
                        found = Some(self.f.of(e));
                    }
                },
                &mut |_| {},
            );
            found?
        };
        let rust = self.declare(
            name,
            Local { size: true, natural: true, declared: true, ..Local::new("", Mode::Own, ty) },
        );
        self.chars.push((
            text.clone(),
            name.to_string(),
            Local { declared: true, ..Local::new(&c, Mode::Own, char_ty) },
        ));
        self.names_used.insert(c.clone());
        let (body, word) = if let Some(n) = &named {
            self.locals.insert(n.clone(), Local { declared: true, ..Local::new(&c, Mode::Own, char_ty) });
            (&body[1..], if mutable { "mut " } else { "" })
        } else {
            (body, "")
        };
        let (mark, code) = self.looped(label, &[start, bound], body, &[]);
        self.chars.pop();
        self.names_used.remove(&c);
        let from = tight(&v.code, v.prec, ATOM);
        Some(if others > reads {
            format!("{mark}for ({rust}, {word}{c}) in {from}.chars().enumerate() {{\n{code}}}")
        } else {
            format!("{mark}for {word}{c} in {from}.chars() {{\n{code}}}")
        })
    }

    /// Whether running `body` leaves the value of `e` as it is.
    pub fn steady(&self, e: &Expr, body: &[Stmt]) -> bool {
        // A quotient is not pure, since it can fail, but it is the same each time.
        fn calm(e: &Expr) -> bool {
            crate::infer::pure(e) || matches!(&e.kind, ExprKind::Binary { l, r, .. } if calm(l) && calm(r))
        }
        if !calm(e) {
            return false;
        }
        let mut ok = true;
        walk_expr(
            e,
            &mut |x| match &x.kind {
                ExprKind::Local(n) => ok &= !crate::specialize::assigns(body, n),
                ExprKind::Field { .. } => ok &= !self.changes(&Then::Body(body), x),
                ExprKind::Static { class, name } => {
                    let key = (class.clone(), name.clone());
                    let is_final =
                        self.p.statics.iter().any(|s| s.class == *class && s.name == *name && s.is_final);
                    ok &= is_final
                        || !self.calls_with(body, &|k| {
                            self.plan.assigns.get(k).is_some_and(|a| a.contains(&key))
                        }) && !assigns_static(body, &key);
                }
                ExprKind::Op(name, args) if matches!(name.as_str(), "len" | "is_empty" | "str.len") => {
                    let Some(t) = self.f.exprs[args[0].id as usize] else { return };
                    ok &= !self.resized(body, self.f.root(t.node));
                }
                // `setValue` puts another one there.
                ExprKind::Op(name, _) if name == "entry.value" => ok = false,
                ExprKind::Call { .. } => ok = false,
                _ => {}
            },
            &mut |_| {},
        );
        ok
    }

    /// Whether `body` itself changes the characters of the builder `text`.
    fn edited(&self, body: &[Stmt], text: &Expr) -> bool {
        let of = self.f.of(text);
        if *self.f.shape(of) != Shape::Builder {
            return false;
        }
        let mut found = false;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind
                    && name.starts_with("sb.")
                    && let Some(t) = args.first().and_then(|a| self.f.exprs[a.id as usize])
                {
                    found |= self.f.root(t.node) == self.f.root(of.node);
                }
            },
            &mut |_| {},
        );
        found
    }

    /// Whether running `body` can change how many elements a container of this kind has.
    pub fn resized(&self, body: &[Stmt], node: u32) -> bool {
        let mut found = false;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind
                    && crate::plan::resizes(name)
                    && let Some(t) = args.first().and_then(|a| self.f.exprs[a.id as usize])
                {
                    found |= self.f.root(t.node) == node;
                }
            },
            &mut |_| {},
        );
        found || self.calls_with(body, &|k| self.plan.resizes.get(k).is_some_and(|r| r.contains(&node)))
    }

    fn calls_with(&self, body: &[Stmt], test: &dyn Fn(&MethodKey) -> bool) -> bool {
        let mut found = false;
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Call { class, method, direct, .. } => {
                    if *direct {
                        found |= test(&(class.clone(), method.clone()));
                    } else {
                        found |= self
                            .p
                            .targets(class, method)
                            .iter()
                            .any(|(_, o)| test(&(o.clone(), method.clone())));
                    }
                }
                ExprKind::New { ctor, .. } => {
                    if let Type::Class(c, _) = &e.ty {
                        found |= test(&(c.clone(), ctor.clone()));
                    }
                }
                // What a function value does is not known here.
                ExprKind::Op(name, _) if name == "call" => found = true,
                _ => {}
            },
            &mut |_| {},
        );
        found
    }

    pub fn each(&mut self, label: Option<&str>, name: &str, over: &Expr, body: &[Stmt]) -> String {
        let ty = self.f.locals[&(self.method.clone(), name.to_string())];
        self.each_of(label, name, ty, over, body, None)
    }

    /// The same for a loop that counts, if it is given what an element is there.
    fn each_of(
        &mut self,
        label: Option<&str>,
        name: &str,
        ty: Ty,
        over: &Expr,
        body: &[Stmt],
        element: Option<Element>,
    ) -> String {
        let locals = self.locals.clone();
        let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
        // The position of what the loop has come to, if its body uses that.
        let counter = asks_position(body, name).then(|| self.free_name("i"));
        if let Some(i) = &counter {
            self.names_used.insert(i.clone());
            self.counters.insert(name.to_string(), i.clone());
        }
        let code = self.each_in(label, name, ty, over, body, element, counter.as_deref());
        if let Some(i) = &counter {
            self.names_used.remove(i);
        }
        self.locals = locals;
        self.leave(known);
        code
    }

    #[allow(clippy::too_many_arguments)]
    fn each_in(
        &mut self,
        label: Option<&str>,
        name: &str,
        ty: Ty,
        over: &Expr,
        body: &[Stmt],
        element: Option<Element>,
        counter: Option<&str>,
    ) -> String {
        if let ExprKind::Op(op, args) = &over.kind
            && op == "map.entries"
            && let Some(code) = self.each_entry(label, name, &args[0], over, body)
        {
            return code;
        }
        // An object in a pool is changed there: its place in the list is only read.
        let pooled = matches!(self.f.shape(ty), Shape::Class(c) if self.pooled(c));
        let write = !pooled && self.d.exclusive_locals.contains(&(self.method.clone(), name.to_string()));
        let list = matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array | Shape::Deque)
            && matches!(
                over.kind,
                ExprKind::Local(_)
                    | ExprKind::Field { .. }
                    | ExprKind::Static { .. }
                    | ExprKind::Index { .. }
            );
        if self.d.has(&Repair::ByIndex(over.id)) && list && element.is_none() {
            let v = self.container(over, false);
            let base = tight(&v.code, v.prec, ATOM);
            let at = counter.map_or_else(|| self.free_name("i"), str::to_string);
            let elem = self.f.arg(v.ty, 0);
            let copy = self.is_copy(elem);
            let own = copy || self.d.has(&Repair::Own(self.method.clone(), name.to_string()));
            if own {
                self.not_apart(elem);
            }
            let mode = if own {
                Mode::Own
            } else if self.f.null(elem) {
                Mode::Place
            } else if write {
                Mode::Mut
            } else {
                Mode::Ref
            };
            let rust = self
                .declare(name, Local { null: self.f.null(elem), declared: true, ..Local::new("", mode, ty) });
            self.names_used.insert(at.clone());
            let mark = if own { String::new() } else { self.local_mark(name, elem) };
            let (tag, code) = self.looped(label, &[over], body, &[]);
            if counter.is_none() {
                self.names_used.remove(&at);
            }
            let word = self.mut_word(name);
            let get = match mode {
                Mode::Own if copy => format!("{base}[{at}]"),
                Mode::Own => format!("{base}[{at}].clone()"),
                _ if write => format!("{mark}&mut {base}[{at}]"),
                _ => format!("{mark}&{base}[{at}]"),
            };
            return format!("{tag}for {at} in 0..{base}.len() {{\nlet {word}{rust} = {get};\n{code}}}");
        }
        if list && self.d.has(&Repair::Lift(over.id)) && element.is_none() {
            return self.each_lifted(label, name, over, body, counter);
        }
        let take = Repair::Take(self.method.clone(), name.to_string());
        if self.d.has(&take)
            && element.is_none()
            && let ExprKind::Local(l) = &over.kind
            && !self.is_copy(ty)
        {
            let v = self.container(over, false);
            if self.locals.get(l).is_some_and(|l| l.param.is_some() && !l.owned) {
                self.own_param(l);
            }
            let rust = self.declare(
                name,
                Local {
                    null: self.f.null(self.f.arg(v.ty, 0)),
                    declared: true,
                    ..Local::new("", Mode::Own, ty)
                },
            );
            let word = self.mut_word(name);
            let mark = self.sharing(ty).map(|r| self.mark(r)).unwrap_or_default();
            let (tag, code) = self.looped(label, &[over], body, &[]);
            let (shown, walked) = numbered(counter, 0, format!("{word}{rust}"), v.code, Mode::Own);
            return format!("{tag}for {shown} in {mark}{walked} {{\n{code}}}");
        }
        let items = self.items(over, write);
        let mark = if items.temp { String::new() } else { self.mark(Repair::ByIndex(over.id)) };
        let owned = self.assigned(name) || self.d.has(&Repair::Own(self.method.clone(), name.to_string()));
        let copy = self.is_copy(items.elem);
        let (pattern, mode) = if items.mode == Mode::Own {
            ("", Mode::Own)
        } else if copy && (!write || items.mode == Mode::Ref) {
            ("&", Mode::Own)
        } else if self.f.null(items.elem) {
            // The name is a loan of the whole `Option`, not an `Option` of a loan.
            ("", Mode::Place)
        } else {
            ("", items.mode)
        };
        // The loan of an element that can be missing is one of the `Option` itself, as of a field.
        let lent = mode == Mode::Ref && !items.strs && self.f.null(items.elem);
        let mut again = String::new();
        let item = matches!(over.kind, ExprKind::Local(_))
            && matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array | Shape::Deque);
        let rust = self.declare(
            name,
            Local {
                null: self.f.null(items.elem),
                declared: true,
                item,
                ..Local::new(
                    "",
                    if owned {
                        Mode::Own
                    } else if lent {
                        Mode::Place
                    } else {
                        mode
                    },
                    ty,
                )
            },
        );
        let word = self.mut_word(name);
        if owned && mode != Mode::Own {
            self.not_apart(items.elem);
            let how = if self.is_text(items.elem) { "to_string" } else { "clone" };
            again = format!("let {word}{rust} = {rust}.{how}();\n");
        }
        if let Some(e) = &element {
            self.aliases.push((e.place.clone(), self.locals[name].clone()));
        }
        let (tag, code) = self.looped(label, &[over], body, &[]);
        let inner_mark = if mode == Mode::Own {
            String::new()
        } else if element.is_none() && self.liftable(over, body) {
            self.mark(Repair::Lift(over.id))
        } else {
            self.local_mark(name, items.elem)
        };
        let used = element.is_some() || uses(body, name);
        let shown = if !used {
            "_".to_string()
        } else if again.is_empty() && !word.is_empty() && !pattern.is_empty() {
            again = format!("let mut {rust} = {rust};\n");
            format!("{pattern}{rust}")
        } else {
            format!("{pattern}{}{rust}", if again.is_empty() && mode == Mode::Own { word } else { "" })
        };
        // The items of a literal need no vector to be walked.
        let walked = match items.code.strip_prefix("vec!") {
            Some(literal) if super::expr::is_literal(over) => literal,
            _ => &items.code,
        };
        let (position, first) = element.map_or((None, 0), |e| (e.position, e.first));
        let position = position.as_deref().or(counter);
        let (shown, walked) = numbered(position, first, shown, walked.to_string(), items.mode);
        format!("{tag}for {shown} in {mark}{inner_mark}{walked} {{\n{again}{code}}}")
    }

    /// A copy of a value of the type is made: what changes has to be shared instead.
    fn not_apart(&mut self, t: Ty) {
        if !self.is_copy(t) && !self.is_value(t) {
            match self.sharing(t) {
                Some(r) => self.d.repair(r),
                None => {
                    self.error("a copy of something that changes".to_string());
                }
            }
        }
    }

    /// Whether the loop can take the list that it walks out of the field that holds it: running its
    /// body never comes back to that field, and always comes back to the loop.
    fn liftable(&self, over: &Expr, body: &[Stmt]) -> bool {
        let (place, holder) = match &over.kind {
            ExprKind::Field { obj, class, name } => ((class.clone(), name.clone()), Some(obj)),
            ExprKind::Static { class, name } => ((class.clone(), name.clone()), None),
            _ => return false,
        };
        let t = self.f.of(over);
        matches!(self.f.shape(t), Shape::List | Shape::Array | Shape::Deque)
            && !self.is_copy(t)
            && holder.is_none_or(|o| matches!(o.kind, ExprKind::This) || self.steady(o, body))
            && !self.built.contains_key(&place.1)
            && !self.plan.touches.touched(self.p, body, &place)
            && !leaves(body)
            && self.unseen_failures(body)
    }

    /// Whether the program catches a failure of the machine anywhere: an index, a division.
    pub fn catches_machine(&self) -> bool {
        self.failures.observed.values().any(|around| {
            ["ArrayIndex", "Index", "TextIndex", "Arithmetic"].iter().any(|k| {
                self.p.failures.get(*k).is_some_and(|c| crate::failures::observes(self.p, c, around))
            })
        })
    }

    /// Whether no failure that something catches leaves the statements.
    fn unseen_failures(&self, body: &[Stmt]) -> bool {
        let (values, panics) = self.leaving(body, &BTreeSet::new());
        values.is_empty() && panics.is_empty()
    }

    /// The loop over a field's list with the list out of the field meanwhile.
    fn each_lifted(
        &mut self,
        label: Option<&str>,
        name: &str,
        over: &Expr,
        body: &[Stmt],
        counter: Option<&str>,
    ) -> String {
        let write = self.d.exclusive_locals.contains(&(self.method.clone(), name.to_string()));
        let v = self.container(over, true);
        let (ExprKind::Field { name: field, .. } | ExprKind::Static { name: field, .. }) = &over.kind else {
            unreachable!("checked")
        };
        let lifted = self.free_name(&snake(field));
        self.names_used.insert(lifted.clone());
        let elem = self.f.arg(v.ty, 0);
        let owned = self.assigned(name) || self.d.has(&Repair::Own(self.method.clone(), name.to_string()));
        if owned {
            self.not_apart(elem);
        }
        let mode = match (owned, write) {
            (true, _) => Mode::Own,
            (_, true) => Mode::Mut,
            _ => Mode::Ref,
        };
        let null = self.f.null(elem);
        let ty = self.f.locals[&(self.method.clone(), name.to_string())];
        let rust = self.declare(name, Local { null, declared: true, ..Local::new("", mode, ty) });
        let mark = if owned { String::new() } else { self.local_mark(name, elem) };
        let word = self.mut_word(name);
        if owned {
            self.not_apart(elem);
        }
        let again = if owned { format!("let {word}{rust} = {rust}.clone();\n") } else { String::new() };
        let (tag, code) = self.looped(label, &[over], body, &[]);
        let (word, lend) = if write { ("mut ", "&mut ") } else { ("", "&") };
        let (shown, walked) = numbered(counter, 0, rust, format!("{lend}{lifted}"), mode);
        format!(
            "let {word}{lifted} = std::mem::take(&mut {});\n{tag}for {shown} in {mark}{walked} {{\n{again}{code}}}\n{} = {lifted};",
            v.code, v.code
        )
    }

    /// A loop over a map's entries that uses only their keys and values.
    fn each_entry(
        &mut self,
        label: Option<&str>,
        name: &str,
        map: &Expr,
        over: &Expr,
        body: &[Stmt],
    ) -> Option<String> {
        let mut parts = 0;
        let mut all = 0;
        let mut names: [Option<String>; 2] = [None, None];
        let mut sets = false;
        let mut used = [false, false];
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Op(op, args)
                    if matches!(op.as_str(), "entry.key" | "entry.value" | "entry.set")
                        && matches!(&args[0].kind, ExprKind::Local(n) if n == name) =>
                {
                    parts += 1;
                    sets |= op == "entry.set";
                    used[usize::from(op != "entry.key")] = true;
                }
                ExprKind::Local(n) if n == name => all += 1,
                _ => {}
            },
            &mut |s| {
                if let StmtKind::Let {
                    name: x, init: Some(Expr { kind: ExprKind::Op(op, args), .. }), ..
                } = &s.kind
                    && (op == "entry.key" || op == "entry.value")
                    && matches!(&args[0].kind, ExprKind::Local(n) if n == name)
                {
                    names[usize::from(op == "entry.value")]
                        .get_or_insert(snake(x.split('#').next().unwrap_or(x)));
                }
            },
        );
        if parts != all {
            return None;
        }
        let write = sets || self.d.exclusive_locals.contains(&(self.method.clone(), format!("{name}.value")));
        let mut m = self.container(map, write);
        if let Some(fields) = self.document_items(over) {
            m.code = fields.code;
        }
        let base = tight(&m.code, m.prec, ATOM);
        let [kt, vt] = [self.f.arg(m.ty, 0), self.f.arg(m.ty, 1)];
        let part = |g: &mut Self, i: usize, t: Ty, base: &str| -> Local {
            let word = names[i].clone().unwrap_or_else(|| base.to_string());
            let rust = g.free_name(&word);
            let copy = g.is_copy(t);
            let mode = if copy {
                Mode::Own
            } else if i == 1 && write {
                Mode::Mut
            } else {
                Mode::Ref
            };
            g.names_used.insert(rust.clone());
            Local { null: g.f.null(t), declared: true, ..Local::new(&rust, mode, t) }
        };
        let k = part(self, 0, kt, "key");
        let mut v = part(self, 1, vt, "value");
        let shown = |used: bool, l: &Local, copied: bool| {
            if !used {
                "_".to_string()
            } else if copied {
                format!("&{}", l.rust)
            } else {
                l.rust.clone()
            }
        };
        let own = m.mode == Mode::Own;
        let pattern_k = shown(used[0], &k, k.mode == Mode::Own && !own);
        let pattern_v = shown(used[1], &v, v.mode == Mode::Own && !write && !own);
        if v.mode == Mode::Own && write {
            v.rust = format!("*{}", v.rust);
        }
        let (kn, vn) = (k.rust.clone(), v.rust.trim_start_matches('*').to_string());
        let entry = Local { entry: Some((Box::new(k), Box::new(v))), ..Local::new("", Mode::Own, m.ty) };
        self.locals.insert(name.to_string(), entry);
        let mark = self.mark(Repair::ByIndex(over.id));
        let (tag, code) = self.looped(label, &[over], body, &[]);
        self.names_used.remove(&kn);
        self.names_used.remove(&vn);
        let by_copy = self.d.has(&Repair::ByIndex(over.id));
        let source = match m.mode {
            Mode::Own => m.code.clone(),
            _ if by_copy => format!("&{base}.clone()"),
            _ if write && self.map_kind(m.ty) == MapKind::Linked => format!("{base}.iter_mut()"),
            Mode::Place if write => format!("&mut {base}"),
            Mode::Place => format!("&{base}"),
            _ => m.code.clone(),
        };
        // Only one side is used: the map's own view of it.
        if source.starts_with('&') && !write && used[0] != used[1] {
            let (view, l) = if used[0] { ("keys", pattern_k) } else { ("values", pattern_v) };
            return Some(format!(
                "{tag}for {l} in {mark}{}.{view}() {{\n{code}}}",
                source.trim_start_matches('&')
            ));
        }
        Some(format!("{tag}for ({pattern_k}, {pattern_v}) in {mark}{source} {{\n{code}}}"))
    }

    // ---- failures

    fn try_(
        &mut self,
        resources: &[Resource],
        body: &[Stmt],
        catches: &[Catch],
        last: &[Stmt],
        tail: &Tail,
    ) -> String {
        if !resources.is_empty() {
            return self.resources(resources, body, catches, last, tail);
        }
        if !last.is_empty() {
            // Whatever happens inside, `last` runs after it.
            let inner = [Stmt {
                line: self.line,
                kind: StmtKind::Try {
                    resources: Vec::new(),
                    body: body.to_vec(),
                    catches: catches.to_vec(),
                    last: Vec::new(),
                },
            }];
            let inner: &[Stmt] = if catches.is_empty() { body } else { &inner };
            return self.finally(inner, last, tail);
        }
        if catches.is_empty() {
            return self.block(body, tail);
        }
        let classes: BTreeSet<String> = catches.iter().flat_map(|c| c.classes.iter().cloned()).collect();
        let (raised, panics) = self.leaving(body, &classes);
        if raised.is_empty() && panics.is_empty() {
            // Nothing in it fails in a way that is caught here.
            let code = self.block(body, tail);
            return format!("{{\n{code}}}");
        }
        self.helpers.insert("Error");
        let mut left: BTreeSet<String> = raised.union(&panics).cloned().collect();
        for k in &left {
            self.kinds.insert(k.clone());
        }
        let (subject, mut done) = if panics.is_empty() {
            let label = self.fresh_label("attempt");
            let around = Around::Block { label: label.clone(), catches: classes };
            let (code, given) = self.attempted(body, around, tail);
            let wrapped = given.done == "Ok(value) => Ok(value),\n";
            if let Some((call, done)) = first_only(&code, &label, !given.returned, wrapped) {
                (call, done)
            } else {
                (format!("'{label}: {{\n{code}}}: {}", given.ty), given.done)
            }
        } else {
            self.guarded(body, classes, &panics, tail)
        };
        // The arms: which failure, then what to do.
        let mut arms = String::new();
        for c in catches {
            let mine: Vec<String> =
                left.iter().filter(|k| c.classes.iter().any(|x| self.p.extends(k, x))).cloned().collect();
            if mine.is_empty() {
                continue;
            }
            left.retain(|k| !mine.contains(k));
            let ty = self.f.locals[&(self.method.clone(), c.name.clone())];
            let locals = self.locals.clone();
            let rust = self.declare(&c.name, Local { declared: true, ..Local::new("", Mode::Own, ty) });
            let handler = self.block(&c.body, tail);
            self.locals = locals;
            let used = mentions(&handler, &rust);
            let kinds: Vec<String> = mine.iter().map(|k| self.kind_pattern(k)).collect();
            let kinds = kinds.join(" | ");
            let word = self.mut_word(&c.name);
            let pattern = match (left.is_empty(), used) {
                (true, true) => format!("Err({word}{rust})"),
                (true, false) => "Err(_)".to_string(),
                (false, true) => format!("Err({word}{rust}) if matches!({rust}.kind, {kinds})"),
                (false, false) => format!("Err(Error {{ kind: {kinds}, .. }})"),
            };
            arms.push_str(&format!("{pattern} => {{\n{handler}}}\n"));
        }
        if !left.is_empty() {
            let fate = self.fate_of(&left);
            let again = self.raise("e".to_string(), None, fate, false);
            arms.push_str(&format!("Err(e) => {{ {again} }}\n"));
        }
        if done == "Ok(()) => {}\n" && subject.starts_with("guard(") {
            done = "Ok(_) => {}\n".into();
        }
        // Where only a failure asks for something to be done.
        let one = matches!(done.as_str(), "Ok(_) => {}\n" | "Ok(()) => {}\n")
            && left.is_empty()
            && !arms.contains(" if matches!")
            && !arms.contains("kind: ");
        let handled = |of: &str| match arms.split_once(" => ") {
            Some((pattern, handler)) if one => format!("if let {pattern} = {of} {handler}"),
            _ => format!("match {of} {{\n{done}{arms}}}"),
        };
        // A block with a label needs its type said.
        if let Some(rest) = subject.strip_prefix('\'') {
            let (code, ty) = rest.rsplit_once("}: ").expect("written above");
            let name = self.free_name("outcome");
            return format!("let {name}: {ty} = '{code}}};\n{}", handled(&name));
        }
        handled(&subject)
    }

    /// `last` runs after `inner`, whatever happens in there.
    fn finally(&mut self, inner: &[Stmt], last: &[Stmt], tail: &Tail) -> String {
        // A resource is closed: a failure of that goes into the one that was there before it.
        let closing = matches!(last, [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(n, _), .. }), .. }] if n == "close");
        let last = &self.closing(last);
        let catches = if crate::failures::shows(last) {
            BTreeSet::from([crate::failures::ANY.to_string()])
        } else {
            BTreeSet::new()
        };
        let (raised, panics) = self.leaving(inner, &catches);
        let quiet = raised.is_empty() && panics.is_empty();
        // Every way through gives a value: `last` runs once it is there.
        if quiet
            && matches!(tail, Tail::Return)
            && let Ret::Value(ty) = self.ret
            && let Some(inner) = giving(inner)
            && !diverges(last)
        {
            let label = self.fresh_label("value");
            self.yields.push((label.clone(), false, ty, self.around.len()));
            let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
            let code = self.block(&inner, &Tail::Yield(ty));
            let used = self.yields.pop().is_some_and(|y| y.1);
            self.leave(Known { narrow, aliases });
            self.locals = locals;
            let name = self.free_name("result");
            self.names_used.insert(name.clone());
            let shown = self.ty(ty);
            let after = self.block(last, &Tail::None);
            let code = if used { format!("'{label}: {{\n{code}}}") } else { peel(&code) };
            let gives = self.leave_with(&name, true);
            return format!("let {name}: {shown} = {code};\n{after}{gives}");
        }
        if quiet {
            self.around.push(Around::Finally(last.to_vec()));
            let code = self.block(inner, &Tail::None);
            self.around.pop();
            let after = if diverges(inner) { String::new() } else { self.block(last, &Tail::None) };
            return format!("{code}{after}");
        }
        self.helpers.insert("Error");
        let mut left: BTreeSet<String> = raised.union(&panics).cloned().collect();
        for k in &left {
            self.kinds.insert(k.clone());
        }
        let catches = if catches.is_empty() { left.clone() } else { catches };
        let (ty, subject, done) = if panics.is_empty() {
            let label = self.fresh_label("attempt");
            self.around.push(Around::Finally(last.to_vec()));
            let around = Around::Block { label: label.clone(), catches };
            let code = self.scoped(inner, around).0;
            self.around.pop();
            let (end, done) = if diverges(inner) {
                ("", "Ok(()) => unreachable!(),\n")
            } else {
                ("Ok(())\n", "Ok(()) => {}\n")
            };
            ("Result<(), Error>".to_string(), format!("'{label}: {{\n{code}{end}}}"), done.to_string())
        } else {
            let (subject, done) = self.guarded(inner, catches, &panics, tail);
            (String::new(), subject, done)
        };
        let name = self.free_name("outcome");
        self.names_used.insert(name.clone());
        let any = BTreeSet::from([crate::failures::ANY.to_string()]);
        let (closed, panics) = if closing { self.leaving(last, &any) } else { Default::default() };
        if !(closed.is_empty() && panics.is_empty()) {
            let end = if panics.is_empty() {
                let label = self.fresh_label("attempt");
                let around = Around::Block { label: label.clone(), catches: any };
                let (code, given) = self.attempted(last, around, &Tail::None);
                let whole = format!("attempt!('{label}, ");
                match code.strip_prefix(&whole).and_then(|c| c.strip_suffix(");\nOk(())\n")) {
                    Some(call) if !call.contains(&label) => format!("let closed = {call};\n"),
                    _ => format!("let closed: {} = '{label}: {{\n{code}}};\n", given.ty),
                }
            } else {
                format!("let closed = {};\n", self.guarded(last, any, &panics, &Tail::None).0)
            };
            self.names_used.remove(&name);
            left.extend(closed);
            left.extend(panics);
            for k in &left {
                self.kinds.insert(k.clone());
            }
            let fate = self.fate_of(&left);
            let error = self.raise("failure".to_string(), None, fate, false);
            let both = if self.asks("exc.suppressed") {
                self.helpers.insert("with_closed");
                format!("with_closed({name}, closed)")
            } else {
                format!("{name}.and_then(|done| closed.map(|()| done))")
            };
            let typed = if ty.is_empty() { ty } else { format!(": {ty}") };
            return format!(
                "let {name}{typed} = {subject};\n{end}match {both} {{\n{done}Err(failure) => {{ {error} }}\n}}"
            );
        }
        let after = self.block(last, &Tail::None);
        self.names_used.remove(&name);
        let typed = if ty.is_empty() { ty } else { format!(": {ty}") };
        let start = format!("let {name}{typed} = {subject};\n{after}");
        if diverges(last) {
            return start.replacen("let outcome", "let _outcome", 1);
        }
        let fate = self.fate_of(&left);
        let error = self.raise("failure".to_string(), None, fate, false);
        if done == "Ok(()) => {}\n" {
            return format!("{start}if let Err(failure) = {name} {{\n{error}\n}}\n");
        }
        if done == "Ok(()) => unreachable!(),\n" {
            return format!("{start}let Err(failure) = {name} else {{ unreachable!() }};\n{error}\n");
        }
        format!("{start}match {name} {{\n{done}Err(failure) => {{ {error} }}\n}}")
    }

    /// The steps that `last` is: a resource that is missing is not closed.
    fn closing(&self, last: &[Stmt]) -> Vec<Stmt> {
        let [Stmt { line, kind: StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) }] = last else {
            return last.to_vec();
        };
        if name != "close" {
            return last.to_vec();
        }
        let close = Stmt { line: *line, kind: StmtKind::Expr(args[0].clone()) };
        match args.get(1) {
            Some(Expr { kind: ExprKind::Binary { l, .. }, .. }) if !self.f.null(self.f.of(l)) => vec![close],
            Some(there) => {
                let kind = StmtKind::If { c: there.clone(), t: vec![close], e: Vec::new() };
                vec![Stmt { line: *line, kind }]
            }
            None => vec![close],
        }
    }

    /// Statements inside of `around`, and `around` as they leave it.
    fn scoped(&mut self, body: &[Stmt], around: Around) -> (String, Around) {
        let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        self.around.push(around);
        let code = self.stmts(body, &Tail::None);
        let around = self.around.pop().expect("pushed above");
        self.leave(Known { narrow, aliases });
        self.locals = locals;
        (code, around)
    }

    /// The body of a `try` that gives a `Result`, whose last `return` gives its value through it.
    fn attempted(&mut self, body: &[Stmt], around: Around, tail: &Tail) -> (String, Given) {
        let value = matches!(tail, Tail::Return) && matches!(self.ret, Ret::Value(_) | Ret::Lent(_));
        let yields = if let Tail::Yield(t) = tail { Some(*t) } else { None };
        let (body_, returned) = match body.split_last() {
            Some((Stmt { kind: StmtKind::Return(Some(e)), .. }, rest)) if value => (rest, Some(e)),
            Some((Stmt { kind: StmtKind::Yield(e), .. }, rest)) if yields.is_some() => (rest, Some(e)),
            _ => (body, None),
        };
        let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
        self.around.push(around);
        let mut code = self.stmts(body_, &Tail::None);
        if let Some(e) = returned {
            let outer = std::mem::take(&mut self.pre);
            let v = match yields {
                Some(t) => {
                    self.top = true;
                    let v = self.own(e, t);
                    self.top = false;
                    v
                }
                None => self.ret_value(e),
            };
            let pre = std::mem::replace(&mut self.pre, outer);
            code.push_str(&format!("{pre}Ok({v})\n"));
        } else if !diverges(body_) {
            code.push_str("Ok(())\n");
        }
        self.around.pop();
        self.leave(Known { narrow, aliases });
        self.locals = locals;
        let ty = match (returned, yields) {
            (Some(_), Some(t)) => self.ty(t),
            (Some(_), None) => self.ret_type(),
            _ => "()".to_string(),
        };
        let done = if returned.is_some() {
            let v = if yields.is_none() { self.leave_with("value", true) } else { "value".to_string() };
            if v.contains('\n') {
                format!("Ok(value) => {{\n{v}\n}}\n")
            } else {
                format!("Ok(value) => {v},\n")
            }
        } else if diverges(body_) {
            "Ok(()) => unreachable!(),\n".to_string()
        } else {
            "Ok(()) => {}\n".to_string()
        };
        (code, Given { ty: format!("Result<{ty}, Error>"), done, returned: returned.is_some() })
    }

    /// What the function that is being written returns.
    fn ret_type(&mut self) -> String {
        match self.ret {
            Ret::Value(t) => self.ty(t),
            Ret::Lent(t) => {
                let write = self.d.mutable_returns.contains(&self.group);
                self.param_ty(t, write)
            }
            Ret::Ordering => "Ordering".to_string(),
            _ => "()".to_string(),
        }
    }

    /// The body of a `try` where a panic is caught, too, and what follows if nothing failed.
    fn guarded(
        &mut self,
        body: &[Stmt],
        catches: BTreeSet<String>,
        panics: &BTreeSet<String>,
        tail: &Tail,
    ) -> (String, String) {
        self.guards = true;
        self.helpers.insert("guard");
        let kinds = self.guard_kinds(panics);
        let closure =
            |ty: &str, code: &str| format!("guard(&[{kinds}], || -> Result<{ty}, Error> {{\n{code}}})");
        let ends = matches!(tail, Tail::Yield(_))
            && matches!(body.last(), Some(Stmt { kind: StmtKind::Yield(_), .. }));
        let returns = returns_value(body);
        if ends || returns && diverges(body) {
            let around = Around::Closure { catches, exits: Exits::Value };
            if ends
                || matches!(tail, Tail::Return)
                    && matches!(body.last(), Some(Stmt { kind: StmtKind::Return(_), .. }))
            {
                let (code, given) = self.attempted(body, around, tail);
                let ty = given.ty.trim_start_matches("Result<").trim_end_matches(", Error>").to_string();
                return (closure(&ty, &code), given.done);
            }
            let code = self.scoped(body, around).0;
            let v = self.leave_with("value", matches!(tail, Tail::Return));
            return (closure(&self.ret_type(), &code), format!("Ok(value) => {{ {v} }}\n"));
        }
        if returns {
            let around = Around::Closure { catches, exits: Exits::Some };
            let code = self.scoped(body, around).0;
            let v = self.leave_with("value", false);
            let ty = self.ret_type();
            return (
                closure(&format!("Option<{ty}>"), &format!("{code}Ok(None)\n")),
                format!("Ok(Some(value)) => {{ {v} }}\nOk(None) => {{}}\n"),
            );
        }
        let (code, around) = self.scoped(body, Around::Closure { catches, exits: Exits::Jumps(Vec::new()) });
        let Around::Closure { exits: Exits::Jumps(jumps), .. } = around else { unreachable!("pushed above") };
        if jumps.is_empty() {
            return if diverges(body) {
                (closure("()", &code), "Ok(()) => unreachable!(),\n".into())
            } else {
                (closure("()", &format!("{code}Ok(())\n")), "Ok(()) => {}\n".into())
            };
        }
        let mut done = String::new();
        let falls = !diverges(body);
        for (i, exit) in jumps.iter().enumerate() {
            let code = match exit {
                Exit::Return => self.leave_with("", false),
                Exit::Jump(label, again) => self.jump(label.as_deref(), *again),
            };
            let n = if !falls && i + 1 == jumps.len() { "_".to_string() } else { (i + 1).to_string() };
            done.push_str(&format!("Ok({n}) => {{ {code} }}\n"));
        }
        if falls {
            done.push_str("Ok(_) => {}\n");
        }
        (closure("u8", &format!("{code}{}", if falls { "Ok(0)\n" } else { "" })), done)
    }

    /// How a guard knows the panics that Rust's own code raises, by what they begin with.
    fn guard_kinds(&mut self, panics: &BTreeSet<String>) -> String {
        let mut out = Vec::new();
        let mut known = |g: &mut Self, start: &str, class: &str| {
            let kind = g.kind_variant(class);
            out.push(format!("(\"{start}\", ErrorKind::{kind})"));
        };
        let bare = |g: &Self, class: &String| panics.contains(class) && g.failures.bare.contains(class);
        if let Some(class) = self.bare_index().filter(|c| bare(self, c)) {
            known(self, "index", &class);
        }
        let class = self.failure_class("Arithmetic");
        if bare(self, &class) {
            known(self, "attempt", &class);
        }
        let class = self.failure_class("Null");
        if bare(self, &class) {
            known(self, "called `Option", &class);
            if self.is_told(&class) {
                known(self, "Cannot ", &class);
            }
        }
        out.join(", ")
    }

    /// The failures that leave `body` as values and as panics, of those that `catches` or
    /// something further out can see.
    fn leaving(&self, body: &[Stmt], catches: &BTreeSet<String>) -> (BTreeSet<String>, BTreeSet<String>) {
        let group = |k: &MethodKey| self.group_of(k);
        let it = crate::failures::Program { p: self.p, f: self.f, group: &group };
        let mut around = self.catches().1;
        around.extend(catches.iter().cloned());
        crate::failures::leaving(&it, &self.failures, &self.method, body, &|class| {
            crate::failures::observes(self.p, class, &around)
        })
    }

    /// `try (R r = ..) { .. }`: the resource is closed after the body, however that ends.
    fn resources(
        &mut self,
        resources: &[Resource],
        body: &[Stmt],
        catches: &[Catch],
        last: &[Stmt],
        tail: &Tail,
    ) -> String {
        let (first, more) = resources.split_first().expect("asked with one");
        let line = self.line;
        let s = |kind| Stmt { line, kind };
        let inner = if more.is_empty() {
            body.to_vec()
        } else {
            vec![s(StmtKind::Try {
                resources: more.to_vec(),
                body: body.to_vec(),
                catches: Vec::new(),
                last: Vec::new(),
            })]
        };
        let close = match &first.close.kind {
            ExprKind::Op(name, _) if name == "close" => first.close.clone(),
            _ => {
                let op = ExprKind::Op("close".into(), vec![first.close.clone()]);
                Expr { id: 0, ty: Type::Void, line, kind: op }
            }
        };
        let close = s(StmtKind::Expr(close));
        let whole = vec![
            s(StmtKind::Let {
                name: first.name.clone(),
                ty: first.ty.clone(),
                init: Some(first.init.clone()),
            }),
            s(StmtKind::Try { resources: Vec::new(), body: inner, catches: Vec::new(), last: vec![close] }),
        ];
        if catches.is_empty() && last.is_empty() {
            let code = self.block(&whole, tail);
            return format!("{{\n{code}}}");
        }
        self.try_(&[], &whole, catches, last, tail)
    }

    // ---- matches

    pub fn match_value(&mut self, _e: &Expr, subject: &Expr, arms: &[Arm], ty: Ty) -> String {
        let label = self.fresh_label("value");
        self.yields.push((label, false, ty, self.around.len()));
        let code = self.match_(subject, arms, &Tail::Yield(ty), true);
        self.yields.pop();
        code
    }

    fn match_(&mut self, subject: &Expr, arms: &[Arm], tail: &Tail, value: bool) -> String {
        let on = self.f.of(subject);
        let has_null = arms.iter().any(|a| a.pats.iter().any(|p| matches!(p, Pat::Null)));
        let mut pre = String::new();
        let v = self.val(subject, false);
        let v = if has_null { v } else { self.solid(v, false) };
        let class = match self.f.shape(on) {
            Shape::Class(c) => Some(c.clone()),
            _ => None,
        };
        // Patterns on classes read the object where it is: give it a name if it has none.
        let mut subject_local = match &subject.kind {
            ExprKind::Local(n) => self.narrow.get(n).or(self.locals.get(n)).cloned(),
            _ => None,
        };
        let whole = class.as_ref().is_some_and(|c| self.family(c).form == Form::Flat || self.pooled(c));
        let binds = arms.iter().flat_map(|a| &a.pats).any(|p| match p {
            Pat::Type { bind, .. } => bind.is_some(),
            Pat::Record { .. } => whole,
            _ => false,
        });
        let mut v = v;
        if class.is_some() && binds && subject_local.is_none() {
            let name = self.free_name("subject");
            self.names_used.insert(name.clone());
            let copy = self.is_copy(v.ty);
            let code = if copy || v.mode == Mode::Own { v.code.clone() } else { self.adapt_ref(&v, v.null) };
            pre = format!("let {name} = {code};\n");
            let mode = if copy || v.mode == Mode::Own { Mode::Own } else { Mode::Ref };
            let l = Local { null: v.null, declared: true, ..Local::new(&name, mode, v.ty) };
            v = self.local_val(&l);
            subject_local = Some(l);
        }
        let base = tight(&v.code, v.prec, ATOM);
        let form = class.as_ref().map(|c| self.family(c).form);
        let single = class.as_ref().is_some_and(|c| self.family(c).members.len() < 2);
        let object = match &class {
            Some(c) if self.pooled(c) => {
                let name = self.type_name(c);
                let pool = self.pool(&name);
                self.world(1);
                Self::slot(&pool, &v.code, v.prec)
            }
            _ => base.clone(),
        };
        let text = match (&class, form) {
            (Some(_), Some(Form::Constants)) => v.code.clone(),
            (Some(_), Some(Form::Flat)) if !has_null => format!("{object}.kind"),
            (Some(_), _) if has_null => self.adapt_ref(&v, true),
            (Some(_), _) if v.mode == Mode::Ref || v.mode == Mode::Mut => format!("*{base}"),
            (Some(_), _) => object.clone(),
            _ if self.is_text(on) => {
                if v.null {
                    self.adapt_ref(&v, true)
                } else if v.mode == Mode::Place && !self.is_copy(v.ty)
                    || v.mode == Mode::Own && !self.is_copy(v.ty)
                    || subject_local.as_ref().is_some_and(|l| l.item && self.f.dynamic(l.ty))
                {
                    format!("{base}.as_str()")
                } else {
                    v.code.clone()
                }
            }
            _ => v.code.clone(),
        };
        let _ = single;
        let mut covered: BTreeSet<String> = BTreeSet::new();
        let everything: BTreeSet<String> = match (&class, form) {
            (Some(c), Some(Form::Constants)) => {
                let family = self.family(c).classes.clone();
                family
                    .iter()
                    .flat_map(|c| self.p.classes[c].constants.iter().map(|k| k.name.clone()))
                    .collect()
            }
            (Some(c), _) => self.family(c).members.iter().cloned().collect(),
            _ => BTreeSet::new(),
        };
        let mut code = String::new();
        let mut open = true;
        // Nothing is matched by an arm that came before.
        let mut missing = false;
        // The default takes what no other arm does, wherever it is written.
        let is_default = |a: &Arm| a.pats.iter().any(|p| matches!(p, Pat::Default));
        let (last, first): (Vec<&Arm>, Vec<&Arm>) = arms.iter().partition(|a| is_default(a));
        for a in first.into_iter().chain(last) {
            let default = is_default(a);
            if default && !everything.is_empty() && covered.is_superset(&everything) && a.guard.is_none() {
                continue;
            }
            let locals = self.locals.clone();
            let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
            if let ExprKind::Local(n) = &subject.kind
                && !has_null
                && !self.narrow.contains_key(n)
                && let Some(l) = self.locals.get(n).cloned()
                && l.null
            {
                // Matched, so there.
                let solid = self.solid_local(n, &l);
                self.narrow.insert(n.clone(), solid);
            }
            let mut pats = Vec::new();
            let deeper = std::mem::take(&mut self.deeper);
            for p in &a.pats {
                let mut text = self.pattern(
                    p,
                    v.ty,
                    &Matched {
                        local: subject_local.clone(),
                        null: has_null,
                        body: &a.body,
                        guard: a.guard.as_ref(),
                    },
                    &mut covered,
                    a.guard.is_none(),
                );
                if text == "Some(_)" && missing {
                    text = "_".into();
                }
                missing |= text == "None" && a.guard.is_none();
                pats.push(text);
            }
            let mut tests = std::mem::replace(&mut self.deeper, deeper);
            if !tests.is_empty() && pats.len() > 1 {
                self.error("several patterns that look behind a pointer");
            }
            if pats.iter().any(|p| p == "_") {
                pats = vec!["_".to_string()];
                open = open && a.guard.is_some();
            }
            if let Some(g) = &a.guard {
                let (code, prec) = self.prim(g);
                tests.push(if tests.is_empty() { code } else { tight(&code, prec, 45) });
            }
            let guard = if tests.is_empty() { String::new() } else { format!(" if {}", tests.join(" && ")) };
            if value && let Some(y) = self.yields.last_mut() {
                y.1 = false;
            }
            let body = self.block(&a.body, tail);
            self.locals = locals;
            self.leave(known);
            let early = value && self.yields.last().is_some_and(|y| y.1);
            let body = if early {
                let label = self.yields.last().expect("checked").0.clone();
                format!("'{label}: {{\n{body}}}")
            } else {
                body.trim_end().to_string()
            };
            let one = !body.contains('\n') && !body.contains(';') && !body.is_empty() || early;
            if one {
                code.push_str(&format!("{}{guard} => {body},\n", pats.join(" | ")));
            } else {
                code.push_str(&format!("{}{guard} => {{\n{body}\n}}\n", pats.join(" | ")));
            }
        }
        let all = !everything.is_empty() && covered.is_superset(&everything);
        if open && !all {
            let exhaustive = value
                || match tail {
                    Tail::None | Tail::Assign(_) => false,
                    Tail::Return => !matches!(self.ret, Ret::Nothing | Ret::Made),
                    Tail::Yield(_) => true,
                };
            if exhaustive {
                code.push_str("_ => unreachable!(),\n");
            } else {
                // The program goes on after the match, which can be the end of the function.
                let end = self.block(&[], tail);
                code.push_str(&format!("_ => {{{}}}\n", end.trim_end()));
            }
        }
        if pre.is_empty() {
            format!("match {text} {{\n{code}}}")
        } else if value {
            format!("{{\n{pre}match {text} {{\n{code}}}\n}}")
        } else {
            format!("{pre}match {text} {{\n{code}}}")
        }
    }

    fn solid_local(&mut self, _n: &str, l: &Local) -> Local {
        let v = self.local_val(l);
        let v = self.solid(v, false);
        Local {
            rust: v.code,
            mode: if v.mode == Mode::Place { Mode::Own } else { v.mode },
            null: false,
            ..l.clone()
        }
    }

    fn pattern(
        &mut self,
        p: &Pat,
        on: Ty,
        m: &Matched,
        covered: &mut BTreeSet<String>,
        sure: bool,
    ) -> String {
        let some = |s: String| if m.null { format!("Some({s})") } else { s };
        // The object in the `Option` is lent.
        let lent = m.null && !self.is_copy(on);
        let object = |s: String| some(if lent && s != "_" { format!("&{s}") } else { s });
        match p {
            Pat::Default => "_".to_string(),
            Pat::Null => "None".to_string(),
            Pat::Const(e) => {
                if let ExprKind::Enum { name, .. } = &e.kind
                    && sure
                {
                    covered.insert(name.clone());
                }
                let v = self.val(e, false);
                some(v.code)
            }
            Pat::Type { class, bind } => {
                let Type::Class(c, _) = class else {
                    if let (Some(n), Some(l)) = (bind, &m.local) {
                        let l = if m.null { self.solid_local(n, l) } else { l.clone() };
                        self.locals.insert(n.clone(), Local { declared: true, ..l });
                    }
                    return some("_".to_string());
                };
                let members = self.members_of(c);
                if sure {
                    covered.extend(members.iter().cloned());
                }
                if members.is_empty() {
                    return some("_ if false".to_string());
                }
                let form = self.family(c).form;
                if let Some(n) = bind {
                    let still = members.len() == 1 && {
                        let written = |f: &(String, String)| self.plan.written_fields.contains(f);
                        !self
                            .plan
                            .held(self.p, &members[0])
                            .iter()
                            .any(|f| written(f) && field_used(n, &f.1, m))
                    };
                    if form == Form::Enum && still && self.only_fields(n, m) {
                        let (pattern, fields) = self.taken_apart(&members[0], &|name| field_used(n, name, m));
                        let l = Local { fields: Some(fields), ..Local::new("", Mode::Ref, on) };
                        self.locals.insert(n.clone(), l);
                        return object(pattern);
                    }
                    let mut whole = None;
                    let mut fields = None;
                    let class = if let [one] = &members[..] { one } else { c };
                    let held = self.held_still(class);
                    if form == Form::Flat && held.iter().any(|(_, f)| field_used(n, f, m)) {
                        let used = |f: &str| held.iter().any(|(_, h)| h == f) && field_used(n, f, m);
                        let (pattern, found) = self.taken_apart(class, &used);
                        (whole, fields) = (Some(pattern), Some(found));
                    }
                    if let Some(l) = &m.local {
                        let l = if m.null { self.solid_local(n, l) } else { l.clone() };
                        self.locals.insert(n.clone(), Local { declared: true, fields, ..l });
                    }
                    if let Some(whole) = whole {
                        return some(self.with_kind(c, whole, m.null));
                    }
                }
                if self.family(c).members.len() < 2 {
                    return some("_".to_string());
                }
                let pattern = self.pattern_of(&members);
                some(self.with_kind(c, pattern, m.null))
            }
            Pat::Record { class, fields, subs } => {
                let Type::Class(c, _) = class else { return "_".to_string() };
                if sure && subs.iter().all(|s| self.always(s)) {
                    covered.insert(c.clone());
                }
                if self.family(c).form == Form::Flat || self.pooled(c) {
                    return some(self.parts_read(c, fields, subs, m));
                }
                let mut parts = Vec::new();
                for (name, sub) in fields.iter().zip(subs) {
                    let (t, null) = self.repr_of_field(c, name);
                    let f = self.field_name(c, name);
                    let boxed = self.field_boxed(c, name);
                    let behind = boxed || self.shape_of(t).is_some_and(|c| self.pooled(&c));
                    if behind && !self.always(sub) {
                        // The object is behind a pointer, which a pattern cannot look through.
                        let copy = self.is_copy(t);
                        let rust = self.free_name(&f);
                        self.names_used.insert(rust.clone());
                        let by = if copy { "" } else { "ref " };
                        parts.push(if rust == f { format!("{by}{f}") } else { format!("{f}: {by}{rust}") });
                        let l = self.field_local(&rust, t, null, boxed);
                        let v = self.local_val(&l);
                        let there = match (self.shape_of(t).filter(|c| self.pooled(c)), null) {
                            (Some(c), false) => {
                                let name = self.type_name(&c);
                                let pool = self.pool(&name);
                                self.world(1);
                                Self::slot(&pool, &v.code, v.prec)
                            }
                            (Some(_), true) => {
                                return self
                                    .error("a pattern on an object that is shared and may be missing");
                            }
                            (None, false) if boxed && v.mode == Mode::Ref => format!("**{}", v.code),
                            (None, _) => self.adapt_ref(&v, null),
                        };
                        let inner = Matched { local: Some(l), null, body: m.body, guard: m.guard };
                        let at = self.deeper.len();
                        let text = self.pattern(sub, t, &inner, &mut BTreeSet::new(), false);
                        self.deeper.insert(at, format!("let {text} = {there}"));
                        continue;
                    }
                    match sub {
                        Pat::Default => {}
                        Pat::Type { bind, .. } if self.always(sub) => {
                            let Some(n) = bind else { continue };
                            let copy = self.is_copy(t);
                            let rust =
                                self.declare(n, Local { declared: true, ..Local::new("", Mode::Ref, t) });
                            let l = self.field_local(&rust, t, null, boxed);
                            self.locals.insert(n.clone(), l);
                            if !bound(n, m) {
                                parts.push(format!("{f}: _"));
                                continue;
                            }
                            let by = if copy { "" } else { "ref " };
                            parts.push(if rust == f {
                                format!("{by}{f}")
                            } else {
                                format!("{f}: {by}{rust}")
                            });
                        }
                        _ => {
                            let inner = Matched { local: None, null, body: m.body, guard: m.guard };
                            let text = self.pattern(sub, t, &inner, &mut BTreeSet::new(), false);
                            parts.push(format!("{f}: {text}"));
                        }
                    }
                }
                parts.retain(|p| !p.ends_with(": _"));
                if parts.len() < fields.len() {
                    parts.push("..".to_string());
                }
                object(self.braced(c, &self.head(c), &parts))
            }
        }
    }

    /// The pattern for an object whose fields a pattern cannot take apart, as they are those of all
    /// its family or in a pool: it looks at the kind, and the fields are read from the object.
    fn parts_read(&mut self, class: &str, fields: &[String], subs: &[Pat], m: &Matched) -> String {
        if fields.iter().any(|f| self.varied(class, f)) {
            return self.held_parts(class, fields, subs, m);
        }
        let object = m.local.as_ref().map(|l| {
            let v = self.local_val(l);
            if !self.pooled(class) {
                return tight(&v.code, v.prec, ATOM);
            }
            let name = self.type_name(class);
            let pool = self.pool(&name);
            self.world(1);
            Self::slot(&pool, &v.code, v.prec)
        });
        for (name, sub) in fields.iter().zip(subs) {
            let (t, null) = self.repr_of_field(class, name);
            let bound = match sub {
                Pat::Default | Pat::Type { bind: None, .. } if self.always(sub) => continue,
                Pat::Type { bind: Some(n), .. } if self.always(sub) => Some(n),
                _ => None,
            };
            let steady = !self.plan.written_fields.contains(&(class.to_string(), name.clone()));
            let (Some(object), true, true) = (&object, steady, self.is_copy(t) && !null) else {
                return self.error("a pattern that takes apart an object that is shared or changes");
            };
            let place = format!("{object}.{}", self.field_name(class, name));
            if let Some(n) = bound {
                let l = Local { declared: true, ..Local::new(&place, Mode::Own, t) };
                self.locals.insert(n.clone(), l);
                continue;
            }
            let inner = Matched { local: None, null, body: m.body, guard: m.guard };
            let text = self.pattern(sub, t, &inner, &mut BTreeSet::new(), false);
            self.deeper.push(format!("let {text} = {place}"));
        }
        if self.family(class).members.len() < 2 {
            return "_".into();
        }
        self.pattern_of(&[class.to_string()])
    }

    /// The pattern for what the kind of an object holds: `ActorKind::Season(Season::Spring)`.
    fn held_parts(&mut self, class: &str, fields: &[String], subs: &[Pat], m: &Matched) -> String {
        let mut parts = Vec::new();
        for (name, sub) in fields.iter().zip(subs) {
            let (t, null) = self.repr_of_field(class, name);
            let steady = !self.plan.written_fields.contains(&(class.to_string(), name.clone()));
            let f = snake(name);
            match sub {
                Pat::Default | Pat::Type { bind: None, .. } if self.always(sub) => continue,
                _ if !steady || null || !self.is_copy(t) || !self.varied(class, name) => {
                    return self.error("a pattern that takes apart an object that is shared or changes");
                }
                Pat::Type { bind: Some(n), .. } if self.always(sub) => {
                    let l = Local { declared: true, ..Local::new("", Mode::Own, t) };
                    let rust = self.declare(n, l.clone());
                    self.locals.insert(n.clone(), Local { rust: rust.clone(), ..l });
                    if bound(n, m) {
                        parts.push(if rust == f { rust } else { format!("{f}: {rust}") });
                    }
                }
                _ => {
                    let inner = Matched { local: None, null, body: m.body, guard: m.guard };
                    parts.push(format!("{f}: {}", self.pattern(sub, t, &inner, &mut BTreeSet::new(), false)));
                }
            }
        }
        if parts.len() < self.plan.held(self.p, class).len() {
            parts.push("..".into());
        }
        self.braced(class, &self.head(class), &parts)
    }

    /// The fields that the variant of the class holds and that nothing gives another value.
    fn held_still(&self, class: &str) -> Vec<(String, String)> {
        let mut held = self.plan.held(self.p, class);
        held.retain(|f| !self.plan.written_fields.contains(f));
        held
    }

    /// What rustc finds wrong with a loan of what a kind holds goes away with the fields of all
    /// kinds side by side.
    pub fn level_mark(&mut self, class: &str) -> String {
        let family = self.family(class).name.clone();
        self.mark(Repair::Level(family))
    }

    /// The pattern for an object of the class's family from that for its kind, if it is not the
    /// kind itself that is matched.
    fn with_kind(&self, class: &str, kind: String, object: bool) -> String {
        if object && self.family(class).form == Form::Flat {
            format!("{} {{ kind: {kind}, .. }}", self.type_name(class))
        } else {
            kind
        }
    }

    /// Whether a pattern matches everything that can be there.
    fn always(&self, p: &Pat) -> bool {
        match p {
            Pat::Default => true,
            Pat::Type { class: Type::Class(c, _), .. } => {
                self.members_of(c).len() == self.family(c).members.len()
            }
            Pat::Type { .. } => true,
            _ => false,
        }
    }

    /// Whether every use of the local reads one of its fields.
    fn only_fields(&self, n: &str, m: &Matched) -> bool {
        let mut all = 0;
        let mut fields = 0;
        let mut see = |e: &Expr| match &e.kind {
            ExprKind::Field { obj, .. } if matches!(&obj.kind, ExprKind::Local(x) if x == n) => fields += 1,
            ExprKind::Local(x) if x == n => all += 1,
            _ => {}
        };
        walk(m.body, &mut see, &mut |_| {});
        if let Some(g) = m.guard {
            walk_expr(g, &mut see, &mut |_| {});
        }
        all == fields
    }

    /// The class of the objects of a type, if it has one.
    pub fn shape_of(&self, t: Ty) -> Option<String> {
        match self.f.shape(t) {
            Shape::Class(c) => Some(c.clone()),
            _ => None,
        }
    }

    /// The local that a pattern binds to a field: copied, or by reference.
    pub fn field_local(&self, rust: &str, t: Ty, null: bool, boxed: bool) -> Local {
        let l = if self.is_copy(t) {
            Local { null, ..Local::new(rust, Mode::Own, t) }
        } else if null {
            Local { null, boxed, ..Local::new(&format!("(*{rust})"), Mode::Place, t) }
        } else {
            Local { boxed, ..Local::new(rust, Mode::Ref, t) }
        };
        Local { declared: true, ..l }
    }

    /// What an object of the class is written with: `Shape::Circle`, or the kind that it has.
    pub fn head(&self, class: &str) -> String {
        let name = self.type_name(class);
        match self.family(class).form {
            Form::Enum => format!("{name}::{}", self.variant(class)),
            Form::Flat => format!("{name}Kind::{}", self.variant(class)),
            _ => name,
        }
    }

    /// The pattern that takes an object of `class` apart, and its fields as locals.
    pub fn taken_apart(
        &mut self,
        class: &str,
        used: &dyn Fn(&str) -> bool,
    ) -> (String, HashMap<String, Local>) {
        let form = self.family(class).form;
        let mut fields = Vec::new();
        for c in super::items::lineage(self.p, class) {
            fields.extend(self.p.classes[&c].fields.iter().map(|f| (c.clone(), f.clone())));
        }
        if form == Form::Flat {
            fields.retain(|(c, f)| self.varied(c, &f.name));
        }
        // Where something else changes the object, a name for what it held goes stale.
        let mark = if form == Form::Flat { self.level_mark(class) } else { String::new() };
        let mut parts = Vec::new();
        let mut out = HashMap::new();
        for (owner, f) in &fields {
            if !used(&f.name) {
                continue;
            }
            let (t, null) = self.repr_of_field(owner, &f.name);
            let boxed = self.field_boxed(owner, &f.name);
            let base = snake(&f.name);
            let rust = self.free_name(&base);
            let copy = self.is_copy(t);
            let by = if copy { String::new() } else { format!("{mark}ref ") };
            parts.push(if rust == base { format!("{by}{base}") } else { format!("{base}: {by}{rust}") });
            let l = self.field_local(&rust, t, null, boxed);
            out.insert(f.name.clone(), l);
        }
        // One of a class that others extend is one of these too.
        let classes = if form == Form::Struct { vec![class.to_string()] } else { self.members_of(class) };
        let one = |c: &String| {
            let all = if form == Form::Flat { self.plan.held(self.p, c).len() } else { fields.len() };
            let mut parts = parts.clone();
            if parts.len() < all {
                parts.push("..".to_string());
            }
            self.braced(c, &self.head(c), &parts)
        };
        (classes.iter().map(one).collect::<Vec<_>>().join(" | "), out)
    }
}

/// What the patterns of an arm need to know of the match around them.
struct Matched<'a> {
    local: Option<Local>,
    null: bool,
    body: &'a [Stmt],
    guard: Option<&'a Expr>,
}

fn bound(n: &str, m: &Matched) -> bool {
    let mut found = uses(m.body, n);
    if let Some(g) = m.guard {
        found |= mentions_local(g, n);
    }
    found
}

fn field_used(local: &str, field: &str, m: &Matched) -> bool {
    let mut found = false;
    let mut see = |e: &Expr| {
        if let ExprKind::Field { obj, name, .. } = &e.kind {
            found |= name == field && matches!(&obj.kind, ExprKind::Local(x) if x == local);
        }
    };
    walk(m.body, &mut see, &mut |_| {});
    if let Some(g) = m.guard {
        walk_expr(g, &mut see, &mut |_| {});
    }
    found
}

/// Whether an entry is only asked for its key and its value, and for which.
pub fn entry_uses(body: &[Stmt], name: &str) -> Option<[bool; 2]> {
    let mut parts = 0;
    let mut all = 0;
    let mut sides = [false, false];
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Op(op, args)
                if matches!(op.as_str(), "entry.key" | "entry.value")
                    && matches!(&args[0].kind, ExprKind::Local(n) if n == name) =>
            {
                parts += 1;
                sides[usize::from(op == "entry.value")] = true;
            }
            ExprKind::Local(n) if n == name => all += 1,
            _ => {}
        },
        &mut |_| {},
    );
    (parts == all && all > 0).then_some(sides)
}

pub fn mentions_local(e: &Expr, n: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= matches!(&x.kind, ExprKind::Local(m) if m == n), &mut |_| {});
    found
}

fn assigns_it(e: &Expr, n: &str) -> bool {
    matches!(&e.kind, ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } if matches!(&target.kind, ExprKind::Local(m) if m == n))
}

fn assigns_static(body: &[Stmt], key: &(String, String)) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                found |= matches!(&target.kind, ExprKind::Static { class, name } if *class == key.0 && *name == key.1);
            }
        },
        &mut |_| {},
    );
    found
}

/// Whether every way through the statement ends by giving the local its value, and reads it nowhere.
fn assigns_whole(s: &Stmt, n: &str) -> bool {
    fn ends(body: &[Stmt], n: &str) -> bool {
        let Some((last, before)) = body.split_last() else { return false };
        if before.iter().any(|s| {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(m) if m == n), &mut |_| {});
            found
        }) {
            return false;
        }
        match &last.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
                matches!(&target.kind, ExprKind::Local(m) if m == n) && !mentions_local(value, n)
            }
            StmtKind::Throw(_) | StmtKind::Return(_) => true,
            _ => assigns_whole(last, n),
        }
    }
    match &s.kind {
        StmtKind::If { c, t, e } => !mentions_local(c, n) && ends(t, n) && ends(e, n),
        StmtKind::Expr(Expr { kind: ExprKind::Match { subject, arms }, ty: Type::Void, .. }) => {
            !mentions_local(subject, n)
                && arms.iter().any(|a| a.pats.iter().any(|p| matches!(p, Pat::Default)))
                && arms
                    .iter()
                    .all(|a| a.guard.as_ref().is_none_or(|g| !mentions_local(g, n)) && ends(&a.body, n))
        }
        _ => false,
    }
}

pub fn is_null_test(c: &Expr, n: &str) -> bool {
    null_local(c).is_some_and(|m| m == n)
}

/// The local that `c` finds missing: `x == null`.
fn null_local(c: &Expr) -> Option<String> {
    let ExprKind::Binary { op: BinOp::Eq, l, r } = &c.kind else { return None };
    match (&l.kind, &r.kind) {
        (ExprKind::Local(n), ExprKind::Null) | (ExprKind::Null, ExprKind::Local(n)) => Some(n.clone()),
        _ => None,
    }
}

fn local_of(c: &Expr, n: &str) -> Expr {
    let mut out = None;
    walk_expr(
        c,
        &mut |e| {
            if matches!(&e.kind, ExprKind::Local(m) if m == n) {
                out = Some(e.clone());
            }
        },
        &mut |_| {},
    );
    out.expect("the test names it")
}

/// Whether a `continue` of the loop itself is in its body.
fn continues(body: &[Stmt], outermost: bool) -> bool {
    body.iter().any(|s| match &s.kind {
        StmtKind::Continue(label) => outermost || label.is_some(),
        StmtKind::If { t, e, .. } => continues(t, outermost) || continues(e, outermost),
        StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => continues(b, outermost),
        StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => continues(body, false),
        StmtKind::Try { body, catches, last, .. } => {
            continues(body, outermost)
                || continues(last, outermost)
                || catches.iter().any(|c| continues(&c.body, outermost))
        }
        StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) => {
            arms.iter().any(|a| continues(&a.body, outermost))
        }
        _ => false,
    })
}

/// `attempt!('a, f()); rest; Ok(())`, where `rest` cannot fail: the call, and `Ok(()) => { rest }`.
/// Where the block gives a value (`unit` is false), so does the arm; `wrapped`: in an `Ok`.
fn first_only(code: &str, label: &str, unit: bool, wrapped: bool) -> Option<(String, String)> {
    let start = format!("attempt!('{label}, ");
    let (before, after) = code.split_once(&start)?;
    // The end of the call: its closing parenthesis.
    let mut depth = 1;
    let mut end = None;
    let mut chars = after.char_indices().peekable();
    let mut text = false;
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' if text => {
                chars.next();
            }
            '"' => text = !text,
            '(' if !text => depth += 1,
            ')' if !text => {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let call = &after[..end];
    if call.contains(&format!("'{label}")) || call.contains('\'') && call.contains("'\"'") {
        return None;
    }
    if before == "Ok(" && after[end + 1..].trim_end() == ")" {
        return Some((
            call.to_string(),
            format!("Ok(value) => {},\n", if wrapped { "Ok(value)" } else { "value" }),
        ));
    }
    let binding = if before.is_empty() {
        "_".to_string()
    } else {
        let name = before.strip_prefix("let ")?.strip_suffix(" = ")?;
        if name.contains(['=', ';']) {
            // Other statements come before it.
            return None;
        }
        name.split(':').next()?.trim().to_string()
    };
    let rest = after[end + 1..].strip_prefix(";\n")?;
    if rest.contains(&format!("'{label}")) {
        return None;
    }
    if unit {
        let rest = rest.strip_suffix("Ok(())\n")?;
        return Some((
            call.to_string(),
            if rest.is_empty() {
                format!("Ok({binding}) => {{}}\n")
            } else {
                format!("Ok({binding}) => {{\n{rest}}}\n")
            },
        ));
    }
    let rest = rest.strip_suffix('\n')?;
    let (first, value) = rest.rsplit_once('\n').map_or(("", rest), |(a, b)| (a, b));
    let inside = value.strip_prefix("Ok(")?.strip_suffix(')')?;
    let value = if wrapped { value } else { inside };
    Some((
        call.to_string(),
        if first.is_empty() {
            format!("Ok({binding}) => {value},\n")
        } else {
            format!("Ok({binding}) => {{\n{first}\n{value}\n}}\n")
        },
    ))
}

/// `body` with a value given where it returned one, if it returns at the end of every way through
/// it and nowhere else, and leaves in no other way.
fn giving(body: &[Stmt]) -> Option<Vec<Stmt>> {
    let (last, rest) = body.split_last()?;
    let mut leaves = false;
    for s in rest {
        walk_stmt(s, &mut |_| {}, &mut |s| {
            leaves |= matches!(s.kind, StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_));
        });
    }
    if leaves {
        return None;
    }
    let kind = match &last.kind {
        StmtKind::Return(Some(e)) => StmtKind::Yield(e.clone()),
        StmtKind::If { c, t, e } => StmtKind::If { c: c.clone(), t: giving(t)?, e: giving(e)? },
        StmtKind::Block(b) => StmtKind::Block(giving(b)?),
        StmtKind::Try { resources, body, catches, last } if resources.is_empty() && last.is_empty() => {
            let catches: Option<Vec<Catch>> =
                catches.iter().map(|c| Some(Catch { body: giving(&c.body)?, ..c.clone() })).collect();
            StmtKind::Try { resources: Vec::new(), body: giving(body)?, catches: catches?, last: Vec::new() }
        }
        _ => return None,
    };
    let mut out = rest.to_vec();
    out.push(Stmt { line: last.line, kind });
    Some(out)
}

/// The local that the statement makes an empty text: `sb.setLength(0)`.
fn emptied(s: &Stmt) -> Option<&str> {
    let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &s.kind else { return None };
    match (name.as_str(), &args[..]) {
        ("sb.set_len", [Expr { kind: ExprKind::Local(n), .. }, Expr { kind: ExprKind::Int(0), .. }]) => {
            Some(n)
        }
        _ => None,
    }
}

/// One expression without a block around it.
fn peel(code: &str) -> String {
    let code = code.trim_end();
    if code.starts_with("match ") || !code.contains('\n') {
        code.to_string()
    } else {
        format!("{{\n{code}\n}}")
    }
}

/// Whether the operation changes something that refuses to change.
pub fn frozen(f: &Facts, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, args)
            if crate::plan::resizes(name)
                || matches!(name.as_str(), "list.set" | "list.sort" | "list.sort_natural") =>
        {
            args.first().is_some_and(|a| f.exprs[a.id as usize].is_some_and(|t| f.frozen(t)))
        }
        _ => false,
    }
}

/// Whether the body of a loop asks for the position of what it has come to.
fn asks_position(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            found |= matches!(&e.kind, ExprKind::Op(op, args)
                if op == "each.index" && matches!(&args[0].kind, ExprKind::Local(n) if n == name));
        },
        &mut |_| {},
    );
    found
}

/// The pattern and the elements of a loop that starts at the element `first`, with the position of
/// each if it has a name.
fn numbered(
    position: Option<&str>,
    first: usize,
    shown: String,
    walked: String,
    mode: Mode,
) -> (String, String) {
    if position.is_none() && first == 0 {
        return (shown, walked);
    }
    let ended = [".iter()", ".iter_mut()", ".into_iter()", ".rev()", ".values()", ".values_mut()"];
    let mut items = if let Some(list) = walked.strip_prefix("&mut ") {
        format!("{list}.iter_mut()")
    } else if let Some(list) = walked.strip_prefix('&') {
        format!("{list}.iter()")
    } else if ended.iter().any(|e| walked.ends_with(e)) {
        walked
    } else {
        let how = match mode {
            Mode::Own => "into_iter",
            Mode::Mut => "iter_mut",
            _ => "iter",
        };
        let name = walked.chars().all(|c| c.is_alphanumeric() || "_.".contains(c));
        format!("{}.{how}()", tight(&walked, if name { ATOM } else { 0 }, ATOM))
    };
    if position.is_some() {
        items += ".enumerate()";
    }
    if first > 0 {
        items += &format!(".skip({first})");
    }
    (position.map_or(shown.clone(), |i| format!("({i}, {shown})")), items)
}

/// What is in a block that is a statement of its own, where the block does nothing: no name in it
/// hides one from `around` it or what `after` it calls, and none holds a loan while it is there.
fn unwrapped(code: &str, around: &BTreeSet<String>, after: &str) -> Option<String> {
    let code = code.trim_end();
    let mut inside = code.strip_prefix('{')?.strip_suffix('}')?;
    if crate::trim::end_of(code, 0) != code.len() {
        return None;
    }
    // Each statement on a line of its own: what puts code into a `match` tells one from several by that.
    let mut lines = String::new();
    while !inside.trim().is_empty() {
        inside = inside.trim_start();
        let end = crate::trim::end_of(inside, 0);
        if let Some(rest) = inside[..end].strip_prefix("let ") {
            let (names, value) = rest.split_once('=').unwrap_or((rest, ""));
            let called = |n: &str| {
                after.match_indices(&format!("{n}(")).any(|(i, _)| {
                    !after[..i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | ':' | '!'))
                })
            };
            let mut names =
                names.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|n| !n.is_empty());
            if value.contains("iter") || names.any(|n| around.contains(n) || called(n)) {
                return None;
            }
        }
        lines += inside[..end].trim_end();
        lines.push('\n');
        inside = &inside[end..];
    }
    Some(lines)
}
