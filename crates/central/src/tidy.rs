//! Takes apart what Java writes as one expression and Rust as several statements, and puts together
//! what Java needs statements for: a step inside of an index, a comparison of characters as numbers,
//! an `if` whose branches return `true` and `false`.

use crate::failures;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{BTreeMap, BTreeSet};

pub fn tidy(p: &mut Closed) {
    let caught = caught(p);
    let keys: Vec<MethodKey> = p.methods.keys().cloned().collect();
    for k in keys {
        let Some(mut body) = p.methods.get_mut(&k).and_then(|m| m.body.take()) else { continue };
        let names = names(&p.methods[&k].params, &body);
        let mut tries = false;
        walk(&body, &mut |_| {}, &mut |s| tries |= matches!(s.kind, StmtKind::Try { .. }));
        read_as_text(&mut body);
        rewrite_stmts(&mut body, &mut expr);
        if !caught.contains("TextIndex") {
            crate::lasts::lasts(&p.methods[&k].params, &mut body);
        }
        turned(&mut body, false);
        crate::endings::endings(&mut body, &p.methods[&k].ret);
        Steps { caught: &caught, names, tries }.stmts(&mut body);
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
}

/// `new String(Files.readAllBytes(path))` reads a text, also where the bytes have a name first.
fn read_as_text(body: &mut Vec<Stmt>) {
    fn reads(e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Op(name, _) if name == "fs.read_bytes")
    }
    fn as_text(e: &mut Expr) {
        let ExprKind::Op(name, _) = &mut e.kind else { unreachable!("a file is read") };
        *name = "fs.read_text".into();
        e.ty = Type::Str;
    }
    let mut bytes = BTreeSet::new();
    walk(body, &mut |_| {}, &mut |s| {
        if let StmtKind::Let { name, init: Some(init), .. } = &s.kind
            && reads(init)
        {
            bytes.insert(name.clone());
        }
    });
    let (mut texts, mut all) = (BTreeMap::new(), BTreeMap::new());
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => *all.entry(n.clone()).or_insert(0) += 1,
            ExprKind::Op(name, args) if name == "str.from_bytes" => {
                if let ExprKind::Local(n) = &args[0].kind {
                    *texts.entry(n.clone()).or_insert(0) += 1;
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
    bytes.retain(|n| texts.contains_key(n) && texts.get(n) == all.get(n));
    rewrite_stmts(body, &mut |e| {
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        if name != "str.from_bytes" {
            return;
        }
        match &args[0].kind {
            ExprKind::Local(n) if bytes.contains(n) => args[0].ty = Type::Str,
            _ if reads(&args[0]) => as_text(&mut args[0]),
            _ => return,
        }
        *e = args.remove(0);
    });
    crate::dissolve::each_stmt(body, &mut |s| {
        if let StmtKind::Let { name, ty, init: Some(init) } = &mut s.kind
            && bytes.contains(name)
        {
            *ty = Type::Str;
            as_text(init);
        }
    });
}

/// The names of all that a method gives a name.
pub fn names(params: &[Param], body: &[Stmt]) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = params.iter().map(|p| p.name.clone()).collect();
    let mut declared = BTreeSet::new();
    walk(body, &mut |e| names_in(e, &mut names), &mut |s| match &s.kind {
        StmtKind::Let { name, .. } | StmtKind::Each { name, .. } => {
            declared.insert(name.clone());
        }
        StmtKind::Try { catches, resources, .. } => {
            declared.extend(catches.iter().map(|c| c.name.clone()));
            declared.extend(resources.iter().map(|r| r.name.clone()));
        }
        _ => {}
    });
    names.extend(declared);
    names
}

/// The names that the expression gives to values.
fn names_in(e: &Expr, names: &mut BTreeSet<String>) {
    fn pat(p: &Pat, names: &mut BTreeSet<String>) {
        match p {
            Pat::Type { bind, .. } => names.extend(bind.clone()),
            Pat::Record { subs, .. } => subs.iter().for_each(|p| pat(p, names)),
            _ => {}
        }
    }
    match &e.kind {
        ExprKind::Lambda { params, .. } => names.extend(params.iter().map(|p| p.name.clone())),
        ExprKind::Match { arms, .. } => arms.iter().flat_map(|a| &a.pats).for_each(|p| pat(p, names)),
        _ => {}
    }
}

/// The failures of the machine that something in the program catches.
pub fn caught(p: &Closed) -> BTreeSet<&'static str> {
    failures::of_machine(p)
}

fn is_char(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Cast(c) if c.ty == Type::Char && e.ty == Type::I32 => Some(c),
        _ => None,
    }
}

