//! What a port leaves open. A construct that has no counterpart stands in the program as the
//! operation `todo` with a short text, and in Rust as `todo!("Thread.start")`. A front end puts it
//! there for what Core cannot say; this module does for what the generator, or rustc, refuses: for
//! the statement that it is in, and for the whole body of its function where that does not do.

use crate::Refusal;
use crate::ir::{Expr, ExprKind, Method, Program, Stmt, StmtKind, Type, children_mut, walk, walk_expr};
use crate::specialize::{Closed, MethodKey};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// A place of the program that stands in the way.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// `FILE:LINE: what is there`, as a person reads it.
    pub text: String,
    pub what: String,
    /// The methods that it is in, if it is in any, and the line.
    pub methods: Vec<MethodKey>,
    pub line: u32,
    /// Records that would have to say themselves what is equal to them.
    pub records: Vec<String>,
}

impl From<String> for Place {
    fn from(text: String) -> Place {
        Place { what: text.clone(), text, ..Place::default() }
    }
}

thread_local! {
    /// The method that is being worked on, for a fault of the translator itself.
    static AT: RefCell<Option<MethodKey>> = const { RefCell::new(None) };
    /// The passes that failed on the program.
    static SKIPPED: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
    /// Whether the passes that run now all start again if one of them fails.
    static AGAIN: Cell<bool> = const { Cell::new(false) };
    /// How long each pass has taken so far, those that it runs included.
    static TOOK: RefCell<BTreeMap<&'static str, Duration>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn at(method: &MethodKey) {
    AT.with(|a| *a.borrow_mut() = Some(method.clone()));
}

/// Whether the place is one that the port leaves open.
pub fn is_open(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, _) if name == "todo")
}

/// Whether a part of the expression is one.
pub fn has_open(e: &Expr) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= is_open(e), &mut |_| {});
    found
}

/// Runs a part of the translation, or gives what the panic in it says.
fn caught<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).map_err(|fault| {
        // Not for the pass around the one that failed.
        if fault.is::<Again>() {
            std::panic::resume_unwind(fault);
        }
        let text = fault.downcast_ref::<String>().cloned();
        text.or_else(|| fault.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
    })
}

/// A panic on another thread, with the method that it was at.
pub struct Fault(Box<dyn std::any::Any + Send>, Option<MethodKey>);

/// Runs a part of the translation on a thread of its own.
pub fn apart<T>(run: impl FnOnce() -> T) -> Result<T, Fault> {
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    done.map_err(|fault| Fault(fault, AT.with(|a| a.borrow().clone())))
}

impl Fault {
    /// Goes on with the panic here.
    pub fn raise(self) -> ! {
        AT.with(|a| *a.borrow_mut() = self.1);
        std::panic::resume_unwind(self.0)
    }
}

/// Runs a pass over the whole program that changes it. One that panics has not run: the program is
/// what it was before, and does without the pass from there on.
pub fn pass<T: Clone, R: Default>(name: &'static str, p: &mut T, run: impl FnOnce(&mut T) -> R) -> R {
    if is_skipped(name) {
        return R::default();
    }
    if AGAIN.get() {
        return tried(name, || run(p)).unwrap_or_else(|| again());
    }
    let before = p.clone();
    tried(name, || run(p)).unwrap_or_else(|| {
        *p = before;
        R::default()
    })
}

/// What a pass that fails throws, for all of them to start again.
struct Again;

/// Runs several passes on the program. If one of them panics, all start again without it: that is rare,
/// and a copy of the program for each of them would take longer than most.
pub fn passes<T: Clone>(p: &mut T, run: impl Fn(&mut T)) {
    let before = p.clone();
    let outer = AGAIN.replace(true);
    let done = loop {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(p))) {
            Err(fault) if fault.is::<Again>() => p.clone_from(&before),
            done => break done,
        }
    };
    AGAIN.set(outer);
    done.unwrap_or_else(|fault| std::panic::resume_unwind(fault));
}

/// Whether the passes that run now start again by themselves if one of them fails.
pub fn starts_again() -> bool {
    AGAIN.get()
}

