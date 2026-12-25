//! Containers that a method fills before it gives them away, and that nothing changes afterwards:
//! `List<Statement> body = new ArrayList<>(); while (..) body.add(..); return new Block(body);`.
//! From then on such a list is as good as one that is never written: a copy of it cannot be told
//! from it, and the objects that hold it are values.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::{HashMap, HashSet};

/// The nodes of such containers. `writes` are all changes of containers: the expression that is
/// changed, and its node.
pub fn find(p: &Closed, f: &Facts, writes: &[(ExprId, u32)]) -> HashSet<u32> {
    let mut nodes: HashSet<u32> = writes.iter().map(|(_, n)| f.root(*n)).collect();
    let written: HashSet<ExprId> = writes.iter().map(|(e, _)| *e).collect();
    let mut good: HashSet<ExprId> = HashSet::new();
    for m in p.methods.values() {
        let Some(body) = &m.body else { continue };
        let mut walk =
            Walk { f, written: &written, at: 0, loops: Vec::new(), next: 0, locals: HashMap::new() };
        walk.stmts(body, Around::default());
        good.extend(walk.locals.into_values().filter(Life::settles).flat_map(|l| l.changed));
    }
    for (e, n) in writes {
        if !good.contains(e) {
            nodes.remove(&f.root(*n));
        }
    }
    nodes
}

/// What is around an expression.
#[derive(Clone, Copy, Default)]
struct Around {
    /// It is what a `return` gives, and nothing of the method runs after that.
    leaves: bool,
    /// A `return` here does not end the method: it has a `finally` around it, or is a lambda's.
    stays: bool,
    /// It is in a lambda, which runs who knows when.
    late: bool,
}

struct Use {
    at: usize,
    loops: Vec<usize>,
    around: Around,
}

/// What happens to a local that starts with a new container.
struct Life {
    loops: usize,
    changes: Vec<Use>,
    changed: Vec<ExprId>,
    given: Vec<Use>,
}

impl Life {
    /// Whether no change can come after the container was given to something else.
    fn settles(&self) -> bool {
        let follows = |c: &Use, g: &Use| {
            if g.around.leaves {
                return c.around.leaves && c.at > g.at;
            }
            let round = |u: &Use| u.loops.get(self.loops).copied();
            c.at > g.at || round(c).is_some() && round(c) == round(g)
        };
        self.changes.iter().all(|c| !c.around.late && !self.given.iter().any(|g| follows(c, g)))
    }
}

struct Walk<'a> {
    f: &'a Facts,
    written: &'a HashSet<ExprId>,
    at: usize,
    loops: Vec<usize>,
    next: usize,
    locals: HashMap<&'a str, Life>,
}

impl<'a> Walk<'a> {
    fn stmts(&mut self, body: &'a [Stmt], around: Around) {
        body.iter().for_each(|s| self.stmt(s, around));
    }

    fn stmt(&mut self, s: &'a Stmt, around: Around) {
        match &s.kind {
            StmtKind::Let { name, init, .. } => {
                if let Some(e) = init {
                    self.expr(e, around);
                    if new(e) {
                        let life = Life {
                            loops: self.loops.len(),
                            changes: Vec::new(),
                            changed: Vec::new(),
                            given: Vec::new(),
                        };
                        self.locals.insert(name, life);
                    }
                }
            }
            StmtKind::Return(Some(e)) => self.expr(e, Around { leaves: !around.stays, ..around }),
            StmtKind::Loop { .. } => {
                self.next += 1;
                self.loops.push(self.next);
                self.parts(s, around);
                self.loops.pop();
            }
            StmtKind::Each { over, body, .. } => {
                if local(over).is_none() {
                    self.expr(over, around);
                }
                self.next += 1;
                self.loops.push(self.next);
                self.stmts(body, around);
                self.loops.pop();
            }
            StmtKind::Try { last, .. } if !last.is_empty() => {
                self.parts(s, Around { stays: true, ..around });
            }
            _ => self.parts(s, around),
        }
    }

    fn parts(&mut self, s: &'a Stmt, around: Around) {
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(e, around));
        stmts.into_iter().for_each(|s| self.stmt(s, around));
    }

    fn expr(&mut self, e: &'a Expr, around: Around) {
        if let Some(name) = local(e) {
            return self.note(name, around, None);
        }
        let mut change = None;
        match &e.kind {
            ExprKind::Lambda { body, .. } => {
                return self.stmts(body, Around { leaves: false, stays: true, late: true });
            }
            ExprKind::Index { array, index } => {
                self.on(array, around);
                self.expr(index, around);
            }
            ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
                self.expr(value, around);
                match &target.kind {
                    ExprKind::Index { array, index } => {
                        self.expr(index, around);
                        self.on(array, around);
                        change = Some(&**array);
                    }
                    // Another container from here on.
                    ExprKind::Local(n) => _ = self.locals.remove(n.as_str()),
                    _ => self.expr(target, around),
                }
            }
            ExprKind::Op(name, args) => {
                let changed = usize::from(name == "array.copy") * 2;
                for (i, a) in args.iter().enumerate() {
                    if i == 0 && self.only_asks(e, a) || self.written.contains(&a.id) && i == changed {
                        self.on(a, around);
                    } else {
                        self.expr(a, around);
                    }
                }
                change = args.get(changed);
            }
            _ => {
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e, around));
                stmts.into_iter().for_each(|s| self.stmt(s, around));
            }
        }
        if let Some(changed) = change
            && let Some(name) = local(changed)
            && self.written.contains(&changed.id)
        {
            self.note(name, around, Some(changed.id));
        }
    }

    /// The container that something is asked of: a local that is one is not given away, but for a
    /// function that asks later.
    fn on(&mut self, e: &'a Expr, around: Around) {
        if around.late || local(e).is_none() {
            self.expr(e, around);
        }
    }

    /// Whether the operation on `on` gives something of its own, or an element: no other way to the
    /// container.
    fn only_asks(&self, e: &Expr, on: &Expr) -> bool {
        let (Some(from), Some(to)) = (self.f.exprs[on.id as usize], self.f.exprs[e.id as usize]) else {
            return false;
        };
        let from = self.f.node(from);
        let element = from.args.iter().any(|a| self.f.root(a.node) == self.f.root(to.node));
        let shape = self.f.shape(to);
        let container = matches!(shape, Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map);
        element || !container && *shape != Shape::Entry
    }

    fn note(&mut self, name: &str, around: Around, changed: Option<ExprId>) {
        self.at += 1;
        let Some(life) = self.locals.get_mut(name) else { return };
        let at = Use { at: self.at, loops: self.loops.clone(), around };
        match changed {
            Some(id) => {
                life.changes.push(at);
                life.changed.push(id);
            }
            None => life.given.push(at),
        }
    }
}

fn local(e: &Expr) -> Option<&str> {
    if let ExprKind::Local(n) = &e.kind { Some(n) } else { None }
}

/// Whether the value is a container that nothing else holds.
fn new(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::NewArray(_) | ExprKind::Items(_) => true,
        ExprKind::Op(name, _) => {
            matches!(name.as_str(), "array.clone" | "str.chars" | "str.split" | "str.split_limit")
                || name.split('.').nth(1).is_some_and(|n| {
                    n.starts_with("new") || n.starts_with("copy") || matches!(n, "sized" | "empty")
                })
        }
        _ => false,
    }
}