fn expr(e: &mut Expr) {
    match &mut e.kind {
        // Java compares characters as numbers.
        ExprKind::Binary {
            op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne,
            l,
            r,
        } => {
            if let (Some(a), Some(b)) = (is_char(l), is_char(r)) {
                let (a, b) = (a.clone(), b.clone());
                (**l, **r) = (a, b);
            }
        }
        // `c >= 'a' && c <= 'z'`, and `c < 'a' || c > 'z'`.
        ExprKind::Logic { and, l, r } => {
            let last = match &mut l.kind {
                ExprKind::Logic { and: other, r, .. } if other == and => &mut **r,
                _ => &mut **l,
            };
            let Some((c, name)) = in_range(*and, last, r) else { return };
            let test = ExprKind::Op(name.into(), vec![c.clone()]);
            last.kind = if *and {
                test
            } else {
                let e = Expr { id: 0, ty: Type::Bool, line: last.line, kind: test };
                ExprKind::Unary { op: UnOp::Not, e: Box::new(e) }
            };
            e.kind = std::mem::replace(&mut l.kind, ExprKind::Null);
        }
        ExprKind::Unary { op: UnOp::Not, e: inner } => {
            let kind = match &mut inner.kind {
                ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), .. } => {
                    *op = if *op == BinOp::Eq { BinOp::Ne } else { BinOp::Eq };
                    std::mem::replace(&mut inner.kind, ExprKind::Null)
                }
                ExprKind::Unary { op: UnOp::Not, e } => std::mem::replace(&mut e.kind, ExprKind::Null),
                // `a <= b` for `!(a > b)`, but what is no number is neither.
                ExprKind::Binary { op: BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge, l, r }
                    if !l.ty.is_float() && !r.ty.is_float() =>
                {
                    opposite(inner).kind
                }
                _ => return,
            };
            e.kind = kind;
        }
        // `x += f(x = 1)`: Java reads `x` first and Rust, for `+=`, last.
        ExprKind::Update { target, op, value, at, post: false }
            if target.ty == *at
                && matches!(&target.kind, ExprKind::Local(n) if crate::specialize::assigns(&[bare(value)], n)) =>
        {
            let sum = ExprKind::Binary { op: *op, l: target.clone(), r: value.clone() };
            let sum = Expr { id: 0, ty: at.clone(), line: value.line, kind: sum };
            e.kind = ExprKind::Assign { target: target.clone(), value: Box::new(sum) };
        }
        // `String.join(", ", a, b)` is `a + ", " + b`.
        ExprKind::Op(name, args) if name == "str.join" => {
            if let [sep, Expr { kind: ExprKind::Items(items), .. }] = &mut args[..]
                && let ExprKind::Str(_) = &sep.kind
                && !items.is_empty()
            {
                let mut parts = Vec::new();
                for item in items.drain(..) {
                    if !parts.is_empty() {
                        parts.push(sep.clone());
                    }
                    parts.push(item);
                }
                e.kind = ExprKind::Concat(parts);
            }
        }
        // `c ? true : d` is `c || d`.
        ExprKind::Cond { c, t, e: other } => {
            let logic = |and: bool, l: Expr, r: &Expr| ExprKind::Logic {
                and,
                l: Box::new(l),
                r: Box::new(r.clone()),
            };
            let kind = match (&t.kind, &other.kind) {
                (ExprKind::Bool(true), ExprKind::Bool(false)) => {
                    Some(std::mem::replace(&mut c.kind, ExprKind::Null))
                }
                (ExprKind::Bool(false), ExprKind::Bool(true)) => Some(not(c).kind),
                (ExprKind::Bool(true), _) if other.ty == Type::Bool => {
                    Some(logic(false, (**c).clone(), other))
                }
                (ExprKind::Bool(false), _) if other.ty == Type::Bool => Some(logic(true, not(c), other)),
                (_, ExprKind::Bool(false)) if t.ty == Type::Bool => Some(logic(true, (**c).clone(), t)),
                (_, ExprKind::Bool(true)) if t.ty == Type::Bool => Some(logic(false, not(c), t)),
                _ => None,
            };
            if let Some(kind) = kind {
                e.kind = kind;
                return;
            }
            // Where the value is there goes first: a test can give it a name.
            if missing(c).iter().any(|place| reads_through(other, place)) {
                **c = opposite(c);
                std::mem::swap(t, other);
            }
        }
        _ => {}
    }
}

/// The places that a test finds missing where it holds, alone or besides other reasons.
fn missing(c: &Expr) -> Vec<Expr> {
    match &c.kind {
        ExprKind::Logic { and: false, l, r } => [missing(l), missing(r)].concat(),
        ExprKind::Binary { op: BinOp::Eq, l, r } if matches!(r.kind, ExprKind::Null) => vec![(**l).clone()],
        _ => Vec::new(),
    }
}

/// The test that holds where `c` does not, with every part of it turned around.
pub fn opposite(c: &Expr) -> Expr {
    match &c.kind {
        ExprKind::Logic { and, l, r } => {
            let kind = ExprKind::Logic { and: !and, l: Box::new(opposite(l)), r: Box::new(opposite(r)) };
            Expr { id: 0, ty: Type::Bool, line: c.line, kind }
        }
        ExprKind::Binary { op, l, r } if !l.ty.is_float() && !r.ty.is_float() => {
            let op = match op {
                BinOp::Eq => BinOp::Ne,
                BinOp::Ne => BinOp::Eq,
                BinOp::Lt => BinOp::Ge,
                BinOp::Ge => BinOp::Lt,
                BinOp::Gt => BinOp::Le,
                BinOp::Le => BinOp::Gt,
                _ => return not(c),
            };
            Expr { kind: ExprKind::Binary { op, l: l.clone(), r: r.clone() }, ..c.clone() }
        }
        _ => not(c),
    }
}

