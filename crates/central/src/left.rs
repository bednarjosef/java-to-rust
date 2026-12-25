//! What a port leaves open. A construct that has no counterpart stands in the program as the
//! operation `todo` with a short text, and in Rust as `todo!("Thread.start")`. A front end puts it
//! there for what Core cannot say; this module does for what the generator, or rustc, refuses: for
//! the statement that it is in, and for the whole body of its function where that does not do.

use crate::Refusal;
use crate::ir::{Expr, ExprKind, Program, Stmt, StmtKind, Type, children_mut, walk, walk_expr};
use crate::specialize::{Closed, MethodKey};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// A place of the program that stands in the way.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// `FILE:LINE: what is there`, as a person reads it.
    pub text: String,
    pub what: String,
    /// The methods that it is in, if it is in any, and the line.
    pub methods: Vec<MethodKey>,
    pub line: u32,
}

impl From<String> for Place {
    fn from(text: String) -> Place {
        Place { what: text.clone(), text, methods: Vec::new(), line: 0 }
    }
}

thread_local! {
    /// The method that is being worked on, for a fault of the translator itself.
    static AT: RefCell<Option<MethodKey>> = const { RefCell::new(None) };
}

pub fn at(method: &MethodKey) {
    AT.with(|a| *a.borrow_mut() = Some(method.clone()));
}

/// Whether the place is one that the port leaves open.
pub fn is_open(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, _) if name == "todo")
}

/// Runs a part of the translation, or gives what the panic in it says.
fn caught<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).map_err(|fault| {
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

/// Runs the work on one method. What is returned is a panic in it, as a refusal of that method, so
/// that the work can go on with the others.
pub fn method(key: &MethodKey, run: impl FnOnce()) -> Option<Place> {
    let says = caught(run).err()?;
    let text = format!("{says} (in {} {})", key.0, key.1);
    Some(Place { text, what: fails(&says), methods: vec![key.clone()], line: 0 })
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
        Err(Refusal::Mistake(text.clone(), vec![Place { text, what: fails(&says), methods, line: 0 }]))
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
        for key in &r.methods {
            if !done.insert((key, r.line)) {
                continue;
            }
            let Some(m) = p.methods.get_mut(key) else { continue };
            let Some(body) = &mut m.body else { continue };
            let mut marks = Marks { next: p.exprs, what: brief(&r.what), line: r.line };
            if r.line == 0 || !marks.statement(body) {
                if matches!(&body[..], [Stmt { kind: StmtKind::Expr(e), .. }] if marker(e).is_some()) {
                    continue;
                }
                let line = if r.line > 0 { r.line } else { m.line };
                let e = Expr { id: marks.id(), ty: Type::Void, line, kind: ExprKind::Null };
                let e = marks.marked(e);
                *body = vec![Stmt { line, kind: StmtKind::Expr(e) }];
            }
            p.exprs = marks.next;
            changed = true;
        }
    }
    changed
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
