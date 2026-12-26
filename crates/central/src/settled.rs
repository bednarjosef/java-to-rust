//! Containers that a method fills before it gives them away, and that nothing changes afterwards:
//! `List<Statement> body = new ArrayList<>(); while (..) body.add(..); return new Block(body);`.
//! From then on such a list is as good as one that is never written: a copy of it cannot be told
//! from it, and the objects that hold it are values. A method that gets the list and does not keep
//! it can ask it, or fill it on.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// The parameters that a method does not keep, each with the changes that it makes there itself, and
/// with the parameters of other methods that it hands it to.
type Lent<'a> = HashMap<(&'a MethodKey, usize), Loan<'a>>;

#[derive(Default)]
struct Loan<'a> {
    changed: HashSet<ExprId>,
    onto: HashSet<(&'a MethodKey, usize)>,
}

/// The nodes of such containers. `writes` are all changes of containers: the expression that is
/// changed, and its node.
pub fn find(p: &Closed, f: &Facts, writes: &[(ExprId, u32)]) -> HashSet<u32> {
    let mut nodes: HashSet<u32> = writes.iter().map(|(_, n)| f.root(*n)).collect();
    let written: HashSet<ExprId> = writes.iter().map(|(e, _)| *e).collect();
    let functions = functions(p);
    let lent = lent(p, f, &written, &functions);
    let (mut good, mut bad): (HashSet<ExprId>, HashSet<ExprId>) = (HashSet::new(), HashSet::new());
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let mut walk = Walk::new(p, f, &written, &functions, &lent);
        let own = m.params.iter().enumerate().filter(|(i, _)| lent.contains_key(&(k, *i)));
        walk.own = own.map(|(_, q)| q.name.as_str()).collect();
        walk.stmts(body, Around::default());
        bad.extend(walk.bad);
        for life in walk.locals.into_values().chain(walk.before) {
            if life.settles() { &mut good } else { &mut bad }.extend(life.changed);
        }
    }
    let mut walk = Walk::new(p, f, &written, &functions, &lent);
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk.expr(e, Around::default()));
    let constants = p.classes.values().flat_map(|c| &c.constants);
    constants.flat_map(|k| &k.args).for_each(|e| walk.expr(e, Around::default()));
    bad.extend(walk.bad);
    for (e, n) in writes {
        if !good.contains(e) || bad.contains(e) {
            nodes.remove(&f.root(*n));
        }
    }
    nodes
}

/// The methods of interfaces that functions stand for.
fn functions<'a>(p: &'a Closed) -> HashSet<&'a str> {
    let mut out = HashSet::new();
    let mut see = |e: &'a Expr| {
        if let ExprKind::Lambda { method: Some(m), .. } = &e.kind {
            out.insert(m.as_str());
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    let constants = p.classes.values().flat_map(|c| &c.constants);
    constants.flat_map(|k| &k.args).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    out
}

/// The parameters for containers that their methods only ask and change, and hand to other such
/// methods.
fn lent<'a>(
    p: &'a Closed,
    f: &'a Facts,
    written: &'a HashSet<ExprId>,
    functions: &'a HashSet<&'a str>,
) -> Lent<'a> {
    let mut out: Lent = HashMap::new();
    for (key, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let none = HashMap::new();
        let mut walk = Walk::new(p, f, written, functions, &none);
        for (i, q) in m.params.iter().enumerate() {
            let known = f.locals.get(&(key.clone(), q.name.clone()));
            if known.is_some_and(|t| is_container(f.shape(*t))) {
                walk.params.insert(&q.name, (i, Loan::default(), false));
            }
        }
        if walk.params.is_empty() {
            continue;
        }
        walk.stmts(body, Around::default());
        let kept = walk.params.into_values().filter(|(_, _, kept)| !kept);
        out.extend(kept.map(|(i, loan, _)| ((key, i), loan)));
    }
    // What a method hands on is kept if the other method keeps it.
    loop {
        let all: HashSet<_> = out.keys().copied().collect();
        out.retain(|_, loan| loan.onto.is_subset(&all));
        if out.len() == all.len() {
            break;
        }
    }
    // What the other methods change there is changed here.
    loop {
        let mut more: Vec<((&MethodKey, usize), Vec<ExprId>)> = Vec::new();
        for (key, loan) in &out {
            let theirs = loan.onto.iter().flat_map(|k| &out[k].changed);
            let new: Vec<ExprId> = theirs.filter(|e| !loan.changed.contains(*e)).copied().collect();
            if !new.is_empty() {
                more.push((*key, new));
            }
        }
        if more.is_empty() {
            return out;
        }
        for (key, new) in more {
            out.get_mut(&key).expect("a parameter").changed.extend(new);
        }
    }
}