/// Turns an `if` around whose second branch uses what the test finds there, and lets the second
/// branch go on after the first where that leaves.
fn turned(body: &mut Vec<Stmt>, else_if: bool) {
    for s in body.iter_mut() {
        match &mut s.kind {
            StmtKind::If { c, t, e } => {
                let through = |place: &Expr| {
                    let mut found = false;
                    walk(e, &mut |x| found |= reads_through(x, place), &mut |_| {});
                    found
                };
                if matches!(c.kind, ExprKind::Logic { .. }) && !e.is_empty() && missing(c).iter().any(through)
                {
                    *c = opposite(c);
                    std::mem::swap(t, e);
                }
                turned(t, false);
                turned(e, matches!(e[..], [Stmt { kind: StmtKind::If { .. }, .. }]));
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => turned(body, false),
            StmtKind::Try { body, catches, last, .. } => {
                turned(body, false);
                catches.iter_mut().for_each(|c| turned(&mut c.body, false));
                turned(last, false);
            }
            _ => {}
        }
    }
    if else_if {
        return;
    }
    use crate::generate::diverges;
    let mut i = 0;
    while i < body.len() {
        i += 1;
        if let StmtKind::If { t, e, .. } = &mut body[i - 1].kind
            && diverges(t)
            && !e.is_empty()
            && !diverges(e)
            && !matches!(e[..], [Stmt { kind: StmtKind::If { .. }, .. }])
        {
            let e = std::mem::take(e);
            body.splice(i..i, e);
        }
    }
}

fn bare(e: &Expr) -> Stmt {
    Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }
}

/// Whether `e` uses what is in the place, other than to test whether it is there.
fn reads_through(e: &Expr, place: &Expr) -> bool {
    use crate::generate::same_place;
    let mut parts = Vec::new();
    children(e, &mut |x| parts.push(x), &mut |_| {});
    let tests = matches!(&e.kind, ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, .. });
    parts.into_iter().any(|x| same_place(x, place) && !tests || reads_through(x, place))
}

/// The character that two comparisons test, and the name of the characters that they let through.
fn in_range<'a>(within: bool, a: &'a Expr, b: &'a Expr) -> Option<(&'a Expr, &'static str)> {
    let side = |e: &'a Expr| match &e.kind {
        ExprKind::Binary { op, l, r } => match (op, &r.kind, within) {
            (BinOp::Ge, ExprKind::Char(c), true) | (BinOp::Lt, ExprKind::Char(c), false) => {
                Some((&**l, *c, true))
            }
            (BinOp::Le, ExprKind::Char(c), true) | (BinOp::Gt, ExprKind::Char(c), false) => {
                Some((&**l, *c, false))
            }
            _ => None,
        },
        _ => None,
    };
    let ((x, from, true), (y, to, false)) = (side(a)?, side(b)?) else { return None };
    let name = match (char::from_u32(from)?, char::from_u32(to)?) {
        ('0', '9') => "char.in_digits",
        ('a', 'z') => "char.in_lower",
        ('A', 'Z') => "char.in_upper",
        _ => return None,
    };
    (x.ty == Type::Char && steady(x) && alike(x, y)).then_some((x, name))
}

/// An operation that changes nothing.
fn only_reads(op: &str) -> bool {
    matches!(op, "len" | "array.len" | "str.len" | "str.char_at" | "list.get")
}

/// Whether the expression gives the same value, or fails the same, when it runs again.
fn steady(e: &Expr) -> bool {
    let mut ok = true;
    walk_expr(
        e,
        &mut |e| {
            ok &= match &e.kind {
                ExprKind::Index { .. } => true,
                ExprKind::Op(name, _) => only_reads(name),
                _ => is_plain(e) || crate::infer::pure(e),
            }
        },
        &mut |_| {},
    );
    ok
}

/// An operator that only works out a value.
fn is_plain(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Field { .. } | ExprKind::Binary { .. } | ExprKind::Unary { .. } | ExprKind::Cast(_)
    )
}

/// Whether two expressions are written the same.
pub fn alike(a: &Expr, b: &Expr) -> bool {
    let same = match (&a.kind, &b.kind) {
        (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Int(a), ExprKind::Int(b)) => a == b,
        (ExprKind::Field { name: a, .. }, ExprKind::Field { name: b, .. }) => a == b,
        (ExprKind::Static { class: a, name: x }, ExprKind::Static { class: b, name: y }) => a == b && x == y,
        (ExprKind::Index { .. }, ExprKind::Index { .. }) => true,
        (ExprKind::Op(a, x), ExprKind::Op(b, y)) => a == b && x.len() == y.len(),
        (ExprKind::Binary { op: a, .. }, ExprKind::Binary { op: b, .. }) => a == b,
        _ => false,
    };
    let (mut x, mut y) = (Vec::new(), Vec::new());
    children(a, &mut |e| x.push(e), &mut |_| {});
    children(b, &mut |e| y.push(e), &mut |_| {});
    same && x.into_iter().zip(y).all(|(a, b)| alike(a, b))
}

pub fn not(c: &Expr) -> Expr {
    let kind = ExprKind::Unary { op: UnOp::Not, e: Box::new(c.clone()) };
    let mut e = Expr { id: 0, ty: Type::Bool, line: c.line, kind };
    expr(&mut e);
    e
}

/// What the search for a step in an expression comes to.
enum Search {
    Found(*mut Expr),
    /// Nothing that runs here has an effect, or can fail and be seen to.
    Clear,
    Stop,
}

struct Steps<'a> {
    caught: &'a BTreeSet<&'static str>,
    names: BTreeSet<String>,
    /// The method catches failures itself, and what its locals are then is seen.
    tries: bool,
}