/// Lets them do that.
pub fn again() -> ! {
    std::panic::resume_unwind(Box::new(Again))
}

/// Runs a pass as [`pass`] does, for someone who has the program as it was before: `None` if it
/// panics, now, and what it left is of no use.
pub fn step<T, R: Default>(name: &'static str, p: &mut T, run: impl FnOnce(&mut T) -> R) -> Option<R> {
    if is_skipped(name) { Some(R::default()) } else { tried(name, || run(p)) }
}

/// Runs a pass that only looks at the program, or gives nothing if it panics, now or before.
pub fn tried<T>(name: &'static str, run: impl FnOnce() -> T) -> Option<T> {
    if is_skipped(name) {
        return None;
    }
    let start = Instant::now();
    let done = caught(run).map_err(|says| skip(name, &says)).ok();
    TOOK.with(|t| *t.borrow_mut().entry(name).or_default() += start.elapsed());
    done
}

/// How long the passes have taken in all, those that took the longest first.
pub fn took() -> String {
    let mut all: Vec<(Duration, &str)> = TOOK.with(|t| t.take().into_iter().map(|(n, d)| (d, n)).collect());
    all.sort_by(|a, b| b.cmp(a));
    let some = all.iter().filter(|(d, _)| d.as_millis() >= 100);
    some.map(|(d, name)| format!("{name} {:.1}", d.as_secs_f64())).collect::<Vec<_>>().join(", ")
}

pub fn is_skipped(pass: &str) -> bool {
    SKIPPED.with(|s| s.borrow().contains(pass))
}

fn skip(pass: &'static str, says: &str) {
    crate::explained(&format!("goes on without the pass `{pass}`, which fails here: {says}"));
    SKIPPED.with(|s| s.borrow_mut().insert(pass));
}

/// Forgets which passes failed: another program is translated.
pub fn begin() {
    SKIPPED.with(|s| s.borrow_mut().clear());
}

/// Runs the work on one method. What is returned is a panic in it, as a refusal of that method, so
/// that the work can go on with the others.
pub fn method(key: &MethodKey, run: impl FnOnce()) -> Option<Place> {
    let says = caught(run).err()?;
    let text = format!("{says} (in {} {})", key.0, key.1);
    Some(Place { text, what: fails(&says), methods: vec![key.clone()], ..Place::default() })
}

fn fails(says: &str) -> String {
    format!("the translator fails here: {says}")
}

/// Runs a part of the translation. A panic in it is a refusal of the method that it was at.
pub fn guarded<T>(run: impl FnOnce() -> Result<T, Refusal>) -> Result<T, Refusal> {
    AT.with(|a| *a.borrow_mut() = None);
    caught(run).unwrap_or_else(|says| {
        let methods: Vec<MethodKey> = AT.with(|a| a.borrow().iter().cloned().collect());
        let place = methods.first().map(|(c, m)| format!(" (in {c} {m})")).unwrap_or_default();
        let text = format!("{says}{place}");
        let place = Place { text: text.clone(), what: fails(&says), methods, ..Place::default() };
        Err(Refusal::Mistake(text, vec![place]))
    })
}

/// The text of the marker that the expression is, if it is one.
pub fn marker(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Op(name, args) if name == "todo" => match args.first().map(|a| &a.kind) {
            Some(ExprKind::Str(text)) => Some(text),
            _ => Some(""),
        },
        _ => None,
    }
}