fn is_container(shape: &Shape) -> bool {
    matches!(shape, Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map)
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

struct Walk<'a, 'b> {
    p: &'a Closed,
    f: &'a Facts,
    written: &'a HashSet<ExprId>,
    /// The methods of interfaces that functions stand for.
    functions: &'a HashSet<&'a str>,
    /// What methods do with their parameters; nothing while that is still looked for.
    lent: &'b Lent<'a>,
    at: usize,
    loops: Vec<usize>,
    next: usize,
    locals: HashMap<&'a str, Life>,
    /// Those whose names went to other locals.
    before: Vec<Life>,
    /// The parameters of the method that are looked at: the place of each, what happens to it, and
    /// whether the method keeps it.
    params: HashMap<&'a str, (usize, Loan<'a>, bool)>,
    /// The parameters that the method only has as a loan: what happens to them is their owner's.
    own: HashSet<&'a str>,
    /// The changes that methods make to containers that are not only a local's.
    bad: Vec<ExprId>,
}

impl<'a, 'b> Walk<'a, 'b> {
    fn new(
        p: &'a Closed,
        f: &'a Facts,
        written: &'a HashSet<ExprId>,
        functions: &'a HashSet<&'a str>,
        lent: &'b Lent<'a>,
    ) -> Walk<'a, 'b> {
        Walk {
            p,
            f,
            written,
            functions,
            lent,
            at: 0,
            loops: Vec::new(),
            next: 0,
            locals: HashMap::new(),
            before: Vec::new(),
            params: HashMap::new(),
            own: HashSet::new(),
            bad: Vec::new(),
        }
    }

    /// The methods that the call or the constructor can run, and whether those are all.
    fn runs(&self, e: &Expr) -> (Vec<&'a MethodKey>, bool) {
        let keys: Vec<MethodKey> = match (&e.kind, &e.ty) {
            (ExprKind::New { ctor, .. }, Type::Class(c, _)) => vec![(c.clone(), ctor.clone())],
            (ExprKind::Call { class, method, recv: None, .. }, _) => vec![(class.clone(), method.clone())],
            (ExprKind::Call { class, method, direct: true, .. }, _) => {
                self.p.implementation(class, method).map(|c| (c, method.clone())).into_iter().collect()
            }
            (ExprKind::Call { class, method, .. }, _) => {
                self.p.targets(class, method).into_iter().map(|(_, c)| (c, method.clone())).collect()
            }
            _ => Vec::new(),
        };
        let known: Vec<_> = keys.iter().filter_map(|k| Some(self.p.methods.get_key_value(k)?.0)).collect();
        let function = matches!(&e.kind, ExprKind::Call { method, recv: Some(_), .. }
            if self.functions.contains(method.as_str()));
        let all = !known.is_empty() && known.len() == keys.len() && !function;
        (known, all)
    }