impl Steps<'_> {
    fn stmts(&mut self, body: &mut Vec<Stmt>) {
        let mut out: Vec<Stmt> = Vec::with_capacity(body.len());
        for mut s in std::mem::take(body) {
            self.inside(&mut s);
            let mut after = Vec::new();
            loop {
                let (mut before, later) = self.step(&mut s);
                if before.is_empty() && later.is_empty() {
                    break;
                }
                self.stmts(&mut before);
                out.extend(before);
                after.extend(later);
            }
            if let Some((c, mut t, mut e)) = in_branches(&s) {
                self.stmts(&mut t);
                self.stmts(&mut e);
                s.kind = StmtKind::If { c, t, e };
            } else if let Some((c, t)) = or_stays(&s) {
                s.kind = StmtKind::If { c, t, e: Vec::new() };
            }
            out.push(s);
            out.extend(after);
        }
        Self::together(&mut out);
        *body = out;
    }

    /// The lists of statements in the statement.
    fn inside(&mut self, s: &mut Stmt) {
        let mut exprs: Vec<*mut Expr> = Vec::new();
        match &mut s.kind {
            StmtKind::Let { init, .. } => exprs.extend(init.iter_mut().map(std::ptr::from_mut)),
            StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield(e) | StmtKind::Return(Some(e)) => {
                exprs.push(e)
            }
            StmtKind::If { c, t, e } => {
                self.stmts(t);
                self.stmts(e);
                exprs.push(c);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                self.stmts(body);
                self.stmts(update);
                exprs.extend(cond.iter_mut().map(std::ptr::from_mut));
            }
            StmtKind::Each { over, body, .. } => {
                self.stmts(body);
                exprs.push(over);
            }
            StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => self.stmts(b),
            StmtKind::Try { resources, body, catches, last } => {
                self.stmts(body);
                catches.iter_mut().for_each(|c| self.stmts(&mut c.body));
                self.stmts(last);
                exprs.extend(resources.iter_mut().map(|r| std::ptr::from_mut(&mut r.init)));
            }
            StmtKind::Construct { args, .. } => exprs.extend(args.iter_mut().map(std::ptr::from_mut)),
            StmtKind::Return(None) | StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {}
        }
        while let Some(e) = exprs.pop() {
            let mut bodies: Vec<*mut Vec<Stmt>> = Vec::new();
            // SAFETY: the expressions are apart from one another, and nothing else looks at them.
            children_mut(unsafe { &mut *e }, &mut |e| exprs.push(e), &mut |b| bodies.push(b));
            for b in bodies {
                // SAFETY: as above.
                self.stmts(unsafe { &mut *b });
            }
        }
    }

    /// Makes statements of their own of the first `i++` in the statement: those before it, and
    /// those after it.
    fn step(&mut self, s: &mut Stmt) -> (Vec<Stmt>, Vec<Stmt>) {
        let line = s.line;
        let mut statement = false;
        let mut sets = None;
        let whole: *mut Expr = match &mut s.kind {
            StmtKind::Let { init: Some(e), .. } => e,
            StmtKind::Expr(e) => {
                if matches!(e.kind, ExprKind::Update { .. }) {
                    return Default::default();
                }
                if let ExprKind::Assign { target, .. } = &e.kind
                    && let ExprKind::Field { obj, name, .. } = &target.kind
                    && matches!(obj.kind, ExprKind::This)
                {
                    sets = Some(name.clone());
                }
                statement = true;
                e
            }
            StmtKind::Return(Some(e)) => {
                // `return ++i`: nothing sees the local any more.
                if let ExprKind::Update { target, op, value, at, post: false } = &e.kind
                    && matches!(target.kind, ExprKind::Local(_))
                    && target.ty == *at
                    && !self.tries
                {
                    e.kind = ExprKind::Binary { op: *op, l: target.clone(), r: value.clone() };
                }
                e
            }
            StmtKind::Throw(e) | StmtKind::Yield(e) => e,
            StmtKind::If { c, .. } => c,
            StmtKind::Each { over, .. } => over,
            _ => return Default::default(),
        };
        let mut read = Vec::new();
        // SAFETY: `whole` is part of `s`, which nothing else looks at.
        let Search::Found(at) = self.search(unsafe { &mut *whole }, statement, &mut read) else {
            // Nothing else in the statement can tell when a local gets its next value.
            let returns = matches!(s.kind, StmtKind::Return(_));
            let alone = statement || returns || matches!(s.kind, StmtKind::Let { .. });
            if self.tries || !alone {
                return Default::default();
            }
            // SAFETY: as above; the search is over.
            let whole = unsafe { &mut *whole };
            let times = |name: &str| {
                let mut n = 0;
                let mut count =
                    |e: &Expr| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name));
                walk_expr(whole, &mut count, &mut |_| {});
                n
            };
            let Some(name) = counted(whole).filter(|n| times(n) == 1) else { return Default::default() };
            let step = take_step(whole, &name).expect("it was found");
            let after = if returns { StmtKind::Block(Vec::new()) } else { StmtKind::Expr(step) };
            return (Vec::new(), vec![Stmt { line, kind: after }]);
        };
        // SAFETY: as above; the search is over.
        let found = unsafe { &mut *at };
        let (target, post) = match &found.kind {
            ExprKind::Update { target, post, .. } => ((**target).clone(), *post),
            ExprKind::Assign { target, .. } => ((**target).clone(), false),
            _ => unreachable!("a step changes something"),
        };
        // What asks for the value asks the place for it, not the step.
        let step = Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ..found.clone() }) };
        found.kind = target.kind.clone();
        found.ty = target.ty.clone();
        if !post {
            return (vec![step], Vec::new());
        }
        // SAFETY: as above.
        let rest = unsafe { &*whole };
        let (local, returns) =
            (matches!(target.kind, ExprKind::Local(_)), matches!(s.kind, StmtKind::Return(_)));
        // The place itself is read once now, by what stood for the step.
        let again = reads(rest, &target) > 1;
        if local && returns && !again && !self.tries {
            // Nothing sees the local any more.
            return (vec![], vec![Stmt { line, kind: StmtKind::Block(Vec::new()) }]);
        }
        if (statement || matches!(s.kind, StmtKind::Let { .. }))
            && !again
            && sets.is_none()
            && self.quiet(rest, local)
        {
            return (Vec::new(), vec![step]);
        }
        // `if (a[i++] != b) return false;`: whoever comes past it sees the step.
        if let StmtKind::If { t, e, .. } = &s.kind
            && let Some(Stmt { kind: StmtKind::Return(_) | StmtKind::Throw(_), .. }) = t.last()
            && let (ExprKind::Local(name), true) = (&target.kind, e.is_empty())
            && !again
            && !self.tries
            && !shows(t, name)
        {
            return (Vec::new(), vec![step]);
        }
        let base = match &target.kind {
            _ if sets.is_some() => sets.unwrap_or_default(),
            ExprKind::Field { name, .. } | ExprKind::Static { name, .. } => name.clone(),
            _ => "at".to_string(),
        };
        let mut name = base.clone();
        let mut n = 2;
        while !self.names.insert(name.clone()) {
            name = format!("{base}{n}");
            n += 1;
        }
        // SAFETY: as above, and `rest` is not used any more.
        unsafe { (*at).kind = ExprKind::Local(name.clone()) };
        let keep = StmtKind::Let { name, ty: target.ty.clone(), init: Some(target) };
        (vec![Stmt { line, kind: keep }, step], Vec::new())
    }

    /// Looks for a step in the order in which the expression runs; `read` is what runs before it.
    fn search(&self, e: &mut Expr, root: bool, read: &mut Vec<ExprKind>) -> Search {
        let place: *mut Expr = e;
        let mut parts: Vec<*mut Expr> = Vec::new();
        let after = match &mut e.kind {
            ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::This
            | ExprKind::Enum { .. }
            | ExprKind::Lambda { .. } => return Search::Clear,
            ExprKind::Local(_) | ExprKind::Static { .. } => {
                read.push(e.kind.clone());
                return Search::Clear;
            }
            ExprKind::Field { obj, .. } => {
                let sure = matches!(obj.kind, ExprKind::This) || !self.caught.contains("Null");
                match self.search(obj, false, read) {
                    Search::Clear if sure => {
                        read.push(e.kind.clone());
                        return Search::Clear;
                    }
                    Search::Clear => return Search::Stop,
                    other => return other,
                }
            }
            ExprKind::Update { target, value, .. } => {
                let free = simple(target)
                    && target.ty.is_prim()
                    && crate::infer::pure(value)
                    && !read.iter().any(|r| same_place(r, &target.kind));
                return if free { Search::Found(place) } else { Search::Stop };
            }
            ExprKind::Assign { target, value } if !root => {
                let free = simple(target)
                    && (read.is_empty() || crate::infer::pure(value))
                    && !read.iter().any(|r| same_place(r, &target.kind));
                return if free { Search::Found(place) } else { Search::Stop };
            }
            ExprKind::Index { array, index } => {
                parts.extend([std::ptr::from_mut(&mut **array), std::ptr::from_mut(&mut **index)]);
                !self.caught.contains("ArrayIndex")
            }
            ExprKind::Assign { target, value } => {
                match &mut target.kind {
                    ExprKind::Local(_) | ExprKind::Static { .. } => {}
                    ExprKind::Field { obj, .. } => parts.push(&mut **obj),
                    ExprKind::Index { array, index } => {
                        parts.extend([std::ptr::from_mut(&mut **array), std::ptr::from_mut(&mut **index)])
                    }
                    _ => return Search::Stop,
                }
                parts.push(&mut **value);
                false
            }
            ExprKind::Binary { op, l, r } => {
                let fails = matches!(op, BinOp::Div | BinOp::Rem) && self.caught.contains("Arithmetic");
                parts.extend([std::ptr::from_mut(&mut **l), std::ptr::from_mut(&mut **r)]);
                !fails
            }
            ExprKind::Unary { e, .. } => {
                parts.push(&mut **e);
                true
            }
            ExprKind::Cast(inner) => {
                let prim = inner.ty.is_prim();
                parts.push(&mut **inner);
                prim && e.ty.is_prim()
            }
            ExprKind::Logic { l: first, .. }
            | ExprKind::Cond { c: first, .. }
            | ExprKind::Match { subject: first, .. }
            | ExprKind::Is { e: first, .. } => {
                parts.push(&mut **first);
                false
            }
            ExprKind::Call { recv, args, .. } => {
                parts.extend(recv.iter_mut().map(|r| std::ptr::from_mut(&mut **r)));
                parts.extend(args.iter_mut().map(std::ptr::from_mut));
                false
            }
            ExprKind::Op(name, args) => {
                let quiet = self.quiet_op(name);
                parts.extend(args.iter_mut().map(std::ptr::from_mut));
                quiet
            }
            ExprKind::New { args, .. }
            | ExprKind::Concat(args)
            | ExprKind::NewArray(args)
            | ExprKind::Items(args) => {
                parts.extend(args.iter_mut().map(std::ptr::from_mut));
                false
            }
        };
        // The text of an object is worked out by its class.
        let text = matches!(e.kind, ExprKind::Concat(_));
        for x in parts {
            // SAFETY: the parts are apart from one another, and nothing else looks at them.
            let x = unsafe { &mut *x };
            match self.search(x, false, read) {
                Search::Clear if text && !x.ty.is_prim() && !matches!(x.ty, Type::Str | Type::Boxed(_)) => {
                    return Search::Stop;
                }
                Search::Clear => {}
                other => return other,
            }
        }
        if after { Search::Clear } else { Search::Stop }
    }

    /// Whether what the operation does can be told neither by a failure nor by a change.
    fn quiet_op(&self, name: &str) -> bool {
        match name {
            "len" | "array.len" | "str.len" | "sb.len" => !self.seen("Null"),
            "list.get" => !self.seen("Index"),
            "str.char_at" => !self.seen("TextIndex"),
            _ => false,
        }
    }

    /// Whether what goes on after such a failure can see how far the method came. Who catches the end of
    /// an array or a missing object in another method gives up on what is half done.
    fn seen(&self, failure: &str) -> bool {
        self.caught.contains(failure) && (self.tries || !matches!(failure, "Index" | "TextIndex" | "Null"))
    }

    /// Whether a step can as well come after the statement. Where it is a `local`, only the method
    /// itself can see it; else nothing in the statement may call a method, or fail and be caught.
    fn quiet(&self, e: &Expr, local: bool) -> bool {
        if local {
            return !self.tries;
        }
        let mut ok = true;
        walk_expr(
            e,
            &mut |e| {
                ok &= match &e.kind {
                    ExprKind::Call { .. }
                    | ExprKind::New { .. }
                    | ExprKind::Lambda { .. }
                    | ExprKind::Match { .. }
                    | ExprKind::Concat(_) => false,
                    ExprKind::Op(name, _) => self.quiet_op(name),
                    ExprKind::Cast(inner) => inner.ty.is_prim() && e.ty.is_prim(),
                    ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::This) || !self.seen("Null"),
                    _ => failures::apart_from_null(e).iter().all(|f| !self.seen(f)),
                }
            },
            &mut |_| {},
        );
        ok
    }

    /// `if (c) return true; return false;` is `return c;`.
    fn together(body: &mut Vec<Stmt>) {
        body.retain(|s| !matches!(&s.kind, StmtKind::Block(b) if b.is_empty()));
        while let Some((at, swap)) = (0..body.len()).find_map(|i| Some((i, swapped(&body[i..])?))) {
            body.splice(at..at + 3, [swap]);
        }
        while let Some((at, turned)) = (0..body.len()).find_map(|i| Some((i, reversed(&body[i..])?))) {
            body.splice(at..at + 3, [turned]);
        }
        let mut at = 0;
        while at + 1 < body.len() {
            let (before, after) = body.split_at_mut(at + 1);
            if starts_with(&mut before[at], &after[0]) {
                body.remove(at + 1);
            } else {
                at += 1;
            }
        }
        let n = body.len();
        let says = |s: &Stmt| match &s.kind {
            StmtKind::Return(Some(Expr { kind: ExprKind::Bool(b), .. })) => Some(*b),
            _ => None,
        };
        let one = |b: &[Stmt]| if let [s] = b { says(s) } else { None };
        let (at, answer) = match &body[..] {
            [.., Stmt { kind: StmtKind::If { c, t, e }, .. }, last]
                if e.is_empty() && says(last).is_some() =>
            {
                match (one(t), says(last)) {
                    (Some(a), Some(b)) if a != b => (n - 2, if a { c.clone() } else { not(c) }),
                    _ => return,
                }
            }
            [.., Stmt { kind: StmtKind::If { c, t, e }, .. }] => match (one(t), one(e)) {
                (Some(a), Some(b)) if a != b => (n - 1, if a { c.clone() } else { not(c) }),
                _ => return,
            },
            _ => return,
        };
        let line = body[at].line;
        body.truncate(at);
        body.push(Stmt { line, kind: StmtKind::Return(Some(answer)) });
        Self::together(body);
    }
}