/// Puts markers where the refusals are. False if that changes nothing: the program stays refused.
pub fn leave(p: &mut Closed, refused: &[Place]) -> bool {
    let mut changed = false;
    // A line that several complaints are about gets one marker.
    let mut done: BTreeSet<(&MethodKey, u32)> = BTreeSet::new();
    for r in refused {
        if let ([key, other], 0) = (&r.methods[..], r.line)
            && let Some(like) = p.methods.get(other).cloned()
            && let Some(m) = p.methods.get_mut(key)
            && key.1 == other.1
            && !alike(m, &like)
        {
            changed |= done.insert((key, 0));
            called_like(m, &like, &r.what, &mut p.exprs);
            continue;
        }
        for key in &r.methods {
            if !done.insert((key, r.line)) {
                continue;
            }
            let Some(m) = p.methods.get_mut(key) else { continue };
            let Some(body) = &mut m.body else { continue };
            let mut marks = Marks { next: p.exprs, what: brief(&r.what), line: r.line };
            let before = whole(body).is_some();
            if before || r.line == 0 || !marks.statement(body) {
                if matches!(&body[..], [Stmt { kind: StmtKind::Expr(e), .. }] if marker(e).is_some()) {
                    continue;
                }
                let line = if r.line > 0 { r.line } else { m.line };
                // The program knows on what the method would do, unless that is refused, too.
                let ty = if before || body.is_empty() { Type::Void } else { Type::Bool };
                let mark = Expr { id: marks.id(), ty, line, kind: ExprKind::Null };
                let c = marks.marked(mark);
                let kind = match c.ty {
                    Type::Bool => StmtKind::If { c, t: std::mem::take(body), e: Vec::new() },
                    _ => StmtKind::Expr(c),
                };
                *body = vec![Stmt { line, kind }];
            }
            p.exprs = marks.next;
            changed = true;
        }
    }
    changed
}

/// Whether the two methods are called in the same way.
fn alike(a: &Method, b: &Method) -> bool {
    a.ret == b.ret
        && a.params.len() == b.params.len()
        && a.params.iter().zip(&b.params).all(|(a, b)| a.ty == b.ty)
}

/// Leaves a method open that something else calls in another way than it can be called.
fn called_like(m: &mut Method, like: &Method, what: &str, exprs: &mut u32) {
    m.ret = like.ret.clone();
    m.params.iter_mut().zip(&like.params).for_each(|(a, b)| a.ty = b.ty.clone());
    let mut marks = Marks { next: *exprs, what: brief(what), line: m.line };
    let mark = Expr { id: marks.id(), ty: Type::Void, line: m.line, kind: ExprKind::Null };
    let mark = marks.marked(mark);
    m.body = Some(vec![Stmt { line: m.line, kind: StmtKind::Expr(mark) }]);
    *exprs = marks.next;
}

/// The marker that stands for the whole method, if the body has one: `if todo("..") { what it does }`.
fn whole(body: &[Stmt]) -> Option<&Expr> {
    match body {
        [Stmt { kind: StmtKind::If { c, .. }, .. }, ..] => marker(c).map(|_| c),
        _ => None,
    }
}

/// The program as it is written: nothing but the marker of a method that is left open. What that would
/// do is known until then, so that a field which only it gives a value is not taken for one that never
/// has any.
pub fn told(p: &Closed) -> Option<Closed> {
    let body = |m: &crate::ir::Method| -> Option<Vec<Stmt>> {
        let c = whole(m.body.as_deref()?)?;
        let line = c.line;
        Some(vec![Stmt { line, kind: StmtKind::Expr(Expr { ty: Type::Void, ..c.clone() }) }])
    };
    if !p.methods.values().any(|m| body(m).is_some()) {
        return None;
    }
    let mut out = p.clone();
    for m in out.methods.values_mut() {
        if let Some(only) = body(m) {
            m.body = Some(only);
        }
    }
    Some(out)
}

/// The first line of what a refusal says, without the marks of the generator.
fn brief(what: &str) -> String {
    let first = what.lines().next().unwrap_or("").trim();
    first.strip_prefix("error: ").unwrap_or(first).to_string()
}

struct Marks {
    next: u32,
    what: String,
    line: u32,
}

impl Marks {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn marked(&mut self, e: Expr) -> Expr {
        let text =
            Expr { id: self.id(), ty: Type::Str, line: e.line, kind: ExprKind::Str(self.what.clone()) };
        Expr { kind: ExprKind::Op("todo".into(), vec![text]), ..e }
    }

    fn mark(&mut self, e: &mut Expr) {
        let old = std::mem::replace(e, Expr { id: 0, ty: Type::Void, line: 0, kind: ExprKind::Null });
        *e = self.marked(old);
    }