    /// Hands the argument to the methods' parameter `i`; `false` if one of them can keep it.
    fn lend(&mut self, a: &'a Expr, to: &[&'a MethodKey], i: usize, around: Around) -> bool {
        let Some(name) = local(a) else { return false };
        if let Some((_, loan, _)) = self.params.get_mut(name) {
            loan.onto.extend(to.iter().map(|k| (*k, i)));
            return !around.late;
        }
        if self.own.contains(name) && !self.locals.contains_key(name) {
            return !around.late;
        }
        let lent: Vec<&Loan> = to.iter().filter_map(|k| self.lent.get(&(*k, i))).collect();
        if lent.len() < to.len() || around.late || !self.locals.contains_key(name) {
            return false;
        }
        let changed: Vec<ExprId> = lent.iter().flat_map(|l| &l.changed).copied().collect();
        self.at += 1;
        if !changed.is_empty() {
            let life = self.locals.get_mut(name).expect("a local");
            life.changes.push(Use { at: self.at, loops: self.loops.clone(), around });
            life.changed.extend(changed);
        }
        true
    }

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
                        self.before.extend(self.locals.insert(name, life));
                    }
                }
            }
            StmtKind::Return(Some(e)) => self.expr(e, Around { leaves: !around.stays, ..around }),
            StmtKind::Construct { on: Type::Class(c, _), ctor, args, .. } => {
                let known = self.p.methods.get_key_value(&(c.clone(), ctor.clone()));
                self.to(
                    &known.map(|(k, _)| k).into_iter().collect::<Vec<_>>(),
                    known.is_some(),
                    args,
                    around,
                );
            }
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
            // Whether it is there.
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                self.on(l, around);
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
                    ExprKind::Local(n) => {
                        if let Some(life) = self.locals.remove(n.as_str()) {
                            self.bad.extend(life.changed);
                        }
                        if let Some((_, _, kept)) = self.params.get_mut(n.as_str()) {
                            *kept = true;
                        }
                    }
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
            ExprKind::Call { args, recv, .. } => {
                recv.iter().for_each(|e| self.expr(e, around));
                self.hand(e, args, around);
            }
            ExprKind::New { args, .. } => self.hand(e, args, around),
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

    /// Hands the arguments to what the call runs.
    fn hand(&mut self, call: &'a Expr, args: &'a [Expr], around: Around) {
        let (to, all) = self.runs(call);
        self.to(&to, all, args, around);
    }

    fn to(&mut self, to: &[&'a MethodKey], all: bool, args: &'a [Expr], around: Around) {
        for (i, a) in args.iter().enumerate() {
            if all && self.lend(a, to, i, around) {
                continue;
            }
            self.expr(a, around);
            // A new one that only the method sees can change.
            if !new(a) {
                let lent = to.iter().filter_map(|k| self.lent.get(&(*k, i)));
                self.bad.extend(lent.flat_map(|l| &l.changed));
            }
        }
    }

    /// The container that something is asked of: a local that is one is not given away, but for a
    /// function that asks later.
    fn on(&mut self, e: &'a Expr, around: Around) {
        if around.late || local(e).is_none() {
            self.expr(e, around);
        }
    }

    /// Whether the operation on `on` gives something of its own, such as a copy, or an element: no other
    /// way to the container.
    fn only_asks(&self, e: &Expr, on: &Expr) -> bool {
        if new(e) {
            return true;
        }
        let (Some(from), Some(to)) = (self.f.exprs[on.id as usize], self.f.exprs[e.id as usize]) else {
            return false;
        };
        let from = self.f.node(from);
        let element = from.args.iter().any(|a| self.f.root(a.node) == self.f.root(to.node));
        let shape = self.f.shape(to);
        element || !is_container(shape) && *shape != Shape::Entry
    }

    fn note(&mut self, name: &str, around: Around, changed: Option<ExprId>) {
        self.at += 1;
        if let Some((_, loan, kept)) = self.params.get_mut(name) {
            match changed {
                Some(id) if !around.late => _ = loan.changed.insert(id),
                _ => *kept = true,
            }
            return;
        }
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
                    n.starts_with("new") || n.contains("copy") || matches!(n, "sized" | "empty")
                })
        }
        _ => false,
    }
}