/// The local that the first `i++` changes of those that run whenever the expression does.
fn counted(e: &Expr) -> Option<String> {
    if let ExprKind::Update { target, value, post: true, .. } = &e.kind {
        return match &target.kind {
            ExprKind::Local(name) if target.ty.is_prim() && crate::infer::pure(value) => Some(name.clone()),
            _ => None,
        };
    }
    let mut found = None;
    let mut look = |e: &Expr| {
        if found.is_none() {
            found = counted(e);
        }
    };
    match &e.kind {
        ExprKind::Logic { l: first, .. }
        | ExprKind::Cond { c: first, .. }
        | ExprKind::Match { subject: first, .. } => look(first),
        ExprKind::Lambda { .. } => {}
        _ => children(e, &mut look, &mut |_| {}),
    }
    found
}

/// Leaves the value of the local in place of its step, and gives the step.
fn take_step(e: &mut Expr, name: &str) -> Option<Expr> {
    if let ExprKind::Update { target, .. } = &e.kind
        && matches!(&target.kind, ExprKind::Local(n) if n == name)
    {
        let value = Expr { line: e.line, ..(**target).clone() };
        return Some(Expr { id: 0, ..std::mem::replace(e, value) });
    }
    let mut step = None;
    children_mut(
        e,
        &mut |e| {
            if step.is_none() {
                step = take_step(e, name);
            }
        },
        &mut |_| {},
    );
    step
}