    /// Marks the innermost statement that has something on the line.
    fn statement(&mut self, body: &mut [Stmt]) -> bool {
        body.iter_mut().any(|s| {
            // The bodies of switches and functions are inside of expressions.
            let mut inner = worked_out(s).is_some_and(|e| self.inside(e));
            match &mut s.kind {
                _ if inner => {}
                StmtKind::If { t, e, .. } => inner = self.statement(t) || self.statement(e),
                StmtKind::Loop { body, update, .. } => inner = self.statement(body) || self.statement(update),
                StmtKind::Each { body, .. } | StmtKind::Block(body) | StmtKind::Labeled { body, .. } => {
                    inner = self.statement(body)
                }
                StmtKind::Try { body, catches, last, .. } => {
                    inner = self.statement(body)
                        || catches.iter_mut().any(|c| self.statement(&mut c.body))
                        || self.statement(last)
                }
                _ => {}
            }
            inner || self.own(s)
        })
    }

    /// Marks a statement of a body in the expression.
    fn inside(&mut self, e: &mut Expr) -> bool {
        let done = std::cell::Cell::new(false);
        let this = RefCell::new(self);
        children_mut(e, &mut |e| done.set(done.get() || this.borrow_mut().inside(e)), &mut |body| {
            done.set(done.get() || this.borrow_mut().statement(body))
        });
        done.get()
    }

    /// Marks what the statement itself works out, if that is on the line.
    fn own(&mut self, s: &mut Stmt) -> bool {
        let (at, wanted) = (s.line, self.line);
        let here = |e: &Expr| {
            let found = std::cell::Cell::new(at == wanted);
            let look = |line: u32| found.set(found.get() || line == wanted);
            walk_expr(e, &mut |e| look(e.line), &mut |s| look(s.line));
            found.get() && marker(e).is_none()
        };
        let Some(e) = worked_out(s).filter(|e| here(e)) else { return false };
        self.mark(e);
        if let StmtKind::Throw(e) = &s.kind {
            s.kind = StmtKind::Expr(Expr { ty: Type::Void, ..e.clone() });
        }
        true
    }
}

/// The expression that the statement itself has.
fn worked_out(s: &mut Stmt) -> Option<&mut Expr> {
    match &mut s.kind {
        StmtKind::Expr(e)
        | StmtKind::Let { init: Some(e), .. }
        | StmtKind::Return(Some(e))
        | StmtKind::Yield(e)
        | StmtKind::Throw(e)
        | StmtKind::If { c: e, .. }
        | StmtKind::Loop { cond: Some(e), .. }
        | StmtKind::Each { over: e, .. } => Some(e),
        _ => None,
    }
}

/// A marker that the program keeps: the place in the source, the method, and what is missing.
#[derive(Default)]
pub struct Open {
    pub place: String,
    pub line: u32,
    pub method: MethodKey,
    pub what: String,
    /// The Rust function that has it, where the program has one.
    pub function: Option<String>,
}

