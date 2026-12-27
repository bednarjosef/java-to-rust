//! Statements. What a body gives in the end is written as Rust writes it: as the value of its last
//! expression.

use super::chains::{Round, is_local};
use super::exceptions::Fate;
use super::expr::*;
use super::ops::Items;
use super::*;
use crate::positions::{Counted, Numbers, counted, letters};
use crate::spread::Places;
use crate::touches::fresh;

/// What the last statement of a body is for.
#[derive(Clone, Debug)]
pub enum Tail {
    /// Nothing: it is a statement like the others.
    None,
    /// Nothing, too, and after it comes the next round of the loop around.
    Next,
    /// What the function gives.
    Return,
    /// What the arm of a match gives, for a place of this type.
    Yield(Ty),
    /// What the arm of a match gives that the function lends.
    Lent,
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
    pub narrow: HashMap<String, Local>,
    pub aliases: Vec<(Expr, Local)>,
}

/// Whether the arm of a match gives its value at its end, on each way.
fn yields_last(body: &[Stmt]) -> bool {
    let Some((last, before)) = body.split_last() else { return true };
    let mut early = false;
    walk(before, &mut |_| {}, &mut |s| early |= matches!(s.kind, StmtKind::Yield(_)));
    !early
        && match &last.kind {
            StmtKind::Yield(_) | StmtKind::Throw(_) => true,
            StmtKind::Block(body) => yields_last(body),
            StmtKind::If { t, e, .. } => yields_last(t) && yields_last(e),
            _ => false,
        }
}

/// Whether `e` is what is at a place in a list or an array, which are found without doing anything.
fn is_element(e: &Expr) -> bool {
    let (of, at) = match &e.kind {
        ExprKind::Index { array, index } => (&**array, &**index),
        ExprKind::Op(name, args) if name == "list.get" => (&args[0], &args[1]),
        _ => return false,
    };
    crate::infer::pure(at) && (crate::infer::pure(of) || is_element(of))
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
    fn see(&mut self, e: &Expr, same: &dyn Fn(&Expr) -> bool) {
        self.reads += usize::from(same(e));
        match &e.kind {
            ExprKind::Field { obj, name, .. } if same(obj) => {
                self.fields.push((name.clone(), e.id));
            }
            ExprKind::Lambda { body, .. } => walk(body, &mut |x| self.kept |= same(x), &mut |_| {}),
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
    /// The first position of the loop, or its last one if it goes back.
    first: First,
    back: bool,
}

/// Where a loop through a list begins.
#[derive(Clone, PartialEq)]
enum First {
    At(usize),
    /// At this position, and whether that is certainly no further than the end of the list.
    From(String, bool),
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
        StmtKind::Expr(Expr { kind: ExprKind::Op(name, _), .. }) => {
            matches!(name.as_str(), "sys.exit" | "todo")
        }
        StmtKind::Try { body, catches, last, .. } => {
            diverges(last) || diverges(body) && catches.iter().all(|c| diverges(&c.body))
        }
        _ => false,
    })
}

/// Whether all that the operation does is to make something.
fn makes(op: &str) -> bool {
    matches!(op, "same_value" | "list.of" | "list.copy" | "list.frozen_copy" | "set.of")
        || op.ends_with(".new") && !op.starts_with("input")
        || op.contains(".new_hash")
}

/// Whether working the value out does nothing that anything else sees.
fn idle(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, args) => makes(name) && args.iter().all(idle) || crate::infer::pure(e),
        ExprKind::Items(items) => items.iter().all(idle),
        _ => crate::infer::pure(e),
    }
}

/// What a loop goes on for, and its body, where each round starts with
/// `let Some(line) = next() else { break; };`.
fn taking(code: &str) -> Option<(&str, &str)> {
    let (head, rest) = code.split_once(" else {\nbreak;\n};\n")?;
    (head.starts_with("let Some(") && !head.contains(['\n', '{', ';'])).then_some((head, rest))
}

fn endless(cond: Option<&Expr>) -> bool {
    cond.is_none_or(|c| matches!(c.kind, ExprKind::Bool(true)))
}