/// Makes a new text with what the next statement puts into it: `sb = new StringBuilder();
/// sb.append("Hello ").append(name);`, as long as that is short.
fn starts_with(made: &mut Stmt, next: &Stmt) -> bool {
    let (of, init) = match &mut made.kind {
        StmtKind::Let { name, init: Some(init), .. } => (ExprKind::Local(name.clone()), init),
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) if matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This)) => {
            (target.kind.clone(), &mut **value)
        }
        _ => return false,
    };
    let Expr { kind: ExprKind::Op(op, args), line, .. } = init else { return false };
    let StmtKind::Expr(next) = &next.kind else { return false };
    let mut parts: Vec<Expr> = match (op.as_str(), &args[..]) {
        ("sb.new", _) => Vec::new(),
        ("sb.from", [Expr { kind: ExprKind::Concat(parts), .. }]) => parts.clone(),
        ("sb.from", [text]) if matches!(text.kind, ExprKind::Str(_)) => vec![text.clone()],
        _ => return false,
    };
    let first = parts.len();
    let mut at = next;
    while let ExprKind::Op(op, args) = &at.kind
        && op == "sb.push"
        && let [to, part] = &args[..]
    {
        parts.insert(first, part.clone());
        at = to;
    }
    let long: usize = parts.iter().map(|q| if let ExprKind::Str(s) = &q.kind { s.len() } else { 0 }).sum();
    let mut plain = parts.len() > first && parts.len() <= 6 && long <= 50;
    plain &= match (&at.kind, &of) {
        (ExprKind::Local(n), ExprKind::Local(name)) => n == name,
        (ExprKind::Field { obj, name: n, .. }, ExprKind::Field { name, .. }) => {
            n == name && matches!(obj.kind, ExprKind::This)
        }
        _ => false,
    };
    for part in &parts {
        plain &= !matches!(part.ty, Type::Array(_) | Type::Any | Type::Builder);
        walk_expr(
            part,
            &mut |e| {
                plain &= match (&e.kind, &of) {
                    (ExprKind::Local(n), ExprKind::Local(name)) => n != name,
                    (ExprKind::This, ExprKind::Field { .. }) => false,
                    _ => true,
                }
            },
            &mut |_| {},
        );
    }
    if !plain {
        return false;
    }
    let line = *line;
    let text = match &parts[..] {
        [Expr { kind: ExprKind::Str(_), .. }] => parts.remove(0),
        _ => Expr { id: 0, ty: Type::Str, line, kind: ExprKind::Concat(parts) },
    };
    (*op, *args) = ("sb.from".into(), vec![text]);
    true
}