/// What the front end left out, then the markers of the program in the order of the source.
pub fn open(program: &Program, p: &Closed) -> Vec<Open> {
    let mut out = Vec::new();
    for (key, m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let Some(what) = marker(e) {
                    let line = if e.line > 0 { e.line } else { m.line };
                    let file = p.classes.get(&key.0).map_or("", |c| &c.file);
                    let place = format!("{file}:{line}");
                    out.push(Open {
                        place,
                        line,
                        method: key.clone(),
                        what: what.to_string(),
                        function: None,
                    });
                }
            },
            &mut |_| {},
        );
    }
    out.sort_by(|a, b| {
        let file = |o: &Open| p.classes.get(&o.method.0).map(|c| c.file.clone());
        (file(a), a.line, &a.method, &a.what).cmp(&(file(b), b.line, &b.method, &b.what))
    });
    // A generic method can be there several times.
    out.dedup_by(|a, b| a.place == b.place && a.what == b.what);
    let left = program.open.iter().map(|(place, what)| Open {
        place: place.clone(),
        what: what.clone(),
        ..Open::default()
    });
    left.chain(out).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Method, MethodKind};

    #[test]
    fn what_a_method_that_is_left_open_would_do_stays_known() {
        let key: MethodKey = ("Node".into(), "choose/0".into());
        let one = |kind: ExprKind, ty: Type| Expr { id: 0, ty, line: 3, kind };
        let field = ExprKind::Field {
            obj: Box::new(one(ExprKind::This, Type::Class("Node".into(), Vec::new()))),
            class: "Node".into(),
            name: "cost".into(),
        };
        let gives = ExprKind::Assign {
            target: Box::new(one(field, Type::I32)),
            value: Box::new(one(ExprKind::Int(3), Type::I32)),
        };
        let body = vec![Stmt { line: 3, kind: StmtKind::Expr(one(gives, Type::I32)) }];
        let method = Method {
            name: "choose".into(),
            short: "choose".into(),
            kind: MethodKind::Instance,
            params: Vec::new(),
            ret: Type::Void,
            body: Some(body),
            tparams: Vec::new(),
            tests: Vec::new(),
            line: 2,
        };
        let mut p = Closed::default();
        p.exprs = 9;
        p.methods.insert(key.clone(), method);
        let sets_it = |p: &Closed| {
            let mut found = false;
            let body = p.methods[&key].body.as_deref().expect("it has one");
            walk(body, &mut |e| found |= matches!(e.kind, ExprKind::Assign { .. }), &mut |_| {});
            found
        };
        let refused = [Place { methods: vec![key.clone()], ..Place::from("error: a borrow".to_string()) }];
        assert!(leave(&mut p, &refused) && sets_it(&p));
        let told = told(&p).expect("a method is open");
        assert!(!sets_it(&told));
        let body = told.methods[&key].body.as_deref().expect("it has one");
        assert!(matches!(body, [Stmt { kind: StmtKind::Expr(e), .. }] if marker(e) == Some("a borrow")));
        // What stands in the way even so is not kept.
        assert!(leave(&mut p, &refused) && !sets_it(&p));
        assert!(!leave(&mut p, &refused));
    }

    #[test]
    fn a_pass_that_fails_has_not_run_and_does_not_run_again() {
        super::begin();
        let mut program = vec![1, 2];
        let fails = |p: &mut Vec<i32>| {
            p.clear();
            p[7] == 0
        };
        assert!(!super::pass("clearing", &mut program, fails) && program == [1, 2]);
        assert!(super::is_skipped("clearing") && !super::is_skipped("adding"));
        super::passes(&mut program, |p| {
            super::pass("adding first", p, |p| p.push(3));
            super::pass("around", p, |p| super::pass("failing", p, fails));
        });
        assert!(super::is_skipped("failing") && !super::is_skipped("around") && program == [1, 2, 3]);
        program.pop();
        assert!(super::pass("adding", &mut program, |p| {
            p.push(3);
            true
        }));
        assert_eq!(program, [1, 2, 3]);
        assert_eq!(super::tried("clearing", || 1), None);
        super::begin();
        assert_eq!(super::tried("clearing", || 1), Some(1));
        super::begin();
    }

    #[test]
    fn overriding_method_is_called_like_the_other() {
        let method = |ret: Type| Method {
            name: "all/0".into(),
            short: "all".into(),
            kind: MethodKind::Instance,
            params: Vec::new(),
            ret,
            body: Some(Vec::new()),
            tparams: Vec::new(),
            tests: Vec::new(),
            line: 3,
        };
        let list = method(Type::List(Box::new(Type::Str)));
        let mut set = method(Type::Set(Box::new(Type::Str)));
        let mut exprs = 7;
        super::called_like(&mut set, &list, "one variable holds both list and set", &mut exprs);
        assert!(super::alike(&set, &list) && exprs > 7);
        assert!(super::whole(set.body.as_deref().unwrap_or_default()).is_none());
        assert!(!set.body.unwrap_or_default().is_empty());
    }
}