pub fn uses(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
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
        if matches!((&self.ret, tail), (Ret::Ordering, Tail::Return))
            && let Some(e) = super::orders::compared(body)
        {
            let outer = std::mem::take(&mut self.pre);
            let code = self.ordering(&e).0;
            return std::mem::replace(&mut self.pre, outer) + &code + "\n";
        }
        // It is for the loop itself, not for one in it.
        self.goal = None;
        let mut parts: Vec<(String, String, (BTreeSet<String>, bool))> = Vec::new();
        let mut i = 0;
        while i < body.len() {
            let rest = &body[i + 1..];
            let last = rest.is_empty();
            self.line = body[i].line;
            if let Some(place) = nothing_for(&body[i])
                && self.vacated.contains(&place.id)
                && self.alias(place).is_some_and(|l| l.mode == Mode::Own)
            {
                i += 1;
                continue;
            }
            let took = std::mem::take(&mut self.took);
            let outer = std::mem::take(&mut self.pre);
            let after = matches!(body[i].kind, StmtKind::Let { .. })
                || matches!(&body[i].kind, StmtKind::Expr(e) if e.ty == Type::Void);
            let outer_post = std::mem::replace(&mut self.post, after.then(String::new));
            let cleared = rest
                .first()
                .and_then(emptied)
                .filter(|n| matches!(&body[i].kind, StmtKind::Expr(e) if crate::infer::mentions_once(e, n)));
            self.cleared = cleared.map(str::to_string);
            let outer_even = self.even.take();
            self.even = rest.first().and_then(|next| {
                let (place, new) = crate::even::set(&body[i])?;
                let ExprKind::NewArray(dims) = &new.kind else { return None };
                let x = crate::even::value(next, &|e| crate::fill::same(e, &place), dims.len())?;
                Some((new.id, x.clone(), false))
            });
            let known: Vec<(String, String)> =
                self.narrow.iter().map(|(n, l)| (n.clone(), l.rust.clone())).collect();
            // A name for what a place holds ends where the place changes.
            let (kept, ended): (Vec<_>, Vec<_>) =
                std::mem::take(&mut self.aliases).into_iter().partition(|(p, l)| {
                    !self.moves_on(p, &body[i]) && !(l.part && self.reached(p, &body[i..=i], &[]))
                });
            let last_use = ended.iter().filter(|(p, l)| !l.part && self.takes_leave(p, &body[i])).cloned();
            self.aliases = kept.iter().cloned().chain(last_use).collect();
            let places = self.refilled(&body[i], rest);
            let emptied = std::mem::replace(&mut self.emptied, places);
            let left = self.copied_and_left(&body[i], rest);
            let given_up = std::mem::replace(&mut self.given_up, left);
            let whole = self.chain(&body[i], rest, tail);
            let whole = whole
                .or_else(|| Some((self.leaves_if(&body[i])?, 0)))
                .or_else(|| self.named_at_once(&body[i], rest, tail))
                .or_else(|| self.taken_at_once(&body[i], rest, tail))
                .or_else(|| self.sign(&body[i], rest, tail))
                .or_else(|| self.bounded(&body[i], rest));
            // One that is a copy stays what it was in each branch, up to where the branch changes the place.
            if whole.is_none()
                && let StmtKind::If { c, .. } = &body[i].kind
            {
                let copies = ended.iter().filter(|(p, l)| {
                    self.is_copy(l.ty)
                        && !self.changes(&Then::Expr(c), p)
                        && !(l.part && self.reached(p, &[], &[c]))
                });
                let copies: Vec<_> = copies.cloned().collect();
                self.aliases.extend(copies);
            }
            let (code, mut used) = match whole {
                Some(whole) => whole,
                None => self.stmt(&body[i], rest, if last { tail } else { &Tail::None }),
            };
            let places = std::mem::replace(&mut self.emptied, emptied);
            self.given_up = given_up;
            // `let x = self.x.take();` leaves nothing there already.
            if used == 0
                && code.trim_end().ends_with(".take();")
                && let StmtKind::Let { init: Some(from), .. } = &body[i].kind
                && let Some(Stmt { kind: StmtKind::Expr(next), .. }) = rest.first()
                && let ExprKind::Assign { target, value } = &next.kind
                && matches!(value.kind, ExprKind::Null)
                && super::moves::same_spot(target, from)
                && places.iter().any(|p| super::moves::same_spot(p, from))
            {
                used = 1;
            }
            // Nor does `give(self.x.take())`.
            let took = std::mem::replace(&mut self.took, took);
            if used == 0
                && let Some(place) = rest.first().and_then(nothing_for)
                && took.iter().any(|(p, taken)| super::moves::same_spot(p, place) && code.contains(taken))
            {
                used = 1;
            }
            if std::mem::replace(&mut self.even, outer_even).is_some_and(|(_, _, made)| made) {
                used = used.max(1);
            }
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
            let post = std::mem::replace(&mut self.post, outer_post).unwrap_or_default();
            let code = if post.is_empty() { code } else { format!("{}\n{post}", code.trim_end()) };
            // What a block could hide by its names, were it not one.
            let around = if code.starts_with('{') || code.contains(" = {") || code.starts_with("return {") {
                let known = [&self.locals, &self.narrow, &self.built].into_iter();
                known.flat_map(|l| l.values()).map(|l| l.rust.clone()).collect()
            } else {
                BTreeSet::new()
            };
            let alike = match &body[i].kind {
                StmtKind::Let { init: Some(init), .. } => self.merges(self.f.of(init)),
                _ => false,
            };
            parts.push((pre, code, (around, alike)));
            i += 1 + used;
        }
        super::given::given(&mut parts, &|_, (_, alike)| *alike);
        let mut out = String::new();
        for (pre, code, (around, _)) in parts.into_iter().rev() {
            let mut text = pre;
            text += &unwrapped(&code, &around, &out)
                .or_else(|| super::opened::opened(&code, &around, &out))
                .unwrap_or(code);
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            out.insert_str(0, &text);
        }
        out
    }

    /// One statement, and how many of `rest` it took in.
    pub fn stmt(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> (String, usize) {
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
                } else if matches!(tail, Tail::Lent) {
                    self.ret_value(e)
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
                    || !matches!(tail, Tail::None | Tail::Next)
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
            StmtKind::Labeled { label, body } if label == crate::threads::SCOPE => self.scoped(body, &[]),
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

    pub fn leave_known(&mut self, narrow: HashMap<String, Local>, aliases: Vec<(Expr, Local)>) {
        self.leave(Known { narrow, aliases });
    }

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
        if write && l.mode == Mode::Own && !l.null {
            let key = (self.method.clone(), format!("{}?", path_key(e)));
            self.d.changed |= self.d.mutable_locals.insert(key);
        }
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
            // Nothing is an object of a class: `let Some(x) = x`, and then what `x` is.
            if let ExprKind::Is { e: place, .. } = &t.kind
                && let Some(code) = self.name_there(place, &tests[i + 1..], &then)
            {
                out.push(code);
                if let Some(code) = self.apart_there(t, &tests[i + 1..], &then) {
                    out.push(code);
                    continue;
                }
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
        let write = !flat && !self.is_shared(c) && read.iter().any(|f| self.is_changed(n, f));
        let v = self.val(of, write);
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
        let changed = |g: &Self, name: &str| write && g.is_changed(n, name);
        let (pattern, fields) = self.taken_apart(class, &|name| read.contains(name), &changed);
        let shared = self.is_shared(c);
        let (pattern, subject) = if v.null && write {
            (format!("Some(&mut {pattern})"), self.adapt_mut(v.clone(), true))
        } else if v.null {
            let mark = if self.is_copy(v.ty) { "" } else { "&" };
            let subject = if shared { self.lend_counted(of, v.clone()) } else { self.adapt_ref(&v, true) };
            (format!("Some({mark}{pattern})"), subject)
        } else if shared && !flat {
            (pattern, self.behind_count(of, &v))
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
    pub fn name_there(&mut self, place: &Expr, later: &[&Expr], then: &Then) -> Option<String> {
        let part = is_part(place);
        let mut found = 0;
        let mut see = |e: &Expr, narrowed: &HashSet<ExprId>| {
            found += usize::from(match &place.kind {
                ExprKind::Local(_) => same_place(e, place) && narrowed.contains(&e.id),
                _ if part => moves::same_spot(e, place),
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
            _ if part => {
                if later.iter().any(|t| self.changes(&Then::Expr(t), place))
                    || self.reached(place, &[], later)
                {
                    return None;
                }
                match then {
                    Then::Body(b) | Then::Loop(b, []) => self.name_field(place, b, later),
                    Then::Loop(..) => None,
                    Then::Expr(e) if self.changes(then, place) || self.reached(place, &[], &[e]) => None,
                    Then::Expr(e) => self.name_field(place, &[], &[later, &[e]].concat()),
                }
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
        let part = is_part(place);
        let name = match &place.kind {
            ExprKind::Field { name, .. } => snake(name),
            _ if part => self.end_name(place),
            _ => return None,
        };
        // The program itself has a name for it.
        let given = body.iter().find_map(|s| match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } if part => {
                let e = match &e.kind {
                    ExprKind::Cast(from) if matches!(&from.ty, Type::Boxed(t) if **t == e.ty) => from,
                    _ => e,
                };
                moves::same_spot(e, place).then_some(name)
            }
            _ => None,
        });
        let value = |n: &&String| {
            let ty = self.f.locals.get(&(self.method.clone(), n.to_string()));
            !self.assigned(n) && ty.is_some_and(|t| !self.f.null(*t))
        };
        let given = given.filter(value).map(|n| snake(n.split('#').next().unwrap_or(n)));
        let name = given.unwrap_or(name);
        let key = format!("{}?", path_key(place));
        let unnamed = Repair::Unnamed(self.method.clone(), key.clone());
        let found = |p: &Expr| match (&p.kind, crate::ends::end_of(p)) {
            (ExprKind::Index { array, index }, _) => crate::infer::pure(array) && crate::infer::pure(index),
            (_, Some((of, _))) => crate::infer::pure(of),
            _ => crate::infer::pure(p),
        };
        if !found(place) || self.alias(place).is_some() || self.d.has(&unnamed) {
            return None;
        }
        let v = self.part_there(place, false);
        if !v.null {
            return None;
        }
        let moves =
            |s: &Stmt| self.moves_on(place, s) || part && self.reached(place, std::slice::from_ref(s), &[]);
        let end = body.iter().position(moves).unwrap_or(body.len());
        let taken = !part
            && later.is_empty()
            && body.get(end).is_some_and(|s| self.leaves_for_good(place, &body[..end], s));
        // `if x != null { give(x); x = null; }` takes it out for the one that gets it.
        let given = if part || taken || !later.is_empty() || self.is_copy(v.ty) {
            None
        } else {
            let last = body.get(end).and_then(nothing_for).filter(|p| moves::same_spot(p, place));
            last.and_then(|last| Some((last.id, self.given_away(place, &body[..end])?)))
        };
        let through = given.is_none()
            && !part
            && body.get(end).is_some_and(|s| {
                self.takes_leave(place, s) && (taken || self.is_copy(v.ty) || !self.refills_itself(place, s))
            });
        let region = &body[..end + usize::from(through)];
        let (mut tests, mut stmts): (Vec<&Expr>, Vec<&Stmt>) = (later.to_vec(), region.iter().collect());
        if self.is_copy(v.ty) && !through {
            self.up_to_change(place, &body[end..], &mut tests, &mut stmts);
        }
        let each = |f: &mut dyn FnMut(&Expr)| {
            tests.iter().for_each(|t| walk_expr(t, &mut |e| f(e), &mut |_| {}));
            stmts.iter().for_each(|s| walk_stmt(s, &mut |e| f(e), &mut |_| {}));
        };
        let mut uses = Uses::default();
        let same = |e: &Expr| if part { moves::same_spot(e, place) } else { same_place(e, place) };
        each(&mut |e| uses.see(e, &same));
        if uses.reads == 0 || uses.kept {
            return None;
        }
        // These reads are of the name.
        each(&mut |e| {
            if same(e) {
                self.surely(e);
            }
        });
        let ty = v.ty;
        // Where nothing asks for the place itself any more, what is in it takes its name.
        let is_name = v.code.chars().all(|c| c.is_alphanumeric() || c == '_');
        let whole = region.len() == body.len();
        let rust = if is_name && whole { v.code.clone() } else { self.name_in(place, &name) };
        if let Some((last, id)) = given {
            self.vacated.insert(last);
            self.parting.insert(id);
        }
        if taken || given.is_some() {
            let word = self.mut_word(&key);
            let l = Local { null: false, boxed: v.boxed, ..Local::new(&rust, Mode::Own, ty) };
            self.aliases.push((place.clone(), l));
            self.parting.extend(uses.once());
            return Some(format!("let Some({word}{rust}) = {}.take()", tight(&v.code, v.prec, ATOM)));
        }
        let (subject, mode) = self.lent_option(place, &key);
        let mark = if mode == Mode::Own { String::new() } else { self.mark(unnamed) };
        self.aliases.push((place.clone(), Local { null: false, part, ..Local::new(&rust, mode, ty) }));
        if let Some(lent) = subject.strip_suffix(".copied()") {
            return Some(format!("let Some(&{rust}) = {mark}{lent}"));
        }
        if let (Some(lent), Some((of, _))) =
            (subject.strip_suffix(".map(|it| it.0)"), crate::ends::end_of(place))
        {
            let of = self.f.of(of);
            return Some(format!("let Some({}) = {mark}{lent}", self.queued_name(of, &format!("&{rust}"))));
        }
        Some(format!("let Some({rust}) = {mark}{subject}"))
    }

    /// What an element that a test finds is called: `top` of a stack, `value` of `values`.
    fn end_name(&mut self, place: &Expr) -> String {
        let (of, end) = match (&place.kind, crate::ends::end_of(place)) {
            (ExprKind::Index { array, .. }, _) => (&**array, None),
            (_, Some((of, front))) => (of, Some(front)),
            _ => return "found".into(),
        };
        let (t, elem) = (self.f.of(of), self.f.of(place));
        let heap = self.f.node(t).made.contains(&Made::Heap);
        match (self.f.shape(t), end) {
            _ if matches!(self.f.shape(elem), Shape::Class(_)) => self.element_name(of, elem),
            (_, None) => self.element_name(of, elem),
            (Shape::Deque, _) if heap => "next".into(),
            (_, Some(true)) if self.f.stacks.contains(&self.f.root(t.node)) => "top".into(),
            (Shape::Deque, Some(true)) => "front".into(),
            (Shape::Deque, _) => "back".into(),
            (Shape::List, Some(false)) => "top".into(),
            (_, Some(true)) => "first".into(),
            _ => "last".into(),
        }
    }

    /// The place as an `Option`; that of an end is one although the program says that it is there.
    fn part_there(&mut self, place: &Expr, write: bool) -> Val {
        match crate::ends::end_of(place) {
            Some((of, front)) if *self.f.shape(self.f.of(of)) == Shape::Str => {
                let text = self.on(of);
                let code = format!("{text}.chars().{}()", if front { "next" } else { "next_back" });
                Val { null: true, ..self.own_val(code, ATOM, self.f.of(place)) }
            }
            Some((of, front)) => self.end_there(of, front, write),
            None => self.val_there(place, write),
        }
    }

    /// Whether running the code can change what is in the container that the place is a part of.
    fn reached(&self, place: &Expr, body: &[Stmt], tests: &[&Expr]) -> bool {
        let of = match (&place.kind, crate::ends::end_of(place)) {
            (ExprKind::Index { array, .. }, _) => array,
            (_, Some((of, _))) => of,
            _ => return false,
        };
        let kind = self.f.root(self.f.of(of).node);
        let mut found = false;
        let mut see = |e: &Expr| {
            let changed = match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                    ExprKind::Index { array, .. } => Some(&**array),
                    _ => None,
                },
                ExprKind::Op(name, args) if crate::touches::changes(name) => {
                    crate::touches::changed(name, args)
                }
                ExprKind::Op(name, args) => {
                    found |= crate::plan::opaque(self.p, self.f, name, args);
                    None
                }
                ExprKind::Call { .. } | ExprKind::New { .. } => {
                    let s = Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) };
                    found |= if matches!(of.kind, ExprKind::Local(_)) {
                        self.plan.touches.changes_elements(self.p, &[s])
                    } else {
                        self.plan.touches.changes(self.p, &[s], place)
                    };
                    None
                }
                _ => None,
            };
            found |= changed
                .is_some_and(|c| self.f.exprs[c.id as usize].is_none_or(|t| self.f.root(t.node) == kind));
        };
        tests.iter().for_each(|t| walk_expr(t, &mut see, &mut |_| {}));
        walk(body, &mut see, &mut |_| {});
        found
    }

    /// What the statements work out before they change the place, in each of the ways through them.
    fn up_to_change<'b>(
        &self,
        place: &Expr,
        body: &'b [Stmt],
        tests: &mut Vec<&'b Expr>,
        stmts: &mut Vec<&'b Stmt>,
    ) {
        let part = is_part(place);
        for s in body {
            let moves = self.moves_on(place, s) || part && self.reached(place, std::slice::from_ref(s), &[]);
            if !moves || !part && self.takes_leave(place, s) {
                stmts.push(s);
            } else if let StmtKind::If { c, t, e } = &s.kind
                && !self.changes(&Then::Expr(c), place)
                && !(part && self.reached(place, &[], &[c]))
            {
                tests.push(c);
                self.up_to_change(place, t, tests, stmts);
                self.up_to_change(place, e, tests, stmts);
            }
            if moves {
                return;
            }
        }
    }

    /// Whether the statement can change what the place is.
    pub fn moves_on(&self, place: &Expr, s: &Stmt) -> bool {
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
        let base = if self.has_name(&base) { "current" } else { &base };
        self.free_name(base)
    }

    /// The place as an `Option` of what a pattern can bind, and how the name then holds it.
    pub fn lent_option(&mut self, place: &Expr, key: &str) -> (String, Mode) {
        let name = (self.method.clone(), key.to_string());
        let write = self.d.exclusive_locals.contains(&name);
        let offered = self.offered.take_if(|(n, _)| matches!(&place.kind, ExprKind::Local(m) if m == n));
        let given = offered.is_some();
        let v = offered.map_or_else(|| self.part_there(place, write), |(_, v)| v);
        if self.is_copy(v.ty) || given && v.mode == Mode::Own {
            return (v.code, Mode::Own);
        }
        if given
            && v.mode == Mode::Ref
            && let ExprKind::Local(n) = &place.kind
        {
            // What a look-up found, under the local's own name.
            let taken = self.d.moved_names.contains(&name)
                && !self.d.has(&Repair::Lend(name.0.clone(), name.1.clone()));
            if taken || self.d.has(&Repair::Own(self.method.clone(), n.clone())) {
                let dynamic = self.f.dynamic(v.ty);
                return (self.to_own(v, None, true, dynamic).0, Mode::Own);
            }
            return (format!("{}{}", self.local_mark(n, v.ty), v.code), Mode::Ref);
        }
        let lend = Repair::Lend(name.0.clone(), name.1.clone());
        if self.d.moved_names.contains(&name) && !self.d.has(&lend) {
            let mark = self.mark(lend);
            // The local can be a loan itself.
            let code = match v.mode {
                Mode::Ref => {
                    let dynamic = self.f.dynamic(v.ty);
                    self.to_own(v, None, true, dynamic).0
                }
                _ => v.code,
            };
            return (format!("{mark}{code}"), Mode::Own);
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
        let mut fields = Places::default();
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
            found |= fields.meets(&self.plan.assigned_by(self.p, e))
                || unseen && fields.meets(&self.plan.unseen_assigns);
        });
        found
    }

    // ---- locals

    /// Whether the method assigns the local anywhere.
    pub fn assigned(&self, n: &str) -> bool {
        self.assignments.contains_key(n)
    }

    pub fn declare(&mut self, core: &str, mut l: Local) -> String {
        // What a variable is from now on hides what it was, where nothing else stands for a part of it.
        let old = crate::again::before(core).and_then(|n| self.locals.get(n)).map(|l| l.rust.clone());
        let hidden = |g: &Self, old: &String| {
            let within = |l: &Local| l.rust != *old && super::expr::mentions(&l.rust, old);
            super::ops::is_name(old)
                && !g.locals.values().chain(g.narrow.values()).chain(g.built.values()).any(within)
                && !g.aliases.iter().any(|(_, l)| super::expr::mentions(&l.rust, old))
        };
        if let Some(old) = old.filter(|old| hidden(self, old)) {
            l.rust = old.clone();
            l.size |= self.is_size_type(l.ty);
            l.boxed |= matches!(l.mode, Mode::Own | Mode::Place) && self.in_box(l.ty, l.null);
            self.locals.insert(core.to_string(), l);
            return old;
        }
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
        l.size |= self.is_size_type(l.ty);
        // The name of a place is one of the whole `Option` there.
        l.boxed |= matches!(l.mode, Mode::Own | Mode::Place) && self.in_box(l.ty, l.null);
        self.locals.insert(core.to_string(), l);
        name
    }

    pub fn mut_word(&self, core: &str) -> &'static str {
        if self.d.mutable_locals.contains(&(self.method.clone(), core.to_string())) { "mut " } else { "" }
    }

    /// Whether the statement gives the local its first value in each of its branches.
    pub fn begins(&self, core: &str, s: &Stmt) -> bool {
        assigns_whole(s, core)
            && !matches!(&s.kind, StmtKind::Try { body, .. } if !self.starts(body).0.is_empty())
            && !self.reassigned(core, s)
    }

    /// `let x = if c { a } else { b };`, where the statement that gives `x` its first value is written
    /// as that value.
    pub fn begun(
        &mut self,
        core: &str,
        value: impl FnOnce(&mut Self, &Tail) -> Option<String>,
    ) -> Option<String> {
        let ty = self.f.locals[&(self.method.clone(), core.to_string())];
        let null = self.f.null(ty);
        // Until the value is there, a local within can have the name.
        let l = self.declare_local(core, ty, null, true);
        self.locals.get_mut(core).expect("just declared").rust = "\0".into();
        let code = value(self, &Tail::Assign(core.to_string()))?.replace('\0', &l);
        self.locals.get_mut(core).expect("just declared").rust = l.clone();
        let word = self.mut_word(core);
        // Each function that it may be has a type of its own.
        let function = *self.f.shape(ty) == Shape::Fn;
        let kind = if function { format!(": {}", self.ty_with(ty, null)) } else { String::new() };
        Some(format!("let {word}{l}{kind} = {code};"))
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
        if init.is_none()
            && let Some(done) = self.scoped_values(core, rest)
        {
            return done;
        }
        let later = matches!(init.map(|e| &e.kind), Some(ExprKind::Null)) && self.assigned(core);
        if (init.is_none() || later)
            && let Some(next) = rest.first()
            && self.begins(core, next)
        {
            let whole = self.begun(core, |g, tail| Some(g.stmt(next, &[], tail).0));
            return (whole.expect("there is a value"), 1);
        }
        let Some(e) = init else {
            let name = self.declare_local(core, ty, null, false);
            let t = self.ty(ty);
            if !self.reads.contains(core) && !self.assigned(core) {
                return (String::new(), 0);
            }
            // Assigned in several places: Rust wants to see that one of them ran.
            if self.d.has(&Repair::Start(self.method.clone(), core.to_string())) {
                let empty = self.empty_place(ty, null);
                self.locals.get_mut(core).expect("just declared").declared = true;
                return (format!("let mut {name}: {t} = {empty};"), 0);
            }
            let mark = self.mark(Repair::Start(self.method.clone(), core.to_string()));
            // rustc says where `mut` is not needed.
            return (format!("{mark}let mut {name}: {t};"), 0);
        };
        if let ExprKind::Op(op, _) = &e.kind
            && op == crate::guards::LOCK
            && (null || self.is_copy(ty) || self.assigned(core) || crate::waits::waits_with(rest, core))
        {
            // The name is that of the guard, and the value what it leads to.
            let lock = self.val(e, false).code;
            let name = self.declare(core, Local { null, declared: true, ..Local::new("", Mode::Place, ty) });
            self.locals.get_mut(core).expect("just declared").rust = format!("*{name}");
            // Waiting gives the lock back and gets another guard.
            let word = if crate::waits::waits_with(rest, core) { "mut " } else { self.mut_word(core) };
            return (format!("let {word}{name} = {};", lock.trim_start_matches('*')), 0);
        }
        if let ExprKind::Op(op, args) = &e.kind
            && (op == "iter" || op == "deque.iter_back")
            && *self.f.shape(ty) == Shape::Iter
        {
            return (self.cursor(core, ty, op, &args[0], rest), 0);
        }
        if let Some(code) = self.table(core, e, ty).or_else(|| self.parts(core, e, ty)) {
            return (code, 0);
        }
        if let Some(done) = self.let_tuple(core, e, ty, rest).or_else(|| self.let_parts(core, e, rest)) {
            return done;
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
        if null && self.is_position(core) && (self.reads.contains(core) || self.assigned(core)) {
            let code = self.size_or_none(e).0;
            if let Some(t) = otherwise {
                let other = self.block(t, &Tail::None);
                let name = self.declare(core, Local { declared: true, ..Local::new("", Mode::Own, ty) });
                let word = self.mut_word(core);
                return (let_some(&format!("{word}{name}"), &code, &other), 1);
            }
            let name = self.declare(core, Local { null, declared: true, ..Local::new("", Mode::Own, ty) });
            return (format!("let {}{name} = {code};", self.mut_word(core)), 0);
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
        if self.reads.contains(core)
            && !self.assigned(core)
            && let Some(code) = self.let_closure(core, e, ty)
        {
            return (code, 0);
        }
        let copy = self.is_copy(ty);
        let write = self.d.exclusive_locals.contains(&(self.method.clone(), core.to_string()));
        let owned = self.d.has(&Repair::Own(self.method.clone(), core.to_string()));
        self.top = true;
        self.alone = matches!(e.kind, ExprKind::Lambda { .. });
        let mut v = self.val(e, write);
        (self.top, self.alone) = (false, false);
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
            return if idle(e) { (String::new(), 0) } else { (format!("let _ = {};", v.code), 0) };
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
            return (let_some(&format!("{word}{name}"), &code, &other), 1);
        }
        if lent {
            let mut mark = self.local_mark(core, ty);
            if v.mode == Mode::Place
                && !v.null
                && !null
                && self.pre.is_empty()
                && self.is_part_of(core, e, rest)
            {
                let unnamed = Repair::Unnamed(self.method.clone(), core.to_string());
                if self.d.has(&unnamed) {
                    let (boxed, code) = (v.boxed, tight(&v.code, v.prec, ATOM));
                    let l = Local { boxed, declared: true, ..Local::new(&code, Mode::Place, ty) };
                    self.locals.insert(core.to_string(), l);
                    return (String::new(), 0);
                }
                mark = self.mark(unnamed);
            }
            // As it is, unless something else is to be in its place, too.
            let vec = !write && null && !self.assigned(core) && self.lends_vec(&v);
            let code = if write {
                self.adapt_mut(v, null)
            } else if vec {
                v.code
            } else {
                self.strict_ref(&v, null)
            };
            let mode = if write { Mode::Mut } else { Mode::Ref };
            let name = self.declare(core, Local { null, declared: true, vec, ..Local::new("", mode, ty) });
            let word = self.mut_word(core);
            let kind = match self.shape_of(ty) {
                _ if !literal_none => String::new(),
                // As what holds it lends it: another holder can have the object, too.
                Some(c) if !write && !self.is_exception(&c) && self.is_shared(&c) => {
                    format!(": Option<&{}>", self.ty_there(ty))
                }
                _ => format!(": {}", self.param_ty(ty, write)),
            };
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
        let typed = Repair::Typed(self.method.clone(), core.to_string());
        if self.tells(&code, &annotate) {
            (mark, annotate) = match self.d.has(&typed) {
                true => (String::new(), format!(": {}", self.ty_with(ty, null))),
                false => (self.mark(typed), String::new()),
            };
        } else if (mark.is_empty() && annotate.is_empty())
            && matches!(e.kind, ExprKind::Cond { .. })
            && code.contains("::new()")
        {
            // `if many { Some(Vec::new()) } else { None }`
            match self.d.has(&typed) {
                true => annotate = format!(": {}", self.ty_with(ty, null)),
                false => mark = self.mark(typed),
            }
        }
        let name =
            self.declare(core, Local { null, natural, declared: true, ..Local::new("", Mode::Own, ty) });
        let word = self.mut_word(core);
        // The type is said once.
        let code = match code.strip_suffix(".collect::<Vec<_>>()") {
            Some(items) if !annotate.is_empty() => format!("{items}.collect()"),
            _ => code,
        };
        (format!("{mark}let {word}{name}{annotate} = {code};"), 0)
    }

    /// Whether the local is a row of a table, `rows[i]`, that `rest` only reads and changes the
    /// elements of, while the row stays in its place: `rows[i][j]` says the same.
    fn is_part_of(&self, core: &str, e: &Expr, rest: &[Stmt]) -> bool {
        let ExprKind::Index { array: table, index } = &e.kind else { return false };
        let ty = self.f.of(e);
        if self.assigned(core)
            || !matches!(self.f.shape(ty), Shape::Array | Shape::List)
            || !self.is_copy(self.f.arg(ty, 0))
            || !crate::infer::pure(table)
            || !crate::infer::pure(index)
            || self.changes(&Then::Body(rest), e)
        {
            return false;
        }
        let kind = self.f.root(self.f.of(table).node);
        let own = matches!(table.kind, ExprKind::Local(_));
        let named = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == core);
        let (mut names, mut parts, mut tables, mut rows) = (0, 0, 0, 0);
        let mut stays = true;
        walk(
            rest,
            &mut |e| {
                names += usize::from(named(e));
                tables += usize::from(moves::same_spot(e, table));
                match &e.kind {
                    ExprKind::Index { array, .. } => {
                        parts += usize::from(named(array));
                        rows += usize::from(moves::same_spot(array, table));
                    }
                    ExprKind::Op(op, args) if op == "array.len" || op == "len" => {
                        parts += usize::from(named(&args[0]));
                        rows += usize::from(moves::same_spot(&args[0], table));
                    }
                    ExprKind::Assign { target, .. } => {
                        // Another row takes its place.
                        stays &= !matches!(&target.kind, ExprKind::Index { array, .. }
                            if self.f.root(self.f.of(array).node) == kind);
                    }
                    ExprKind::Call { .. } | ExprKind::New { .. } => {
                        // Nothing that runs meanwhile puts another row there, or moves the rows.
                        let kinds = [kind, self.f.root(ty.node)];
                        stays &= own
                            || crate::there::targets(self.p, e)
                                .iter()
                                .all(|k| !kinds.iter().any(|n| self.plan.resizes(k, *n)));
                    }
                    _ => {}
                }
            },
            &mut |_| {},
        );
        stays && names == parts && tables == rows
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
        if self.caught_here("Null") {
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
        if self.is_copy(v.ty) || v.null || v.mode != Mode::Place {
            return self.adapt_ref(v, null);
        }
        let list = matches!(self.f.shape(v.ty), Shape::List | Shape::Array)
            && self.f.length(v.ty).is_none()
            && !self.pooled_node(v.ty)
            && !v.boxed;
        let as_what = match null {
            _ if self.is_text(v.ty) => "as_str",
            // Inside of an `Option`, nothing makes a slice of the loan of a list.
            true if list => "as_slice",
            _ => return self.adapt_ref(v, null),
        };
        let code = format!("{}.{as_what}()", tight(&v.code, v.prec, ATOM));
        if null { format!("Some({code})") } else { code }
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
        if let ExprKind::Op(name, args) = &e.kind
            && name == crate::guards::NEW
        {
            let of = self.f.arg(ty, 0);
            let inner = Val { code: unguarded(&v.code).to_string(), ty: of, ..v.clone() };
            let kind = self.annotated(&args[0], of, self.f.null(of), &inner);
            return if kind.is_empty() { kind } else { format!(": {}", self.ty_with(ty, null)) };
        }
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
                v.code == "Vec::new()"
                    || v.code.contains("collect()")
                    || v.code.contains("Default::default()")
                    || self.f.null(self.f.arg(ty, 0))
            }
            ExprKind::Items(items) => {
                items.is_empty()
                    || matches!(
                        self.f.shape(self.f.arg(ty, 0)),
                        Shape::Prim(Type::I64 | Type::I8 | Type::U8 | Type::I16 | Type::F32)
                    )
            }
            ExprKind::Cond { .. } => *self.f.shape(ty) == Shape::Fn,
            _ => false,
        };
        let mut made = e;
        while let ExprKind::Cast(inner) = &made.kind {
            made = inner;
        }
        let written = matches!(made.kind, ExprKind::Op(..) | ExprKind::NewArray(_) | ExprKind::Items(_));
        let functions = written && self.f.node(ty).args.iter().any(|a| *self.f.shape(*a) == Shape::Fn);
        // Where a function is called, rustc has to know its type.
        let needed = needed || matches!(made.kind, ExprKind::Lambda { .. }) && self.f.is_pointer(ty);
        if needed || functions { format!(": {}", self.ty_with(ty, null)) } else { String::new() }
    }

    /// Whether what is put into an empty place later tells rustc its type. A number does not, but
    /// for the one that it is with nothing said: an `i32` or an `f64`.
    fn tells(&self, code: &str, kind: &str) -> bool {
        let numbers = ["i8", "i16", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "dyn", "fn"];
        let code = unguarded(code);
        (code == "None" || code.ends_with("::new()"))
            && !kind.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| numbers.contains(&w))
    }

    // ---- simple statements

    fn expr_stmt(&mut self, e: &Expr, tail: &Tail) -> String {
        if let ExprKind::Match { subject, arms } = &e.kind {
            return self.match_(subject, arms, tail, false);
        }
        // Nobody looks at what `stack.pop();` takes out, and there is something to take.
        if let ExprKind::Op(name, args) = &e.kind
            && crate::there::takes(name)
            && self.f.filled.contains(&e.id)
            && matches!(tail, Tail::None | Tail::Next)
        {
            self.surely(e);
            let of = self.container(&args[0], true);
            let code = self.take_code(name, &of);
            let code = code.strip_suffix(".map(|it| it.0)").unwrap_or(&code);
            return match code.split_once(".then(|| ") {
                Some((_, code)) => format!("{};", code.trim_end_matches(')').to_string() + ")"),
                None => format!("{code};"),
            };
        }
        if let (Tail::Assign(n), ExprKind::Assign { target, value }) = (tail, &e.kind)
            && matches!(&target.kind, ExprKind::Local(m) if m == n)
        {
            let ty = self.f.locals[&(self.method.clone(), n.clone())];
            self.top = true;
            return self.own(value, ty);
        }
        // A copy that takes the place of what it is a copy of is the same to everybody.
        if let ExprKind::Assign { target, value } = &e.kind
            && let ExprKind::Op(copy, of) = &value.kind
            && copy == "array.clone"
            && super::expr::same_place(&of[0], target)
            && !self.pooled_node(self.f.of(target))
            && match &target.kind {
                ExprKind::Local(n) => self.locals.get(n).is_some_and(|l| l.mode == Mode::Own && l.declared),
                kind => matches!(kind, ExprKind::Field { .. } | ExprKind::Static { .. }),
            }
        {
            return String::new();
        }
        self.top = true;
        let code = found_first(self.effect(e));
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

    /// Whether an operation in `e` fails where it gets a wrong number, or where something is missing.
    fn ends_program(&self, e: &Expr) -> bool {
        let mut fails = false;
        let mut look = |e: &Expr| {
            let how = crate::failures::panics(self.p, self.f, e);
            fails |= !how.is_empty() && (how[0] == "Null" || matches!(e.kind, ExprKind::Op(..)));
        };
        walk_expr(e, &mut look, &mut |_| {});
        fails
    }

    fn effect_of(&mut self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Assign { target, value } => self.assign(target, value),
            ExprKind::Update { target, op, value, at, .. } => self.update(target, *op, value, at),
            ExprKind::Op(name, args) if name == "iter.next" => self.skipped(args),
            ExprKind::Op(name, args)
                if name == "non_null"
                    && crate::infer::pure(&args[0])
                    && !self.val_there(&args[0], false).null =>
            {
                String::new()
            }
            // Nothing has what is made.
            _ if idle(e) && !self.ends_program(e) => String::new(),
            ExprKind::Op(name, _) if name == "list.get" => self.looked_at(e),
            ExprKind::Op(name, args) => {
                let code = self.op_effect(e, name, args);
                // Nothing looks at what is taken out of a queue.
                code.strip_suffix(".map(|it| it.0)").map(str::to_string).unwrap_or(code)
            }
            ExprKind::Cond { c, t, e: other } => {
                let c = self.cond(c, t);
                let a = self.effect(t);
                self.leave(c.1);
                let b = self.effect(other);
                format!("if {} {{ {a}; }} else {{ {b}; }}", c.0)
            }
            ExprKind::Logic { and, l, r } => {
                let mut c = if *and { (**l).clone() } else { crate::tidy::not(l) };
                // What is new in it is a condition, as the whole is.
                crate::ir::rewrite(&mut c, &mut |part| {
                    if part.id == 0 {
                        part.id = e.id;
                    }
                });
                let c = self.cond(&c, r);
                let then = self.effect(r);
                self.leave(c.1);
                match then.is_empty() {
                    true => self.effect(l),
                    false => format!("if {} {{ {then}; }}", c.0),
                }
            }
            // A number that can be missing has to be there.
            ExprKind::Cast(inner)
                if matches!(inner.ty, Type::Boxed(_)) && e.ty.is_prim() && self.f.null(self.f.of(inner)) =>
            {
                self.prim(e).0
            }
            ExprKind::Cast(inner) => self.effect(inner),
            // Nothing says what it would hold.
            ExprKind::NewArray(_) => {
                let code = self.val(e, false).code;
                format!("let _: {} = {code}", self.ty_with(self.f.of(e), false))
            }
            // What is asked for so that its lack is found.
            _ if self.p.needed.contains(&e.id) && self.ends_program(e) => self.val_there(e, false).code,
            // Nobody takes it, but the object that it is read from has to be there.
            _ if crate::infer::pure(e) => {
                let mut first = None;
                walk_expr(
                    e,
                    &mut |x| {
                        if first.is_none() && crate::failures::absent(self.p, self.f, x) {
                            first = Some(x);
                        }
                    },
                    &mut |_| {},
                );
                let Some(object) = first else { return String::new() };
                let v = self.val(object, false);
                let code = self.solid(v, false).code;
                if code.contains('(') { code } else { String::new() }
            }
            // It ends the program where it fails.
            ExprKind::Binary { op: BinOp::Div | BinOp::Rem, .. } => {
                format!("let _ = {}", self.val(e, false).code)
            }
            _ => self.looked_at(e),
        }
    }

    /// The value where nothing takes it: it is only looked at, for the failure where there is none.
    fn looked_at(&mut self, e: &Expr) -> String {
        let v = self.val(e, false);
        if v.mode == Mode::Place && !self.is_copy(v.ty) { format!("let _ = &{}", v.code) } else { v.code }
    }

    pub fn ret_value(&mut self, e: &Expr) -> String {
        match self.ret.clone() {
            Ret::Nothing | Ret::Made => {
                let code = self.effect(e);
                format!("{{ {code}; }}")
            }
            Ret::Value(ty) if *self.f.shape(ty) == Shape::Stream => self.stream_given(e, ty),
            Ret::Value(ty) => {
                self.top = true;
                let code = self.own(e, ty);
                self.top = false;
                code
            }
            Ret::Lent(_)
                if let ExprKind::Match { subject, arms } = &e.kind
                    && arms.iter().all(|a| yields_last(&a.body)) =>
            {
                self.match_(subject, arms, &Tail::Lent, true)
            }
            Ret::Lent(ty) => {
                let write = self.d.mutable_returns.contains(&self.group);
                let null = self.f.null(ty);
                self.top = true;
                let v = self.val(e, write);
                self.top = false;
                let literal =
                    matches!(e.kind, ExprKind::Null) || self.is_copy(v.ty) || !write && self.is_fixed_list(e);
                let local = matches!(&e.kind, ExprKind::Local(n)
                if self.narrow.get(n).or_else(|| self.locals.get(n)).is_some_and(|l| {
                    l.mode == Mode::Own && !self.is_copy(l.ty)
                }));
                let bare = self.is_counted(ty) && self.is_bare_loan(e);
                if v.mode == Mode::Own && !literal || local || bare {
                    self.repair(Repair::Return(self.group.clone()));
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

    pub fn return_(&mut self, e: Option<&Expr>, tail: bool) -> String {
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
    pub fn last_steps(&self) -> Vec<Vec<Stmt>> {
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
    pub fn leave_with(&mut self, value: &str, tail: bool) -> String {
        let last = self.last_steps();
        let fails = self.fails_here();
        let closure = self.around.iter().rev().find_map(|a| match a {
            Around::Closure { exits, .. } => Some(Some(exits)),
            Around::Function => Some(None),
            _ => None,
        });
        let given = match closure.flatten() {
            Some(exits) if exits.gives_value() => format!("Ok({})", exits.value(value)),
            Some(exits) => format!("Ok({})", exits.other(&Exit::Return)),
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
            && self.failures.fails.contains(&self.failing())
            && matches!(self.ret, Ret::Nothing | Ret::Value(_) | Ret::Lent(_) | Ret::Made)
    }

    /// What every way out of a fallible function without a value ends with.
    pub fn throw(&mut self, e: &Expr, tail: bool) -> String {
        // Something is missing here, whatever the program is given.
        if matches!(&e.kind, ExprKind::Op(name, args) if name == "non_null" && matches!(args[0].kind, ExprKind::Null))
        {
            let class = self.failure_class("Null");
            // This is where the statement hands it on.
            self.chosen.borrow_mut().insert((e.id, class.clone()));
            let fate = self.fate(&class, false);
            if fate == Fate::End {
                return format!("unreachable!(){}", if tail { "" } else { ";" });
            }
            let error = self.library_error(&class, Some("\"a missing value\".to_string()".into()));
            return self.raise(error, None, fate, tail);
        }
        let fate = match &e.ty {
            Type::Class(..) if crate::failures::of_cast(e) => self.cast_fate(),
            Type::Class(c, _) => self.fate(c, false),
            _ => Fate::End,
        };
        if fate == Fate::End
            && let Some(code) = self.panic_text(e)
        {
            // Nobody gets the failure, so that it need not keep what it tells.
            self.panics = true;
            return format!("panic!({code}){}", if tail { "" } else { ";" });
        }
        self.top = true;
        let v = self.val(e, false);
        self.top = false;
        let error = self.to_own(v, Some(e), false, true).0;
        self.raise(error, Some(e), fate, tail)
    }

    pub fn raise(&mut self, error: String, e: Option<&Expr>, fate: Fate, tail: bool) -> String {
        if fate == Fate::Value {
            for a in self.around.iter().rev() {
                match a {
                    Around::Closure { .. } if tail => return format!("Err({error})"),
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
        let shown = if self.d.kinds { ":?" } else { "" };
        if error.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return format!("panic!(\"{{{error}{shown}}}\"){}", if tail { "" } else { ";" });
        }
        format!("panic!(\"{{{shown}}}\", {error}){}", if tail { "" } else { ";" })
    }

    // ---- jumps

    fn label_name(&mut self, core: &str) -> String {
        let base = snake(core.split('#').next().unwrap_or(core));
        self.fresh_label(&base)
    }

    pub fn fresh_label(&mut self, base: &str) -> String {
        let used = |g: &Self, n: &str| {
            g.around.iter().any(|a| match a {
                Around::Loop { rust, next, .. } => rust == n || next.as_ref().is_some_and(|x| x.0 == n),
                Around::Labeled { rust, .. } => rust == n,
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
    pub fn yielded(&mut self, label: &str, v: String, depth: usize) -> String {
        let inside = self.around[depth.min(self.around.len())..].to_vec();
        let closure = inside.iter().rposition(|a| matches!(a, Around::Closure { .. }));
        let leave = |v: &str| match closure.map(|i| &inside[i]) {
            Some(Around::Closure { exits, .. }) => format!("return Ok({});", exits.value(v)),
            _ => format!("break '{label} {v};"),
        };
        let last: Vec<Vec<Stmt>> = inside[closure.unwrap_or_default()..]
            .iter()
            .rev()
            .filter_map(|a| if let Around::Finally(f) = a { Some(f.clone()) } else { None })
            .collect();
        if last.is_empty() {
            return leave(&v);
        }
        let name = self.free_name("result");
        let left = leave(&name);
        let saved = self.around.clone();
        let mut before = String::new();
        for f in &last {
            while !matches!(self.around.pop(), Some(Around::Finally(_)) | None) {}
            before.push_str(&self.block(f, &Tail::None));
        }
        self.around = saved;
        format!("let {name} = {v};\n{before}{left}")
    }

    pub fn jump(&mut self, label: Option<&str>, again: bool) -> String {
        let mut last: Vec<Vec<Stmt>> = Vec::new();
        let mut blocks = false;
        let mut out = None;
        for a in self.around.iter_mut().rev() {
            match a {
                Around::Finally(f) => last.push(f.clone()),
                Around::Closure { exits, .. } => {
                    let given = exits.other(&Exit::Jump(label.map(str::to_string), again));
                    out = Some(format!("return Ok({given});"));
                    break;
                }
                Around::Function => break,
                Around::Labeled { label: l, rust, used } => {
                    if Some(l.as_str()) == label {
                        *used = true;
                        out = Some(format!("break '{rust};"));
                        break;
                    }
                    blocks = true;
                }
                Around::Loop { label: l, rust, used, next } => {
                    if label.is_none() || l.as_deref() == label {
                        if again && let Some((next, used)) = next {
                            *used = true;
                            out = Some(format!("break '{next};"));
                            break;
                        }
                        let named = blocks || next.is_some();
                        *used |= named;
                        let word = if again { "continue" } else { "break" };
                        out = Some(if named { format!("{word} '{rust};") } else { format!("{word};") });
                        break;
                    }
                    blocks = true;
                }
            }
        }
        let Some(code) = out else { return self.error("a jump to nowhere") };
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
                let nothing = without_missing(t, &n);
                let other = self.block(nothing.as_deref().unwrap_or(t), &Tail::None);
                let boxed = mode == Mode::Own && l.boxed;
                // What gets another value later keeps its own name for that.
                let rust = match crate::specialize::assigns(rest, &n) {
                    true => self.other_name(l.ty),
                    false => l.rust.clone(),
                };
                let there = Local { rust: rust.clone(), mode, null: false, boxed, ..l };
                self.narrow.insert(n.clone(), there);
                let word = if mode == Mode::Own { self.mut_word(&key) } else { "" };
                return (let_some(&format!("{word}{rust}"), &subject, &other), 0);
            }
        }
        if e.is_empty()
            && diverges(t)
            && let Some(code) =
                self.there_or_leaves(c, t, rest).or_else(|| self.all_there_or_leaves(c, t, rest))
        {
            return (code, 0);
        }
        if e.is_empty()
            && diverges(t)
            && let Some(place) = super::present::tested(c, false)
            && (matches!(place.kind, ExprKind::Field { .. }) || is_part(place))
        {
            let before = self.aliases.clone();
            if !rest.is_empty()
                && let Some(code) = self.name_field(place, rest, &[])
            {
                let after = std::mem::replace(&mut self.aliases, before);
                let other = self.block(t, &Tail::None);
                self.aliases = after;
                let pattern = code.strip_prefix("let Some(").and_then(|c| c.split_once(") = "));
                let (name, value) = pattern.expect("a pattern");
                return (let_some(name, value, &other), 0);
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
                let (test, b) = super::renewed::renewed(&test.0, &b).unwrap_or((test.0, b));
                if let Some(code) = found_or(&test, &b, &a) {
                    return (code, 0);
                }
                return (format!("if {} {{\n{b}}} else {{\n{a}}}", headed(&test)), 0);
            }
            self.leave(test.1);
        }
        if t.is_empty() && !e.is_empty() && matches!(tail, Tail::None | Tail::Next) {
            let test = self.negated(c).0;
            return (format!("if {} {{\n{}}}", headed(&test), self.block(e, tail)), 0);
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
        let (test, a) = super::renewed::renewed(&test.0, &a).unwrap_or((test.0, a));
        if e.is_empty() {
            return (format!("if {} {{\n{a}}}", headed(&test)), 0);
        }
        let b = self.block(e, tail);
        if let Some(code) = found_or(&test, &a, &b) {
            return (code, 0);
        }
        // What it looks up first is a part of its test.
        let tests = e.split_last().is_some_and(|(last, before)| {
            matches!(last.kind, StmtKind::If { .. })
                && before.iter().all(|s| matches!(s.kind, StmtKind::Let { .. }))
        });
        let chained = b.starts_with("if ") && (tests || e.len() == 1 && super::expr::whole_if(b.trim_end()));
        if chained {
            return (format!("if {} {{\n{a}}} else {}", headed(&test), b.trim_end()), 0);
        }
        (format!("if {} {{\n{a}}} else {{\n{b}}}", headed(&test)), 0)
    }

    // ---- loops

    /// Writes a loop's body with its label where a jump needs it. What comes first is all that goes
    /// before the loop: the label is the last of it. The header is what the loop walks or tests.
    pub fn looped(
        &mut self,
        label: Option<&str>,
        header: &[&Expr],
        body: &[Stmt],
        update: &[Stmt],
    ) -> (String, String) {
        if std::mem::take(&mut self.asking) {
            return Default::default();
        }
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
        let mut code = self.block(body, &Tail::Next);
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
            match taking(&code) {
                Some((head, rest)) => format!("{name}while {head} {{\n{rest}}}"),
                None => format!("{name}loop {{\n{code}}}"),
            }
        } else if after {
            let cond = cond.expect("an endless loop has none");
            // The condition can use what the body declares only by Rust's rules, not by the program's.
            if continues(body, true) {
                let marker = vec![Stmt { line: 0, kind: StmtKind::Block(Vec::new()) }];
                let (name, code) = self.looped(label, &[cond], body, &marker);
                let test = self.negated(cond).0;
                format!("{name}loop {{\n{code}if {test} {{ break; }}\n}}")
            } else {
                // What the body has found out holds for the condition as well.
                let line = cond.line;
                let leave = Stmt { line, kind: StmtKind::Break(None) };
                let test = StmtKind::If { c: cond.clone(), t: Vec::new(), e: vec![leave] };
                let mut whole = body.to_vec();
                whole.push(Stmt { line, kind: test });
                let (name, code) = self.looped(label, &[], &whole, &[]);
                format!("{name}loop {{\n{code}}}")
            }
        } else {
            let cond = cond.expect("an endless loop has none");
            if let Some(code) = self.drain(label, cond, update, body) {
                return code;
            }
            if let Some(code) = self.cursor_loop(label, cond, update, body) {
                return code;
            }
            let mut fewer = body.to_vec();
            let more = if update.is_empty() { None } else { crate::early::sooner(Some(cond), &mut fewer) };
            if let Some(cond) = more {
                return self.loop_(label, Some(&cond), update, &fewer, after);
            }
            let outer = std::mem::take(&mut self.pre);
            let test = self.condition(cond, Then::Loop(body, update));
            self.pre = outer;
            let (name, code) = self.looped(label, &[cond], body, update);
            self.leave(test.1);
            format!("{name}while {} {{\n{code}}}", headed(&test.0))
        };
        self.leave(known);
        code
    }

    /// `for (int i = 0, n = list.size(); i < n; i++)`: a loop that needs no name for how many there are.
    fn bounded(&mut self, s: &Stmt, rest: &[Stmt]) -> Option<(String, usize)> {
        let StmtKind::Let { name, init: Some(init), .. } = &s.kind else { return None };
        let Some(Stmt { kind: StmtKind::Block(block), .. }) = rest.first() else { return None };
        let c = counted(block)?;
        let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
        let mut times = 0;
        walk(rest, &mut |e| times += usize::from(is(e)), &mut |_| {});
        if !is(c.bound) || times != 1 || !self.steady(init, c.body) {
            return None;
        }
        let mut block = block.clone();
        let StmtKind::Loop { cond: Some(cond), .. } = &mut block[1].kind else { return None };
        let ExprKind::Binary { r, .. } = &mut cond.kind else { return None };
        **r = init.clone();
        Some((self.counted(&block)?, 1))
    }

    /// `if (q.isEmpty()) { return; } T x = q.poll();` is `let Some(x) = q.pop_front() else { return };`,
    /// and `if (!q.isEmpty()) { T x = q.poll(); .. }` is `if let Some(x) = q.pop_front() { .. }`.
    fn taken_at_once(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> Option<(String, usize)> {
        let StmtKind::If { c, t, e } = &s.kind else { return None };
        let (queue, holds) = crate::ends::tested(c)?;
        if holds || !e.is_empty() {
            let (there, other) = if holds { (t, e) } else { (e, t) };
            let (locals, narrow, aliases) = (self.locals.clone(), self.narrow.clone(), self.aliases.clone());
            let (name, code, body) = self.taken(queue, there)?;
            let here = self.stmts(&body, tail);
            self.leave(Known { narrow, aliases });
            self.locals = locals;
            let test = format!("let Some({name}) = {code}");
            if other.is_empty() {
                return Some((format!("if {test} {{\n{here}}}"), 0));
            }
            let other = self.block(other, tail);
            let whole = found_or(&test, &here, &other);
            return Some((whole.unwrap_or_else(|| format!("if {test} {{\n{here}}} else {{\n{other}}}")), 0));
        }
        if !diverges(t) {
            return None;
        }
        let other = self.block(t, &Tail::None);
        let (name, code, body) = self.taken(queue, rest)?;
        if let ([Stmt { kind: StmtKind::Return(Some(e)), .. }], Tail::Return) = (&body[..], tail)
            && is_taken(e)
            && let Some(found) = or_leave(&code, &other)
            && let Ret::Value(to) = self.ret
            && self.f.null(to) != found.contains(".ok_or")
            && let (to, of) = (self.ty(to), self.ty(self.f.arg(self.f.of(queue), 0)))
            && (to == of || to == format!("Option<{of}>"))
        {
            return Some((found.trim_end_matches('?').to_string(), rest.len()));
        }
        let first = let_some(&name, &code, &other);
        // What it takes out may be the value of the first statement alone.
        let more = self.stmts(&body, tail);
        Some((format!("{first}\n{more}"), rest.len()))
    }

    /// What the statements take out of the container before anything else: the name for it, the code
    /// that takes it, and the statements with that name. The container has elements that are there.
    fn taken(&mut self, queue: &Expr, body: &[Stmt]) -> Option<(String, String, Vec<Stmt>)> {
        let first = body.first()?;
        let init = taken_first(first, queue)?;
        let elem = self.f.arg(self.f.of(queue), 0);
        if self.f.null(elem) {
            return None;
        }
        let ExprKind::Op(take, _) = &init.kind else { return None };
        // What is taken out has a name already, or gets one.
        let named = match &first.kind {
            StmtKind::Let { name: x, init: Some(whole), .. } if !self.assigned(x) => {
                let ty = self.f.locals[&(self.method.clone(), x.clone())];
                let unboxed = matches!(&whole.kind, ExprKind::Cast(e) if e.id == init.id)
                    && self.is_copy(elem)
                    && self.ty(ty) == self.ty(elem);
                (whole.id == init.id || unboxed).then_some((x, ty))
            }
            _ => None,
        };
        self.surely(init);
        let q = self.container(queue, true);
        let mut code = self.take_code(take, &q);
        let (mut found, body) = if let Some((x, ty)) = named {
            let name = self.declare(x, Local { declared: true, ..Local::new("", Mode::Own, ty) });
            (format!("{}{name}", self.mut_word(x)), body[1..].to_vec())
        } else {
            let id = init.id;
            let name = self.element_name(queue, elem);
            let name = self.free_name(&name);
            let l = Local { declared: true, ..Local::new(&name, Mode::Own, elem) };
            self.locals.insert(TAKEN.into(), l);
            let mut using = body.to_vec();
            crate::ir::rewrite_stmt(&mut using[0], &mut |x| {
                if x.id == id {
                    x.kind = ExprKind::Local(TAKEN.into());
                }
            });
            (name, using)
        };
        if self.is_queue(q.ty)
            && let Some(taken) = code.strip_suffix(".map(|it| it.0)")
        {
            code = taken.to_string();
            found = self.queued_name(q.ty, &found);
        }
        Some((found, code, body))
    }

    /// `while (!q.isEmpty()) { T x = q.poll(); .. }` is `while let Some(x) = q.pop_front() { .. }`.
    fn drain(&mut self, label: Option<&str>, cond: &Expr, update: &[Stmt], body: &[Stmt]) -> Option<String> {
        let ExprKind::Unary { op: UnOp::Not, e } = &cond.kind else { return None };
        let ExprKind::Op(name, args) = &e.kind else { return None };
        if name != "is_empty" || !update.is_empty() {
            return None;
        }
        let queue = &args[0];
        let init = taken_first(body.first()?, queue)?;
        let locals = self.locals.clone();
        let (found, code, rest) = self.taken(queue, body)?;
        let mark = self.looped(label, &[cond, init], &rest, &[]);
        self.locals = locals;
        Some(format!("{}while let Some({found}) = {code} {{\n{}}}", mark.0, mark.1))
    }

    /// `for (int i = a; i < b; i++)` as a range, where nothing else moves `i` or `b`.
    fn counted(&mut self, body: &[Stmt]) -> Option<String> {
        if let Some(l) = letters(body) {
            let (from, to) = (self.prim(l.first).0, self.prim(l.last).0);
            let ty = self.f.locals[&(self.method.clone(), l.name.to_string())];
            let locals = self.locals.clone();
            let rust = self.declare(l.name, Local { declared: true, ..Local::new("", Mode::Own, ty) });
            let round = match (l.up, l.whole) {
                (true, true) => format!("{from}..={to}"),
                (true, false) => format!("{from}..{to}"),
                _ => format!("({to}..={from}).rev()"),
            };
            let round = match l.by {
                1 => round,
                by if l.up => format!("({round}).step_by({by})"),
                by => format!("{round}.step_by({by})"),
            };
            if self.gathered(&Round { pattern: &rust, items: &round, mode: Mode::Own, copy: true }, l.body) {
                return Some(String::new());
            }
            let (mark, code) = self.looped(l.label, &[l.first, l.last], l.body, &[]);
            self.locals = locals;
            let rust = if uses(l.body, l.name) { rust } else { "_".to_string() };
            return Some(format!("{mark}for {rust} in {round} {{\n{code}}}"));
        }
        if let Some(l) = crate::positions::endless(body) {
            return Some(self.endless(&l));
        }
        let c = counted(body)?;
        // What is known of the counter counts on the range.
        if !self.f.positions.ranged(c.step) {
            if !self.steady(c.bound, c.body) {
                return None;
            }
            // A range that goes down names its bound first, but the start is worked out first.
            let begin = Stmt { line: c.start.line, kind: StmtKind::Expr(c.start.clone()) };
            if !c.up && !self.steady(c.bound, &[begin]) {
                return None;
            }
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
            let number = |code: &str| code.trim_start_matches('-').chars().all(|c| c.is_ascii_digit());
            let a = if (typed || *self.f.shape(ty) != Shape::Prim(Type::I32)) && number(&a) && number(&b) {
                format!("{a}_{}", prim(&start.ty))
            } else {
                a
            };
            match (up, test) {
                (true, BinOp::Le) => format!("{a}..={b}"),
                (true, _) => format!("{a}..{b}"),
                (false, BinOp::Ge) => match &start.kind {
                    ExprKind::Binary { op: BinOp::Sub, l, r }
                        if matches!(r.kind, ExprKind::Int(1)) && l.ty == start.ty =>
                    {
                        let end = self.prim(l);
                        format!("({b}..{}).rev()", tight(&end.0, end.1, 36))
                    }
                    _ => format!("({b}..={a}).rev()"),
                },
                (false, _) => match r.kind {
                    ExprKind::Int(n) => format!("({}..={a}).rev()", n + 1),
                    _ => format!("({b} + 1..={a}).rev()"),
                },
            }
        };
        let range = if by == 1 {
            range
        } else if !super::chains::span(&range) {
            format!("{range}.step_by({by})")
        } else {
            format!("({range}).step_by({by})")
        };
        // Going down in steps starts at the top, as `rev` of the whole range does.
        let locals = self.locals.clone();
        if by == 1
            && let Some((first, length)) = whole_way(start, r, test, up)
            && let ExprKind::Op(op, args) = &length.kind
        {
            let code = match op.as_str() {
                "str.len" => {
                    let first = match first {
                        Some(first) => Some(First::At(first)),
                        None => self.from_there(start, &args[0]),
                    };
                    first.and_then(|first| self.each_position(label, name, first, !up, &args[0], body))
                }
                "len" | "array.len" => {
                    let first = match first {
                        Some(first) => Some(First::At(first)),
                        None => self.from_there(start, &args[0]),
                    };
                    first.and_then(|first| self.each_element(label, name, first, !up, &args[0], body))
                }
                _ => None,
            };
            if let Some(code) = code {
                self.locals = locals;
                return Some(code);
            }
        }
        let limits = self.limits.len();
        self.limits.extend(self.limit(&c));
        let natural = up && self.natural(start);
        let rust =
            self.declare(name, Local { size, natural, declared: true, ..Local::new("", Mode::Own, ty) });
        if self.gathered(&Round { pattern: &rust, items: &range, mode: Mode::Own, copy: true }, body) {
            self.limits.truncate(limits);
            return Some(String::new());
        }
        let (mark, code) = self.looped(label, &[r], body, &[]);
        self.limits.truncate(limits);
        self.locals = locals;
        let rust = if uses(body, name) { rust } else { "_".to_string() };
        let vague = if typed { String::new() } else { self.mark(kind) };
        Some(format!("{mark}for {vague}{rust} in {range} {{\n{code}}}"))
    }

    /// The position that a loop through the list begins at, where a variable says it.
    fn from_there(&mut self, start: &Expr, over: &Expr) -> Option<First> {
        let ExprKind::Local(name) = &start.kind else { return None };
        if !self.is_position(name) || !crate::infer::pure(over) {
            return None;
        }
        let sure = crate::rest::never_beyond(&self.p.methods[&self.method], name, over);
        Some(First::From(self.index_code(start).0, sure))
    }

    /// `for (int i = a; ; i++)` as `for i in a..`.
    fn endless(&mut self, l: &crate::positions::Endless) -> String {
        let ty = self.f.locals[&(self.method.clone(), l.name.to_string())];
        let size = self.is_position(l.name);
        let start = if size { self.index_code(l.start) } else { self.prim(l.start) };
        let mut start = tight(&start.0, start.1, 36);
        let kind = Repair::Typed(self.method.clone(), l.name.to_string());
        let typed = self.d.has(&kind);
        if start.chars().all(|c| c.is_ascii_digit()) {
            match size {
                true if typed => start.push_str("_usize"),
                false if typed || *self.f.shape(ty) != Shape::Prim(Type::I32) => {
                    start = format!("{start}_{}", prim(&l.start.ty));
                }
                _ => {}
            }
        }
        let items = if l.by == 1 { format!("{start}..") } else { format!("({start}..).step_by({})", l.by) };
        let locals = self.locals.clone();
        let natural = self.natural(l.start);
        let rust =
            self.declare(l.name, Local { size, natural, declared: true, ..Local::new("", Mode::Own, ty) });
        let (mark, code) = self.looped(l.label, &[l.start], l.body, &[]);
        self.locals = locals;
        let rust = if uses(l.body, l.name) { rust } else { "_".to_string() };
        let vague = if typed { String::new() } else { self.mark(kind) };
        format!("{mark}for {vague}{rust} in {items} {{\n{code}}}")
    }

    /// `for (int i = 0; i < v.length; i++)` that reads of `v` only `v[i]`: the elements themselves,
    /// with their positions if those are used, too. `back`: it starts at the last one. Nothing can change `v` while the loop lends
    /// its elements; rustc says so where something would.
    fn each_element(
        &mut self,
        label: Option<&str>,
        name: &str,
        first: First,
        back: bool,
        over: &Expr,
        body: &[Stmt],
    ) -> Option<String> {
        if !matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array)
            || matches!(first, First::At(10..))
            || !crate::infer::pure(over) && !is_element(over)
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
        // The loop gives the elements that are there: none of them is looked for.
        walk(
            body,
            &mut |e| {
                if moves::same_spot(e, &at) {
                    self.surely(e);
                }
            },
            &mut |_| {},
        );
        let used = positions > reads;
        if used && matches!(first, First::From(..)) {
            return None;
        }
        let ty = self.f.of(&at);
        let core = match &named {
            Some(n) => n.clone(),
            None => format!("{}#{}?", self.element_name(over, ty), path_key(&at)),
        };
        let body = if named.is_some() { &body[1..] } else { body };
        if named.is_some() && !used && first == First::At(0) && !back && reads == 1 {
            return Some(self.each(label, &core, over, body));
        }
        let position = used.then(|| {
            let ty = self.f.locals[&(self.method.clone(), name.to_string())];
            let l = Local { size: true, natural: true, declared: true, ..Local::new("", Mode::Own, ty) };
            self.declare(name, l)
        });
        Some(self.each_of(label, &core, ty, over, body, Some(Element { place: at, position, first, back })))
    }

    /// What to call an element of the list.
    fn element_name(&mut self, over: &Expr, ty: Ty) -> String {
        let list = match &over.kind {
            ExprKind::Local(n) => self.local_name(n),
            ExprKind::Field { name, .. } | ExprKind::Static { name, .. } => snake(name),
            _ => String::new(),
        };
        if let Some(one) = crate::unions::one_of(&list).filter(|one| !one.contains('_')) {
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

    /// `for (int i = 0; i < s.length(); i++)` where `i` only serves to read `s.charAt(i)`: the
    /// characters themselves, with their positions if those are used, too. `back`: from the last one.
    fn each_position(
        &mut self,
        label: Option<&str>,
        name: &str,
        first: First,
        back: bool,
        text: &Expr,
        body: &[Stmt],
    ) -> Option<String> {
        if self.holds_parts(text) {
            return None;
        }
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
        let whole = first == First::At(0);
        // The characters of a text do not know their positions from its end.
        if reads == 0 || others > reads && (back || !whole) || back && !whole {
            return None;
        }
        if !crate::infer::pure(text) || !self.steady(text, body) || self.edited(body, text) {
            return None;
        }
        let v = self.val(text, false);
        let v = self.solid(v, false);
        if self.f.wide(self.f.of(text)) && (others > reads || !whole || self.f.paired) {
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
        let from = tight(&v.code, v.prec, ATOM);
        let (pattern, items) = if others > reads {
            // A place in a text is one of its bytes.
            let mut place = false;
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Op(op, args) = &e.kind
                        && op.starts_with("str.")
                        && op != "str.char_at"
                    {
                        let named = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
                        args.iter()
                            .skip(1)
                            .for_each(|a| walk_expr(a, &mut |e| place |= named(e), &mut |_| {}));
                    }
                },
                &mut |_| {},
            );
            let each = if place { "char_indices()" } else { "chars().enumerate()" };
            (format!("({rust}, {word}{c})"), format!("{from}.{each}"))
        } else {
            let skipped = match first {
                First::At(0) => String::new(),
                First::At(first) => format!(".skip({first})"),
                First::From(first, _) => format!(".skip({first})"),
            };
            (format!("{word}{c}"), format!("{from}.chars(){skipped}{}", if back { ".rev()" } else { "" }))
        };
        if self.gathered(&Round { pattern: &pattern, items: &items, mode: Mode::Own, copy: true }, body) {
            self.chars.pop();
            self.names_used.remove(&c);
            return Some(String::new());
        }
        let (mark, code) = self.looped(label, &[text], body, &[]);
        self.chars.pop();
        self.names_used.remove(&c);
        Some(format!("{mark}for {pattern} in {} {{\n{code}}}", headed(&items)))
    }

    /// Whether `over` names the same list all through a loop with the body, which can go by its
    /// indices then.
    fn stays(&self, over: &Expr, body: &[Stmt]) -> bool {
        fn named(e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
                ExprKind::Field { obj, .. } => named(obj),
                ExprKind::Index { array, index } => named(array) && crate::infer::pure(index),
                ExprKind::Op(op, args) => op == "list.get" && named(&args[0]) && crate::infer::pure(&args[1]),
                _ => false,
            }
        }
        let inside = matches!(over.kind, ExprKind::Index { .. } | ExprKind::Op(..));
        matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array | Shape::Deque)
            && named(over)
            && !self.changes(&Then::Body(body), over)
            && !(inside && self.plan.touches.changes(self.p, body, over))
    }

    /// Whether running `body` leaves the value of `e` as it is.
    pub fn steady(&self, e: &Expr, body: &[Stmt]) -> bool {
        // A quotient is not pure, since it can fail, but it is the same each time. So is an element.
        fn calm(e: &Expr) -> bool {
            crate::infer::pure(e)
                || e.ty.is_int() && is_element(e)
                || match &e.kind {
                    ExprKind::Binary { l, r, .. } => calm(l) && calm(r),
                    // The length of an element.
                    ExprKind::Op(name, args) if matches!(name.as_str(), "len" | "array.len") => {
                        is_element(&args[0])
                    }
                    _ => false,
                }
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
                        || !self.calls_with(body, self.plan.unseen_assigns.contains(&key), &|k| {
                            self.plan.assigns(k, &key)
                        }) && !assigns_static(body, &key);
                }
                ExprKind::Op(name, args) if matches!(name.as_str(), "len" | "is_empty" | "str.len") => {
                    let Some(t) = self.f.exprs[args[0].id as usize] else { return };
                    ok &= !self.resized(body, self.f.root(t.node), &args[0]);
                }
                ExprKind::Op(name, args) if name == "array.len" => {
                    let Some(t) = self.f.exprs[args[0].id as usize] else { return };
                    // An array has its length for ever, but for one that is a list now.
                    if matches!(args[0].kind, ExprKind::Index { .. }) || self.f.grows(t) {
                        ok &= !self.resized(body, self.f.root(t.node), &args[0]);
                    }
                }
                _ if x.ty.is_int() && is_element(x) => ok &= !self.plan.touches.changes(self.p, body, x),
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

    /// Whether the local only ever has containers that the method makes for it, which nothing else is.
    fn made_apart(&self, local: &str) -> bool {
        let Some(m) = self.p.methods.get(&self.method) else { return false };
        let (mut made, mut other) = (false, m.params.iter().any(|p| p.name == local));
        let mut see = |value: &Expr| match crate::touches::fresh(value) {
            true => made = true,
            false => other = true,
        };
        let mut given = Vec::new();
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| match &e.kind {
                ExprKind::Assign { target, value } if is_local(target, local) => given.push(&**value),
                _ => {}
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, init: Some(e), .. } if name == local => see(e),
                _ => {}
            },
        );
        given.into_iter().for_each(see);
        made && !other
    }

    /// Whether the two locals cannot be the same container: one is made here, and the other one was
    /// there before, or is made here too.
    fn unlike_locals(&self, a: &Expr, b: &Expr) -> bool {
        let (ExprKind::Local(a), ExprKind::Local(b)) = (&a.kind, &b.kind) else { return false };
        let given = |n: &str| {
            let m = self.p.methods.get(&self.method)?;
            let assigned = crate::specialize::assigns(m.body.as_deref().unwrap_or_default(), n);
            Some(m.params.iter().any(|p| p.name == n) && !assigned)
        };
        a != b && self.made_apart(a) && (given(b) == Some(true) || self.made_apart(b))
    }

    /// Whether running `body` can change how many elements the container `of` has, or another one of
    /// its kind `node` that it could be.
    pub fn resized(&self, body: &[Stmt], node: u32, of: &Expr) -> bool {
        let mut found = false;
        walk(
            body,
            &mut |e| {
                if let ExprKind::Op(name, args) = &e.kind
                    && crate::plan::resizes(name)
                    && let Some(t) = args.first().and_then(|a| self.f.exprs[a.id as usize])
                {
                    found |= self.f.root(t.node) == node && !self.unlike_locals(&args[0], of);
                }
                found |= crate::plan::exchanged(self.f, e) == Some(node);
            },
            &mut |_| {},
        );
        let unseen = self.plan.unseen_resizes.contains(&node);
        found || self.calls_with(body, unseen, &|k| self.plan.resizes(k, node))
    }

    /// Whether something in `body` calls a method that passes the test, or a function value, where
    /// one of these does it.
    fn calls_with(&self, body: &[Stmt], unseen: bool, test: &dyn Fn(&MethodKey) -> bool) -> bool {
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
                ExprKind::Op(name, _) if name == "call" => found |= unseen,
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
        // A copy that the loop goes over, so that it can change the list meanwhile, says nothing where
        // nothing does.
        if let ExprKind::Op(op, args) = &over.kind
            && matches!(op.as_str(), "list.copy" | "list.frozen_copy" | "deque.copy")
            && let [of] = &args[..]
            && self.f.of(of).node != self.f.of(over).node
            && (fresh(of) || !self.changes(&Then::Body(body), of) && !self.changes_inside(of, body))
        {
            return self.each_in(label, name, ty, of, body, element, counter);
        }
        self.lend_sorted(over, body);
        // From the last entry to the first.
        let (entries, back) = match &over.kind {
            ExprKind::Op(op, args) if op == "list.reversed" => (&args[0], true),
            _ => (over, false),
        };
        if let ExprKind::Op(op, args) = &entries.kind
            && op == "map.entries"
            && let Some(code) = self.each_entry(label, name, (&args[0], back), over, body)
        {
            return code;
        }
        if let Some(code) = self.each_tuple(label, name, over, body) {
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
        let apart = self.d.has(&Repair::ByIndex(over.id)) && element.is_none();
        if apart && self.stays(over, body) {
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
            let (shown, walked) = numbered(counter, First::At(0), format!("{word}{rust}"), v.code, Mode::Own);
            return format!("{tag}for {shown} in {mark}{} {{\n{code}}}", headed(&walked));
        }
        let named = if element.is_none() && counter.is_none() {
            self.named_items(over, name, body, write)
        } else {
            None
        };
        let mut items = named.unwrap_or_else(|| self.items(over, write));
        // The loop has a copy of its own of what its body changes.
        if apart && items.mode != Mode::Own && !items.temp {
            let elem = items.elem;
            let code = match items.code.strip_prefix('&') {
                Some(whole) if !whole.starts_with("mut ") && !items.pair => {
                    self.not_apart(elem);
                    format!("{whole}.clone()")
                }
                None if items.code.ends_with(".unwrap()") && !items.pair => {
                    self.not_apart(elem);
                    format!("{}.clone()", items.code)
                }
                _ => {
                    let list = matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array);
                    let code = if items.pair { items.code } else { stepped(items.code, items.mode) };
                    match code.strip_suffix(".iter()").filter(|_| list && !items.pair) {
                        Some(whole) => {
                            self.not_apart(elem);
                            super::queues::to_vec(whole)
                        }
                        None => {
                            format!("{}.collect::<Vec<_>>()", self.owned_items(Items { code, ..items }, elem))
                        }
                    }
                }
            };
            items = Items { temp: true, ..Items::own(code, elem) };
        }
        if let ExprKind::Items(list) = &over.kind
            && self.is_position(name)
        {
            let list: Vec<String> = list.iter().map(|i| self.index(i)).collect();
            items.code = format!("[{}]", list.join(", "));
        }
        let mark = if items.temp { String::new() } else { self.mark(Repair::ByIndex(over.id)) };
        let owned = self.assigned(name) || self.d.has(&Repair::Own(self.method.clone(), name.to_string()));
        let copy = self.is_copy(items.elem);
        let plain = element.is_none() && counter.is_none() && !owned && self.f.null(items.elem);
        let there = if plain { only_there(body, name) } else { None };
        if there.is_some() {
            items.code = format!("{}.flatten()", stepped(items.code, items.mode));
        }
        let null = self.f.null(items.elem) && there.is_none();
        let boxed = there.is_some() && self.in_box(items.elem, true);
        let body = there.as_deref().unwrap_or(body);
        // A loan is enough for the fields of an object.
        let looks = copy
            && element.is_none()
            && !null
            && !write
            && !owned
            && matches!(self.f.shape(items.elem), Shape::Class(c) if !self.pooled(c) && self.family(c).form != Form::Constants)
            && only_parts(body, name);
        let (pattern, mode) = if items.mode == Mode::Own {
            ("", Mode::Own)
        } else if looks {
            ("", Mode::Ref)
        } else if copy && (!write || items.mode == Mode::Ref) {
            ("&", Mode::Own)
        } else if null {
            // The name is a loan of the whole `Option`, not an `Option` of a loan.
            ("", Mode::Place)
        } else {
            ("", items.mode)
        };
        // The loan of an element that can be missing is one of the `Option` itself, as of a field.
        let lent = mode == Mode::Ref && !items.strs && null;
        let mut again = String::new();
        let item = matches!(over.kind, ExprKind::Local(_))
            && matches!(self.f.shape(self.f.of(over)), Shape::List | Shape::Array | Shape::Deque);
        let rust = self.declare(
            name,
            Local {
                null,
                boxed,
                declared: true,
                item,
                lent: null && !copy && mode != Mode::Own && !owned,
                string: (mode == Mode::Ref && !owned && !lent).then_some(!items.strs),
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
            Some(literal) if super::expr::is_literal(over) => literal.to_string(),
            _ => items.code,
        };
        // Rust can ask what kind of numbers a literal holds, which its first one can say.
        let mut kind = String::new();
        let walked = match self.f.shape(items.elem) {
            Shape::Prim(t) if t.is_number() && super::expr::is_literal(over) => {
                let typed = Repair::Typed(self.method.clone(), name.to_string());
                let first = walked.strip_prefix('[').and_then(|r| r.split([',', ']']).next()).unwrap_or("");
                if !self.d.has(&typed) {
                    kind = self.mark(typed);
                    walked
                } else if first.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit()) {
                    walked.replacen(first, &format!("{first}_{}", prim(t)), 1)
                } else {
                    walked
                }
            }
            _ => walked,
        };
        let (position, first) =
            element.as_ref().map_or((None, First::At(0)), |e| (e.position.clone(), e.first.clone()));
        let position = position.as_deref().or(counter);
        let whole = first == First::At(0);
        let (shown, walked) = numbered(position, first, shown, walked, items.mode);
        let walked = match element.as_ref().is_some_and(|e| e.back) {
            true if position.is_none() && whole => stepped(walked, items.mode) + ".rev()",
            true => walked + ".rev()",
            false => walked,
        };
        // A chain lends an element that can be missing as a whole, which its steps do not expect.
        if again.is_empty() && mode != Mode::Place {
            let round = Round { pattern: &shown, items: &walked, mode: items.mode, copy };
            if self.gathered(&round, body) {
                return String::new();
            }
        }
        self.goal = None;
        let (tag, code) = self.looped(label, &[over], body, &[]);
        let inner_mark = if mode == Mode::Own {
            String::new()
        } else if element.is_none() && self.liftable(over, body) {
            self.mark(Repair::Lift(over.id))
        } else {
            self.local_mark(name, items.elem)
        };
        let (before, walked) = out_of_head(walked.strip_suffix(".into_iter()").unwrap_or(&walked));
        format!("{before}{tag}for {kind}{shown} in {mark}{inner_mark}{} {{\n{again}{code}}}", headed(&walked))
    }

    /// `[&a, &b]`, for a loop over objects that have places of their own and stay there.
    fn named_items(&mut self, over: &Expr, name: &str, body: &[Stmt], write: bool) -> Option<Items> {
        let list = super::expr::is_literal(over).then(|| super::expr::listed(over))?;
        let elem = self.f.arg(self.f.of(over), 0);
        let object = matches!(self.f.shape(elem), Shape::Class(c)
            if !self.is_exception(c) && !self.is_shared(c) && !self.pooled(c));
        if !object
            || self.is_copy(elem)
            || self.f.null(elem)
            || self.assigned(name)
            || self.d.has(&Repair::Own(self.method.clone(), name.to_string()))
        {
            return None;
        }
        let mut places = HashSet::new();
        for i in list {
            let mut at = i;
            while let ExprKind::Field { obj, .. } = &at.kind {
                at = obj;
            }
            let ExprKind::Local(of) = &at.kind else { return None };
            // What the loop changes is not in the way of itself.
            let alone = !write || std::ptr::eq(at, i) && places.insert(of) && !uses(body, of);
            if !alone || self.narrow.contains_key(of) {
                return None;
            }
        }
        let mut codes = Vec::new();
        for i in list {
            let v = self.val(i, write);
            codes.push(if write { self.adapt_mut(v, false) } else { self.adapt_ref(&v, false) });
        }
        let mode = if write { Mode::Mut } else { Mode::Ref };
        let code = format!("[{}]", codes.join(", "));
        Some(Items { mode, temp: true, ..Items::own(code, elem) })
    }

    /// A copy of a value of the type is made: what changes has to be shared instead.
    pub fn not_apart(&mut self, t: Ty) {
        if !self.is_copy(t) && !self.is_value(t) {
            match self.sharing(t) {
                Some(r) => self.repair(r),
                None => {
                    self.error("a copy of something that changes".to_string());
                }
            }
        }
    }

    /// Whether running `body` can change what is in the container.
    fn changes_inside(&self, container: &Expr, body: &[Stmt]) -> bool {
        let looks = ExprKind::Op("len".into(), vec![container.clone()]);
        let looks = Expr { id: 0, ty: Type::I32, line: container.line, kind: looks };
        self.plan.touches.changes(self.p, body, &looks)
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
        self.failures.observed.iter().any(|(m, around)| {
            ["ArrayIndex", "Index", "TextIndex", "Arithmetic"].iter().any(|k| {
                let sees = |c: &String| self.failures.takes(self.p, m, c, around);
                self.p.failures.get(*k).is_some_and(sees)
            })
        })
    }

    /// Whether no failure that something catches leaves the statements.
    pub fn unseen_failures(&self, body: &[Stmt]) -> bool {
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
        let copied = !write && self.is_copy(elem);
        let mode = match (owned || copied, write) {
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
        let again =
            if owned && !copied { format!("let {word}{rust} = {rust}.clone();\n") } else { String::new() };
        let rust = match (copied, word.is_empty()) {
            (true, true) => format!("&{rust}"),
            // `&mut x` would be another pattern.
            (true, false) => format!("&({word}{rust})"),
            _ => rust,
        };
        let (tag, code) = self.looped(label, &[over], body, &[]);
        let (word, lend) = if write { ("mut ", "&mut ") } else { ("", "&") };
        let (shown, walked) = numbered(counter, First::At(0), rust, format!("{lend}{lifted}"), mode);
        let (take, back) = taken_out(&v.code);
        format!(
            "let {word}{lifted} = {take};\n{tag}for {shown} in {mark}{walked} {{\n{again}{code}}}\n{back} = {lifted};",
        )
    }

    /// Finds out whether the loop can go over sorted loans of what it copies to sort it.
    fn lend_sorted(&mut self, over: &Expr, body: &[Stmt]) {
        let copy = match &over.kind {
            ExprKind::Op(op, args) if matches!(op.as_str(), "map.entries" | "map.keys") => &args[0],
            _ => over,
        };
        if let ExprKind::Op(op, _) = &copy.kind
            && matches!(op.as_str(), "map.copy_tree" | "set.copy_tree")
            && !self.plan.touches.changes(self.p, body, copy)
        {
            self.lent_copies.insert(copy.id);
        }
    }

    /// A loop over a map's entries, which has names for their keys and values.
    fn each_entry(
        &mut self,
        label: Option<&str>,
        name: &str,
        (map, back): (&Expr, bool),
        over: &Expr,
        body: &[Stmt],
    ) -> Option<String> {
        let mut parts = 0;
        let mut all = 0;
        let mut names: [Option<String>; 2] = [None, None];
        let mut values: Vec<String> = vec![format!("{name}.value")];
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
                    values.extend((op == "entry.value").then(|| x.clone()));
                }
            },
        );
        // The entry as a whole is its key and its value again.
        if parts != all {
            if sets {
                return None;
            }
            used = [true, true];
        }
        let exclusive = |n: String| self.d.exclusive_locals.contains(&(self.method.clone(), n));
        let write = sets || values.into_iter().any(exclusive);
        let sorted = if write { None } else { self.sorted_loans(map) };
        let mut m = sorted.unwrap_or_else(|| self.container(map, write));
        if let Some(fields) = self.document_items(over) {
            m.code = fields.code;
        }
        let base = tight(&m.code, m.prec, ATOM);
        let [kt, vt] = [self.f.arg(m.ty, 0), self.f.arg(m.ty, 1)];
        // A map that nothing else has gives its keys and values away.
        let own = m.mode == Mode::Own;
        let part = |g: &mut Self, i: usize, t: Ty, base: &str| -> Local {
            let word = names[i].clone().unwrap_or_else(|| base.to_string());
            let rust = g.free_name(&word);
            let copy = g.is_copy(t);
            let mode = if copy || own {
                Mode::Own
            } else if i == 1 && write {
                Mode::Mut
            } else if g.f.null(t) {
                // The loan of what can be missing is one of the `Option` itself.
                Mode::Place
            } else {
                Mode::Ref
            };
            g.names_used.insert(rust.clone());
            Local { null: g.f.null(t), declared: true, ..Local::new(&rust, mode, t) }
        };
        let k = part(self, 0, kt, "key");
        // `ages` holds each `age`.
        let of = base.rsplit('.').next().unwrap_or(&base);
        let one = crate::unions::singular(of);
        let word = one.len() > 2 && one.chars().all(|c| c.is_lowercase() || c == '_');
        let named = one != of && word && !super::named::is_keyword(&one);
        let mut v = part(self, 1, vt, if named { &one } else { "value" });
        let shown = |used: bool, l: &Local, copied: bool| {
            if !used {
                "_".to_string()
            } else if copied {
                format!("&{}", l.rust)
            } else {
                l.rust.clone()
            }
        };
        let pattern_k = shown(used[0], &k, k.mode == Mode::Own && !own);
        let mut pattern_v = shown(used[1], &v, v.mode == Mode::Own && !write && !own);
        if own && write && used[1] {
            pattern_v.insert_str(0, "mut ");
        }
        if v.mode == Mode::Own && write && !own {
            v.rust = format!("*{}", v.rust);
        }
        let (kn, vn) = (k.rust.clone(), v.rust.trim_start_matches('*').to_string());
        let entry = Local { entry: Some((Box::new(k), Box::new(v))), ..Local::new("", Mode::Own, m.ty) };
        self.locals.insert(name.to_string(), entry);
        let mark = self.mark(Repair::ByIndex(over.id));
        let by_copy = self.d.has(&Repair::ByIndex(over.id));
        let source = match m.mode {
            Mode::Own => m.code.clone(),
            _ if by_copy => format!("&{base}.clone()"),
            Mode::Place if write => format!("&mut {base}"),
            Mode::Place => format!("&{base}"),
            _ => m.code.clone(),
        };
        // Only one side is used: the map's own view of it.
        let (pattern, items) = if source.starts_with('&') && !write && used[0] != used[1] {
            let (view, l) = if used[0] { ("keys", pattern_k) } else { ("values", pattern_v) };
            let turned = if back { ".rev()" } else { "" };
            (l, format!("{}.{view}(){turned}", source.trim_start_matches('&')))
        } else {
            let items = match (back, source.strip_prefix("&mut "), source.strip_prefix('&')) {
                (false, ..) => source,
                (true, Some(place), _) => format!("{place}.iter_mut().rev()"),
                (true, None, Some(place)) => format!("{place}.iter().rev()"),
                (true, None, None) if m.mode == Mode::Own => format!("{base}.into_iter().rev()"),
                (true, None, None) => format!("{base}.iter().rev()"),
            };
            (format!("({pattern_k}, {pattern_v})"), items)
        };
        let round = Round { pattern: &pattern, items: &items, mode: m.mode, copy: false };
        let gathered = self.gathered(&round, body);
        let (tag, code) = if gathered { Default::default() } else { self.looped(label, &[over], body, &[]) };
        self.names_used.remove(&kn);
        self.names_used.remove(&vn);
        Some(format!("{tag}for {pattern} in {mark}{} {{\n{code}}}", headed(&items)))
    }

    // ---- failures

    // ---- matches

    /// The constant that the program names in place of the value, `OPERATOR => ..`, if it is of the type
    /// that is matched.
    fn label(&mut self, e: &Expr, on: Ty) -> Option<String> {
        let key = self.p.labels.get(&e.id)?.clone();
        let ty = *self.f.statics.get(&key)?;
        let fits = match e.kind {
            ExprKind::Int(_) | ExprKind::Char(_) => self.ty(ty) == self.ty(on),
            ExprKind::Str(_) => *self.f.shape(on) == Shape::Str && *self.f.shape(ty) == Shape::Str,
            _ => false,
        };
        if !fits || self.f.null(ty) || self.constant(&key.0, &key.1) != Some(false) {
            return None;
        }
        self.statics_used.insert(key.clone());
        Some(super::shout(&self.static_name(&key.0, &key.1)))
    }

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
        let class = match self.f.shape(on) {
            Shape::Class(c) => Some(c.clone()),
            _ => None,
        };
        let write = class
            .as_ref()
            .is_some_and(|c| self.family(c).form == Form::Enum && !self.pooled(c) && !self.is_shared(c))
            && arms.iter().flat_map(|a| &a.pats).any(|p| self.is_pattern_changed(p));
        let v = self.val(subject, write);
        let there: Vec<Arm>;
        let (arms, has_null) = if has_null && !v.null {
            // What is there needs no arm for nothing.
            let mut left = arms.to_vec();
            left.retain_mut(|a| {
                let before = a.pats.len();
                a.pats.retain(|p| !matches!(p, Pat::Null));
                before == 0 || !a.pats.is_empty()
            });
            there = left;
            (&there[..], false)
        } else {
            (arms, has_null)
        };
        let v = if has_null { v } else { self.solid(v, write) };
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
            let own = copy || v.mode == Mode::Own;
            let (code, mode) = match (own, write) {
                (true, _) => (v.code.clone(), Mode::Own),
                (_, true) => (self.adapt_mut(v.clone(), v.null), Mode::Mut),
                _ => (self.adapt_ref(&v, v.null), Mode::Ref),
            };
            let word = if own && write { "mut " } else { "" };
            pre = format!("let {word}{name} = {code};\n");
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
        let shared = class.as_ref().is_some_and(|c| self.is_shared(c));
        let text = match (&class, form) {
            (Some(_), Some(Form::Constants)) => v.code.clone(),
            (Some(_), _) if shared && has_null => self.lend_counted(subject, v.clone()),
            (Some(_), Some(form)) if shared && form != Form::Flat => self.behind_count(subject, &v),
            (Some(_), Some(Form::Flat)) if !has_null => format!("{object}.kind"),
            (Some(_), _) if has_null && write => self.adapt_mut(v.clone(), true),
            (Some(_), _) if has_null => self.adapt_ref(&v, true),
            (Some(_), _) if v.mode == Mode::Ref || v.mode == Mode::Mut => format!("*{base}"),
            (Some(_), _) => object.clone(),
            _ if self.is_text(on) => {
                if v.null {
                    self.adapt_ref(&v, true)
                } else if v.mode == Mode::Place && !self.is_copy(v.ty)
                    || v.mode == Mode::Own && !self.is_copy(v.ty)
                    || subject_local.as_ref().is_some_and(|l| l.item && self.f.dynamic(l.ty))
                    // A field that a pattern gave a name.
                    || matches!(subject.kind, ExprKind::Field { .. })
                        && self.f.dynamic(v.ty)
                        && v.code.chars().all(|c| c.is_alphanumeric() || c == '_')
                {
                    format!("{base}.as_str()")
                } else {
                    v.code.clone()
                }
            }
            _ => v.code.clone(),
        };
        let _ = single;
        let said = !self.is_size(subject);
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
        // The code of the arms, if there is one for all values.
        let mut only = None;
        // Nothing is matched by an arm that came before.
        let mut missing = false;
        // The default takes what no other arm does, wherever it is written.
        let is_default = |a: &Arm| a.pats.iter().any(|p| matches!(p, Pat::Default));
        let (last, first): (Vec<&Arm>, Vec<&Arm>) = arms.iter().partition(|a| is_default(a));
        for a in first.into_iter().chain(last) {
            let default = is_default(a);
            if !open
                || default && !everything.is_empty() && covered.is_superset(&everything) && a.guard.is_none()
            {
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
                        write,
                        said,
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
            if !open && code.is_empty() {
                let whole = one || !value || syn::parse_str::<syn::Expr>(&body).is_ok();
                only = Some(if whole { body.clone() } else { format!("{{\n{body}\n}}") });
            }
            if one {
                code.push_str(&format!("{}{guard} => {body},\n", super::matches::one_of(&pats)));
            } else {
                code.push_str(&format!("{}{guard} => {{\n{body}\n}}\n", super::matches::one_of(&pats)));
            }
        }
        let all = !everything.is_empty() && covered.is_superset(&everything);
        if open && !all {
            let exhaustive = value
                || match tail {
                    Tail::None | Tail::Next | Tail::Assign(_) => false,
                    Tail::Return => !matches!(self.ret, Ret::Nothing | Ret::Made),
                    Tail::Yield(_) | Tail::Lent => true,
                };
            if exhaustive {
                code.push_str("_ => unreachable!(),\n");
            } else {
                // The program goes on after the match, which can be the end of the function.
                let end = self.block(&[], tail);
                code.push_str(&format!("_ => {{{}}}\n", end.trim_end()));
            }
        }
        if let Some(code) = only.filter(|_| pre.is_empty() && crate::simplify::pure(subject)) {
            code
        } else if pre.is_empty() {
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
        let loan = if m.write { "&mut " } else { "&" };
        let object = |s: String| some(if lent && s != "_" { format!("{loan}{s}") } else { s });
        match p {
            Pat::Default => "_".to_string(),
            Pat::Null => "None".to_string(),
            Pat::Const(e) => {
                if let ExprKind::Enum { name, .. } = &e.kind
                    && sure
                {
                    covered.insert(name.clone());
                }
                if let Some(name) = self.label(e, on).filter(|_| m.said) {
                    return some(name);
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
                        let changed = |g: &Self, name: &str| m.write && g.is_changed(n, name);
                        let used = |name: &str| field_used(n, name, m);
                        let (pattern, fields) = self.taken_apart(&members[0], &used, &changed);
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
                        let (pattern, found) = self.taken_apart(class, &used, &|_, _| false);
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
                        let inner = Matched {
                            local: Some(l),
                            null,
                            write: false,
                            said: true,
                            body: m.body,
                            guard: m.guard,
                        };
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
                            let write = !copy && m.write && self.is_name_changed(n);
                            let l = self.field_local(&rust, t, null, boxed);
                            let mode = if write && l.mode == Mode::Ref { Mode::Mut } else { l.mode };
                            self.locals.insert(n.clone(), Local { mode, ..l });
                            if !bound(n, m) {
                                parts.push(format!("{f}: _"));
                                continue;
                            }
                            let by = match (copy, write) {
                                (true, _) => "",
                                (_, true) => "ref mut ",
                                _ => "ref ",
                            };
                            parts.push(if rust == f {
                                format!("{by}{f}")
                            } else {
                                format!("{f}: {by}{rust}")
                            });
                        }
                        _ => {
                            let write = m.write && self.is_pattern_changed(sub);
                            let inner = Matched {
                                local: None,
                                null,
                                write,
                                said: true,
                                body: m.body,
                                guard: m.guard,
                            };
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
        if self.family(class).form == Form::Enum || fields.iter().any(|f| self.varied(class, f)) {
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
            let inner = Matched { local: None, null, write: false, said: true, body: m.body, guard: m.guard };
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
        let kinds = self.family(class).form == Form::Enum;
        for (name, sub) in fields.iter().zip(subs) {
            let (t, null) = self.repr_of_field(class, name);
            let steady = !self.plan.written_fields.contains(&(class.to_string(), name.clone()));
            let f = snake(name);
            match sub {
                Pat::Default | Pat::Type { bind: None, .. } if self.always(sub) => continue,
                _ if !steady || null || !self.is_copy(t) || !(kinds || self.varied(class, name)) => {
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
                    let inner =
                        Matched { local: None, null, write: false, said: true, body: m.body, guard: m.guard };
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

    /// What rustc finds wrong with a loan of what a kind holds goes away with the field beside the
    /// kind. `fields`: those that are lent there, by their names in Rust.
    pub fn level_mark(&mut self, class: &str, fields: &[String]) -> String {
        let family = self.family(class).name.clone();
        if self.pooled(class) && !self.members_of(&family).iter().any(|m| self.holds_one(m)) {
            return self.mark(Repair::Parts(family));
        }
        fields.iter().map(|f| self.mark(Repair::Level(family.clone(), f.clone()))).collect()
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
            let string = (self.is_text(t) && self.f.dynamic(t) && !boxed).then_some(true);
            Local { boxed, string, ..Local::new(rust, Mode::Ref, t) }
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

    /// Whether something changes the local that a pattern gives, other than a number.
    fn is_name_changed(&self, n: &str) -> bool {
        let has = |set: &HashSet<(MethodKey, String)>| set.contains(&(self.method.clone(), n.to_string()));
        has(&self.d.exclusive_locals) || has(&self.d.mutable_locals)
    }

    /// Whether something changes what the field of the object holds, which a pattern gives a name.
    fn is_changed(&self, n: &str, field: &str) -> bool {
        self.d.exclusive_locals.contains(&(self.method.clone(), format!("{n}.{field}")))
    }

    /// Whether something is changed through a name that the pattern gives.
    fn is_pattern_changed(&self, p: &Pat) -> bool {
        match p {
            Pat::Type { class: Type::Class(c, _), bind: Some(n) } => {
                let fields =
                    super::items::lineage(self.p, c).into_iter().filter_map(|c| self.p.classes.get(&c));
                self.is_name_changed(n) || fields.flat_map(|c| &c.fields).any(|f| self.is_changed(n, &f.name))
            }
            Pat::Type { bind: Some(n), .. } => self.is_name_changed(n),
            Pat::Record { subs, .. } => subs.iter().any(|p| self.is_pattern_changed(p)),
            _ => false,
        }
    }

    /// The pattern that takes an object of `class` apart, and its fields as locals.
    pub fn taken_apart(
        &mut self,
        class: &str,
        used: &dyn Fn(&str) -> bool,
        changed: &dyn Fn(&Self, &str) -> bool,
    ) -> (String, HashMap<String, Local>) {
        let form = self.family(class).form;
        let mut fields = Vec::new();
        for c in super::items::lineage(self.p, class) {
            fields.extend(self.p.classes[&c].fields.iter().map(|f| (c.clone(), f.clone())));
        }
        if form == Form::Flat {
            fields.retain(|(c, f)| self.varied(c, &f.name));
        }
        let mut parts = Vec::new();
        let mut out = HashMap::new();
        for (owner, f) in &fields {
            if !used(&f.name) {
                continue;
            }
            let (t, null) = self.repr_of_field(owner, &f.name);
            let boxed = self.field_boxed(owner, &f.name);
            let base = snake(&f.name);
            let rust = self.free_name(&self.bound_name(owner, &f.name));
            let copy = self.is_copy(t);
            // Where something else changes the object, a name for what it held goes stale.
            let level = form == Form::Flat && !copy;
            let mark =
                if level { self.level_mark(class, std::slice::from_ref(&base)) } else { String::new() };
            let write = !copy && changed(self, &f.name);
            let by = match (copy, write) {
                (true, _) => String::new(),
                (_, true) => "ref mut ".to_string(),
                _ => format!("{mark}ref "),
            };
            parts.push(if rust == base { format!("{by}{base}") } else { format!("{base}: {by}{rust}") });
            let l = self.field_local(&rust, t, null, boxed);
            let mode = if write && l.mode == Mode::Ref { Mode::Mut } else { l.mode };
            out.insert(f.name.clone(), Local { mode, ..l });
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
    /// Something is changed through a name of the pattern.
    write: bool,
    /// The value is of the type that the program gives it, and not a position.
    said: bool,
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

/// Whether the statements use the object `name` only for its fields and its methods.
fn only_parts(body: &[Stmt], name: &str) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let (mut parts, mut all) = (0, 0);
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Field { obj, .. } if is_it(obj) => parts += 1,
            ExprKind::Call { recv: Some(obj), .. } if is_it(obj) => parts += 1,
            _ => all += usize::from(is_it(e)),
        },
        &mut |_| {},
    );
    parts == all
}

/// What a loop goes over, without the block it starts with: the statements of the block, which go
/// before the loop, and the rest. The head of a loop cannot start with a block.
fn out_of_head(walked: &str) -> (String, String) {
    let whole = || (String::new(), walked.to_string());
    if !walked.starts_with('{') {
        return whole();
    }
    let Some(end) = super::closing(walked) else { return whole() };
    let (inside, rest) = (&walked[1..end], &walked[end + 1..]);
    let mut depth = 0;
    let last = inside.char_indices().rev().find(|(_, c)| {
        depth += i32::from(")]}".contains(*c)) - i32::from("([{".contains(*c));
        depth == 0 && *c == ';'
    });
    let Some((last, _)) = last else { return whole() };
    let (first, value) = (inside[..=last].trim(), inside[last + 1..].trim());
    let value = if rest.is_empty() { value.to_string() } else { format!("({value}){rest}") };
    (format!("{first}\n"), value)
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
            StmtKind::Throw(_) | StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_) => true,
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
        StmtKind::Try { resources, body, catches, last } => {
            resources.is_empty()
                && !last.iter().any(|s| {
                    let mut found = false;
                    walk_stmt(
                        s,
                        &mut |e| found |= matches!(&e.kind, ExprKind::Local(m) if m == n),
                        &mut |_| {},
                    );
                    found
                })
                && matches!(body.last(), Some(Stmt { kind: StmtKind::Expr(_), .. }))
                && ends(body, n)
                && super::tries::stays(body)
                && catches.iter().all(|c| ends(&c.body, n))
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

/// The place that the statement leaves with nothing: `x = null`.
fn nothing_for(s: &Stmt) -> Option<&Expr> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    matches!(value.kind, ExprKind::Null).then_some(&**target)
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

/// Whether the operation changes something that refuses to change.
pub fn frozen(f: &Facts, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, args) => {
            let sets = matches!(
                name.as_str(),
                "list.set"
                    | "list.sort"
                    | "list.sort_by"
                    | "list.sort_natural"
                    | "list.shuffle"
                    | "list.swap"
            );
            let refuses = |t| f.frozen(t) && !(sets && f.node(t).settable);
            (sets || crate::plan::resizes(name))
                && args.first().is_some_and(|a| f.exprs[a.id as usize].is_some_and(refuses))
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

/// The first position of a loop that goes through all of something from there on, in one direction or
/// the other, and how much that something has. `None` for a first position that is not known.
fn whole_way<'a>(
    start: &'a Expr,
    bound: &'a Expr,
    test: BinOp,
    up: bool,
) -> Option<(Option<usize>, &'a Expr)> {
    if up {
        let first = match start.kind {
            ExprKind::Int(first) => Some(usize::try_from(first).ok()?),
            _ => None,
        };
        // With `<=` there is a round more than there are elements.
        let whole = test == BinOp::Lt || test == BinOp::Ne && first.is_some();
        return whole.then_some((first, bound));
    }
    let ExprKind::Int(last) = bound.kind else { return None };
    let ExprKind::Binary { op: BinOp::Sub, l, r } = &start.kind else { return None };
    let first = if test == BinOp::Gt { last + 1 } else { last };
    matches!(r.kind, ExprKind::Int(1)).then_some((Some(usize::try_from(first).ok()?), &**l))
}

/// The pattern and the elements of a loop that starts at the element `first`, with the position of
/// each if it has a name.
fn numbered(
    position: Option<&str>,
    first: First,
    shown: String,
    walked: String,
    mode: Mode,
) -> (String, String) {
    if position.is_none() && first == First::At(0) {
        return (shown, walked);
    }
    // `&all[i..]`
    if let (None, First::From(from, true)) = (position, &first)
        && mode != Mode::Own
        && !iterates(&walked)
    {
        let lent = if mode == Mode::Mut { "&mut " } else { "&" };
        let list = walked.strip_prefix(lent).unwrap_or(&walked);
        if list.chars().all(|c| c.is_alphanumeric() || "_.".contains(c)) {
            return (shown, format!("{lent}{list}[{from}..]"));
        }
    }
    let mut items = stepped(walked, mode);
    if position.is_some() {
        items += ".enumerate()";
    }
    match first {
        First::At(0) => {}
        First::At(first) => items += &format!(".skip({first})"),
        First::From(from, _) => items += &format!(".skip({from})"),
    }
    (position.map_or(shown.clone(), |i| format!("({i}, {shown})")), items)
}

/// Whether the code ends in a method that gives an iterator.
fn iterates(code: &str) -> bool {
    let mut depth = 0;
    let start = code.char_indices().rev().find(|(_, c)| {
        depth += match c {
            ')' => 1,
            '(' => -1,
            _ => 0,
        };
        depth == 0
    });
    let head = start.map_or("", |(i, _)| &code[..i]);
    let Some((of, name)) = head.rsplit_once('.') else { return false };
    let name = name.split("::").next().unwrap_or(name);
    let steps =
        ["iter", "iter_mut", "into_iter", "rev", "copied", "cloned", "flatten", "flat_map", "enumerate"];
    let some = ["filter", "filter_map", "skip", "skip_while", "take", "take_while", "chain", "zip"];
    let parts = ["keys", "values", "values_mut", "into_keys", "into_values", "chars", "bytes", "lines"];
    !of.is_empty() && [&steps[..], &some[..], &parts[..]].iter().any(|n| n.contains(&name))
}

/// The iterator over what a loop walks.
fn stepped(walked: String, mode: Mode) -> String {
    if let Some(list) = walked.strip_prefix("&mut ") {
        format!("{}.iter_mut()", list.trim_start_matches('*'))
    } else if let Some(list) = walked.strip_prefix('&') {
        format!("{}.iter()", list.trim_start_matches('*'))
    } else if iterates(&walked) {
        walked
    } else {
        let how = match mode {
            Mode::Own => "into_iter",
            Mode::Mut => "iter_mut",
            _ => "iter",
        };
        let name = walked.chars().all(|c| c.is_alphanumeric() || "_.".contains(c));
        format!("{}.{how}()", tight(&walked, if name { ATOM } else { 0 }, ATOM))
    }
}

/// What the body of a loop does with the elements that are there, if it does nothing with others.
fn only_there(body: &[Stmt], name: &str) -> Option<Vec<Stmt>> {
    let tests = |e: &Expr, with: BinOp| match &e.kind {
        ExprKind::Binary { op, l, r } if *op == with => {
            matches!(&l.kind, ExprKind::Local(n) if n == name) && matches!(r.kind, ExprKind::Null)
        }
        _ => false,
    };
    /// The test without its first part, if that says that the element is there.
    fn rest(c: &Expr, is: &dyn Fn(&Expr) -> bool) -> Option<Option<Expr>> {
        if is(c) {
            return Some(None);
        }
        let ExprKind::Logic { and: true, l, r } = &c.kind else { return None };
        Some(Some(match rest(l, is)? {
            None => (**r).clone(),
            Some(l) => {
                Expr { kind: ExprKind::Logic { and: true, l: Box::new(l), r: r.clone() }, ..c.clone() }
            }
        }))
    }
    match body {
        [Stmt { kind: StmtKind::If { c, t, e }, line }] if e.is_empty() => {
            Some(match rest(c, &|e| tests(e, BinOp::Ne))? {
                None => t.clone(),
                Some(c) => {
                    vec![Stmt { line: *line, kind: StmtKind::If { c, t: t.clone(), e: Vec::new() } }]
                }
            })
        }
        [Stmt { kind: StmtKind::If { c, t, e }, .. }, after @ ..]
            if e.is_empty()
                && tests(c, BinOp::Eq)
                && matches!(&t[..], [Stmt { kind: StmtKind::Continue(None), .. }]) =>
        {
            Some(after.to_vec())
        }
        _ => None,
    }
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

/// `if let Some(x) = place { x } else { 7 }` is `place.unwrap_or(7)`, one with `Some(x)` and `None`
/// is the place.
fn found_or(test: &str, there: &str, other: &str) -> Option<String> {
    let (name, place) = super::present::found(test)?;
    let (there, other) = (there.trim(), other.trim());
    let bare = name.trim_start_matches('&');
    let place = if name == bare { place } else { format!("{place}.copied()") };
    if there == format!("Some({bare})") && other == "None" {
        return Some(place);
    }
    if there == format!("Ok({bare})")
        && let Some(found) = or_leave(&place, &format!("return {other};"))
    {
        return Some(found.trim_end_matches('?').to_string());
    }
    let simple = other.parse::<f64>().is_ok() || matches!(other, "true" | "false") || other.starts_with('\'');
    (simple && there == bare).then(|| format!("{place}.unwrap_or({other})"))
}

/// `value?` where a function gives `None` if there is no value, `value.ok_or(..)?` where it fails.
fn or_leave(value: &str, other: &str) -> Option<String> {
    let (marks, value) = super::chains::marked(value);
    let value = match value.strip_prefix('&') {
        Some(place) if place.starts_with("mut ") => format!("{}.as_mut()", &place[4..]),
        Some(place) => format!("{place}.as_ref()"),
        None => value.to_string(),
    };
    let simple = !value.starts_with(['*', '!', '-', '|']) && !value.contains([' ', '{']);
    let leaves = other.trim().strip_prefix("return ")?.strip_suffix(';')?;
    if !simple || leaves.contains('\n') {
        return None;
    }
    if leaves == "None" {
        return Some(format!("{marks}{value}?"));
    }
    let error = leaves.strip_prefix("Err(")?.strip_suffix(')')?;
    let cheap = !error.contains('(');
    let found = if cheap { format!("ok_or({error})") } else { format!("ok_or_else(|| {error})") };
    (value.len() + found.len() < 70).then(|| format!("{marks}{value}.{found}?"))
}

/// The object that a statement begins with, `({ let found = x; &mut world.units[found.0] }).hits = 1`,
/// is found in a statement of its own.
fn found_first(code: String) -> String {
    let split = || {
        let whole = code.strip_prefix('(').filter(|c| c.starts_with("{ let "))?;
        let end = super::given::closing(&code)?;
        let (first, place) = whole[2..end - 1].strip_suffix(" }")?.rsplit_once("; ")?;
        let place = place.strip_prefix("&mut ").or(place.strip_prefix('&'))?;
        Some(format!("{first};\n{place}{}", &code[end + 1..]))
    };
    split().unwrap_or(code)
}

/// `let Some(name) = value else { .. }`. A value that ends with a long block is worked out before it.
fn let_some(name: &str, value: &str, other: &str) -> String {
    let (marks, choice) = super::chains::marked(value);
    if choice.starts_with("if ") && choice.len() < 70 && !choice.trim_end().contains('\n') {
        return format!("{marks}let Some({name}) = ({choice}) else {{\n{other}}};");
    }
    if value.ends_with('}') {
        let plain = name.trim_start_matches("mut ");
        return format!("let {plain} = {value};\nlet Some({name}) = {plain} else {{\n{other}}};");
    }
    if let Some(found) = or_leave(value, other) {
        return format!("let {name} = {found};");
    }
    format!("let Some({name}) = {value} else {{\n{other}}};")
}

/// `return null` for `return name`, where nothing has the name.
fn without_missing(t: &[Stmt], name: &str) -> Option<Vec<Stmt>> {
    let [Stmt { kind: StmtKind::Return(Some(e)), line }] = t else { return None };
    let missing = matches!(&e.kind, ExprKind::Local(n) if n == name);
    let kind = StmtKind::Return(Some(Expr { kind: ExprKind::Null, ..e.clone() }));
    missing.then(|| vec![Stmt { kind, line: *line }])
}

/// What stands before the braces of a loop or a test: `for x in (Row { y }).cells() {`, where an
/// object that is made in it would take the braces for its own.
pub fn headed(code: &str) -> String {
    let made = code.contains(" { ") && syn::parse_str::<syn::Expr>(&format!("if {code} {{}}")).is_err();
    if !made {
        return code.to_string();
    }
    let Ok(e) = syn::parse_str::<syn::Expr>(code) else { return code.to_string() };
    struct Found(Vec<super::edits::At>);
    impl<'a> crate::visit::Visit<'a> for Found {
        fn visit_expr_struct(&mut self, e: &'a syn::ExprStruct) {
            self.0.push(super::edits::at(e));
        }
        // What is in brackets of any kind is no matter.
        fn visit_expr_paren(&mut self, _: &'a syn::ExprParen) {}
        fn visit_expr_block(&mut self, _: &'a syn::ExprBlock) {}
        fn visit_expr_call(&mut self, e: &'a syn::ExprCall) {
            self.visit_expr(&e.func);
        }
        fn visit_expr_method_call(&mut self, e: &'a syn::ExprMethodCall) {
            self.visit_expr(&e.receiver);
        }
    }
    let mut found = Found(Vec::new());
    crate::visit::Visit::visit_expr(&mut found, &e);
    let mut edits = super::edits::Edits::new(code);
    for part in found.0 {
        edits.put(part.clone(), format!("({})", &code[part]));
    }
    edits.rendered(&(0..code.len()))
}

/// What a container gives that has no name of its own in the program.
const TAKEN: &str = "(taken)";

/// Whether it is what a container gave, as it is or out of its box.
fn is_taken(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cast(of) => matches!(of.ty, Type::Boxed(_)) && is_taken(of),
        ExprKind::Local(n) => n == TAKEN,
        _ => false,
    }
}

/// Whether the place is an element of a container.
pub fn is_part(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Index { .. }) || crate::ends::end_of(e).is_some()
}

/// The element that the statement takes out of the queue before it does anything else.
fn taken_first<'e>(s: &'e Stmt, queue: &Expr) -> Option<&'e Expr> {
    fn seek<'e>(e: &'e Expr, queue: &Expr) -> Result<Option<&'e Expr>, ()> {
        let mut parts: Vec<&Expr> = Vec::new();
        match &e.kind {
            ExprKind::Op(name, args)
                if matches!(
                    name.as_str(),
                    "deque.poll_front"
                        | "deque.pop_front"
                        | "deque.poll_back"
                        | "deque.pop_back"
                        | "list.remove_last"
                ) && same_place(&args[0], queue) =>
            {
                return Ok(Some(e));
            }
            ExprKind::Lambda { .. } | ExprKind::Match { .. } => return Err(()),
            ExprKind::Logic { l, .. } => parts.push(l),
            ExprKind::Cond { c, .. } => parts.push(c),
            _ => crate::ir::children(e, &mut |x| parts.push(x), &mut |_| {}),
        }
        for x in parts {
            if let Some(found) = seek(x, queue)? {
                return Ok(Some(found));
            }
        }
        // What runs before it must not be able to tell, nor see the queue.
        let mut sees = false;
        crate::ir::walk_expr(e, &mut |x| sees |= same_place(x, queue), &mut |_| {});
        if sees || !crate::infer::pure(e) { Err(()) } else { Ok(None) }
    }
    let e = match &s.kind {
        StmtKind::Let { init: Some(e), .. } | StmtKind::If { c: e, .. } | StmtKind::Return(Some(e)) => e,
        // Nobody looks at what is taken out.
        StmtKind::Expr(e) if !matches!(&e.kind, ExprKind::Op(_, args) if args.first().is_some_and(|q| same_place(q, queue))) => {
            e
        }
        _ => return None,
    };
    seek(e, queue).ok()?
}

/// What takes a list out of its place, and the place as what is given it back.
pub fn taken_out(place: &str) -> (String, String) {
    if place.ends_with(".unwrap()") {
        return (format!("std::mem::take({place})"), format!("*{place}"));
    }
    (format!("std::mem::take(&mut {place})"), place.to_string())
}

/// The value that the code puts behind a lock, if it does that.
fn unguarded(code: &str) -> &str {
    let inner = code.strip_prefix("Arc::new(").and_then(|c| c.strip_suffix(')')).unwrap_or(code);
    inner.strip_prefix("Mutex::new(").and_then(|c| c.strip_suffix(')')).unwrap_or(code)
}