/// Whether the statements read the local, or can jump to what does.
fn shows(body: &[Stmt], name: &str) -> bool {
    let (mut read, mut jumps) = (false, false);
    walk(body, &mut |e| read |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |s| {
        jumps |= matches!(s.kind, StmtKind::Break(_) | StmtKind::Continue(_));
    });
    read || jumps
}

fn same_place(a: &ExprKind, b: &ExprKind) -> bool {
    match (a, b) {
        (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
        // Fields of one name can be of one object.
        (ExprKind::Field { name: a, .. }, ExprKind::Field { name: b, .. }) => a == b,
        (ExprKind::Static { class: a, name: x }, ExprKind::Static { class: b, name: y }) => a == b && x == y,
        _ => false,
    }
}

/// `T t = a[i]; a[i] = a[j]; a[j] = t;` changes the places of two elements.
fn swapped(body: &[Stmt]) -> Option<Stmt> {
    use crate::fill::same;
    let [Stmt { kind: StmtKind::Let { name, init: Some(first), .. }, line }, one, two, rest @ ..] = body
    else {
        return None;
    };
    let put = |s: &'_ Stmt| match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            Some(((**target).clone(), (**value).clone()))
        }
        _ => None,
    };
    let ((a, second), (b, third)) = (put(one)?, put(two)?);
    let ExprKind::Index { array, index: i } = &a.kind else { return None };
    let ExprKind::Index { array: other, index: j } = &b.kind else { return None };
    let mut used = false;
    walk(rest, &mut |e| used |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    let fits = same(first, &a)
        && same(&second, &b)
        && matches!(&third.kind, ExprKind::Local(n) if n == name)
        && same(array, other)
        && [array, i, j].iter().all(|e| crate::infer::pure(e))
        && !used;
    fits.then(|| {
        let args = vec![(**array).clone(), (**i).clone(), (**j).clone()];
        let kind = ExprKind::Op("list.swap".into(), args);
        Stmt { line: *line, kind: StmtKind::Expr(Expr { id: 0, ty: Type::Void, line: *line, kind }) }
    })
}

/// `for (int i = 0, j = a.length - 1; i < j; i++, j--)` with nothing in it but `swap(a, i, j)` turns the
/// order of all elements around.
fn reversed(body: &[Stmt]) -> Option<Stmt> {
    use crate::fill::same;
    let [
        one,
        two,
        Stmt { kind: StmtKind::Loop { cond: Some(cond), update, body, after: false, .. }, line },
        rest @ ..,
    ] = body
    else {
        return None;
    };
    let named = |s: &'_ Stmt| match &s.kind {
        StmtKind::Let { name, init: Some(init), .. } => Some((name.clone(), init.clone())),
        _ => None,
    };
    let is = |e: &Expr, name: &str| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let (mut low, mut high) = (named(one)?, named(two)?);
    if !matches!(low.1.kind, ExprKind::Int(0)) {
        std::mem::swap(&mut low, &mut high);
    }
    let (i, j) = (&low.0, &high.0);
    let ExprKind::Binary { op, l, r } = &cond.kind else { return None };
    let goes = match op {
        BinOp::Lt => is(l, i) && is(r, j),
        BinOp::Gt => is(l, j) && is(r, i),
        _ => false,
    };
    let [Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }), .. }, steps @ ..] =
        &body[..]
    else {
        return None;
    };
    let ([list, a, b], "list.swap") = (&args[..], name.as_str()) else { return None };
    let both = is(a, i) && is(b, j) || is(a, j) && is(b, i);
    let mut left = vec![(i, BinOp::Add), (j, BinOp::Sub)];
    for s in steps.iter().chain(update) {
        let StmtKind::Expr(Expr { kind: ExprKind::Update { target, op, value, .. }, .. }) = &s.kind else {
            return None;
        };
        let one = matches!(value.kind, ExprKind::Int(1));
        let at = left.iter().position(|(name, step)| one && is(target, name) && op == step)?;
        left.remove(at);
    }
    let last = match &high.1.kind {
        ExprKind::Binary { op: BinOp::Sub, l, r } if matches!(r.kind, ExprKind::Int(1)) => l,
        _ => return None,
    };
    let whole = match &last.kind {
        ExprKind::Op(op, args) => matches!(op.as_str(), "array.len" | "len") && same(&args[0], list),
        _ => false,
    };
    let mut used = false;
    walk(rest, &mut |e| used |= is(e, i) || is(e, j), &mut |_| {});
    let fits = matches!(low.1.kind, ExprKind::Int(0))
        && goes
        && both
        && left.is_empty()
        && whole
        && !used
        && crate::infer::pure(list);
    fits.then(|| {
        let kind = ExprKind::Op("list.reverse".into(), vec![list.clone()]);
        Stmt { line: *line, kind: StmtKind::Expr(Expr { id: 0, ty: Type::Void, line: *line, kind }) }
    })
}

/// `x = c ? a[i++] : b[j++]` as an `if` with an assignment, and so a place for the step, in each branch.
fn in_branches(s: &Stmt) -> Option<(Expr, Vec<Stmt>, Vec<Stmt>)> {
    let steps = |e: &Expr| {
        let mut n = 0;
        walk_expr(e, &mut |e| n += usize::from(matches!(e.kind, ExprKind::Update { .. })), &mut |_| {});
        n
    };
    let fits = |side: &Expr, whole: &Expr| side.ty == whole.ty || matches!(side.kind, ExprKind::Null);
    if let StmtKind::Return(Some(value)) = &s.kind {
        let ExprKind::Cond { c, t, e } = &value.kind else { return None };
        if steps(t) + steps(e) == 0 || !fits(t, value) || !fits(e, value) {
            return None;
        }
        let give = |e: &Expr| vec![Stmt { line: s.line, kind: StmtKind::Return(Some(e.clone())) }];
        return Some(((**c).clone(), give(t), give(e)));
    }
    let StmtKind::Expr(Expr { ty, kind: ExprKind::Assign { target, value }, line, .. }) = &s.kind else {
        return None;
    };
    let ExprKind::Cond { c, t, e } = &value.kind else { return None };
    if steps(t) + steps(e) == 0 || steps(c) > 0 || !steady(c) || !fits(t, value) || !fits(e, value) {
        return None;
    }
    // What says where the value goes is read later now: nothing on the way may change it.
    let mut read: Vec<&Expr> = Vec::new();
    let mut parts: Vec<&Expr> = Vec::new();
    children(target, &mut |e| parts.push(e), &mut |_| {});
    if !parts.iter().all(|p| steady(p)) {
        return None;
    }
    for p in parts {
        walk_expr(p, &mut |e| read.push(e), &mut |_| {});
    }
    let mut same = true;
    walk_expr(
        value,
        &mut |x| match &x.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                same &= !read.iter().any(|r| same_place(&r.kind, &target.kind));
            }
            ExprKind::Call { .. }
            | ExprKind::New { .. }
            | ExprKind::Lambda { .. }
            | ExprKind::Match { .. } => same = false,
            ExprKind::Op(name, _) => same &= only_reads(name),
            _ => {}
        },
        &mut |_| {},
    );
    let give = |value: &Expr| {
        let kind = ExprKind::Assign { target: target.clone(), value: Box::new(value.clone()) };
        let line = *line;
        vec![Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: ty.clone(), line, kind }) }]
    };
    same.then(|| ((**c).clone(), give(t), give(e)))
}

/// `x = c ? y : x` is `if (c) x = y`: the condition, and the assignment.
fn or_stays(s: &Stmt) -> Option<(Expr, Vec<Stmt>)> {
    let StmtKind::Expr(Expr { ty, kind: ExprKind::Assign { target, value }, line, .. }) = &s.kind else {
        return None;
    };
    let ExprKind::Cond { c, t, e } = &value.kind else { return None };
    let stays = |e: &Expr| {
        matches!((&target.kind, &e.kind), (ExprKind::Local(a), ExprKind::Local(b)) if a == b)
            && e.ty == value.ty
    };
    let (c, new) = match (stays(t), stays(e)) {
        (false, true) => ((**c).clone(), t),
        (true, false) => (not(c), e),
        _ => return None,
    };
    let kind = ExprKind::Assign { target: target.clone(), value: new.clone() };
    let line = *line;
    Some((c, vec![Stmt { line, kind: StmtKind::Expr(Expr { id: 0, ty: ty.clone(), line, kind }) }]))
}

/// A place that is found without running anything.
fn simple(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::Static { .. } => true,
        ExprKind::Field { obj, .. } => matches!(obj.kind, ExprKind::This | ExprKind::Local(_)),
        _ => false,
    }
}

/// How often the expression names the place, or one that can be the same.
fn reads(e: &Expr, place: &Expr) -> usize {
    let mut n = 0;
    walk_expr(e, &mut |e| n += usize::from(same_place(&e.kind, &place.kind)), &mut |_| {});
    n
}
