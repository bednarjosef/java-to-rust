//! Which failures the program can tell. Java lets every method raise; Rust writes a failure into
//! the type of each function that has one. So only failures that something catches become
//! `Result`s, along the calls between the place that raises and the place that catches. All others
//! end the program where they happen.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A `finally` or a resource: it has to run whatever is raised.
pub const ANY: &str = "*";

#[derive(Default)]
pub struct Failures {
    /// What is caught around some call of each method, the calls of its callers included.
    pub observed: HashMap<MethodKey, BTreeSet<String>>,
    /// The methods that give a `Result`, under the name their whole family shares.
    pub fails: HashSet<MethodKey>,
    /// What each of them can fail with.
    pub thrown: HashMap<MethodKey, BTreeSet<String>>,
    /// The failures of the machine that can happen in each method, or in what it calls.
    pub implicit: HashMap<MethodKey, BTreeSet<&'static str>>,
}

/// Core's name of the failure that an operation raises when it cannot do its work.
pub fn raised_by(op: &str) -> Option<&'static str> {
    Some(match op {
        "int.parse" | "int.parse_radix" | "float.parse" => "Number",
        "enum.value_of" => "Argument",
        "opt.get" | "deque.pop_front" | "deque.pop_back" | "deque.first" | "deque.last" | "list.first"
        | "list.last" | "list.remove_first" | "list.remove_last" | "map.first_key" | "map.last_key"
        | "set.first" | "set.last" | "iter.next" | "list.max" | "list.min" => "Missing",
        "list.at" | "list.put" | "list.take_at" | "list.take_last" | "list.heap_pop" | "str.at" => "Index",
        "map.at" | "map.take" | "set.take_out" => "Key",
        "list.place_of" | "list.take_out" | "int.read" | "float.read" | "or_empty" | "float.in_domain" => {
            "Argument"
        }
        "int.floor_div" | "int.floor_mod" | "int.quotient" | "float.quotient" | "float.floor_div"
        | "float.floor_mod" => "Division",
        "math.add_exact" | "math.mul_exact" | "math.sub_exact" => "Arithmetic",
        "input.next_i32" | "input.next_f64" | "input.next_i64" => "Mismatch",
        _ => return None,
    })
}

/// The failure of an operation that Rust has too, as a panic: an index, a division, a missing value.
pub fn panics(e: &Expr) -> Option<&'static str> {
    match &e.kind {
        ExprKind::Index { .. } => Some("ArrayIndex"),
        ExprKind::Binary { op: BinOp::Div | BinOp::Rem, l, r } if l.ty.is_int() => match r.kind {
            ExprKind::Int(n) if n != 0 => None,
            _ => Some("Arithmetic"),
        },
        ExprKind::Update { op: BinOp::Div | BinOp::Rem, value, at, .. } if at.is_int() => match value.kind {
            ExprKind::Int(n) if n != 0 => None,
            _ => Some("Arithmetic"),
        },
        ExprKind::Op(name, _) => match name.as_str() {
            "list.get" | "list.set" | "list.remove_at" | "list.insert" | "list.sub" => Some("Index"),
            "str.char_at" | "str.sub" | "str.sub_from" => Some("TextIndex"),
            _ => None,
        },
        _ => None,
    }
}

pub fn find(p: &Closed, group: &dyn Fn(&MethodKey) -> MethodKey, frozen: &dyn Fn(&Expr) -> bool) -> Failures {
    let mut calls: Vec<(MethodKey, MethodKey, BTreeSet<String>)> = Vec::new();
    let mut raises: Vec<(MethodKey, String, BTreeSet<String>)> = Vec::new();
    for (k, m) in &p.methods {
        let mut v = Visit {
            p,
            group,
            frozen,
            method: k.clone(),
            around: Vec::new(),
            calls: &mut calls,
            raises: &mut raises,
        };
        v.stmts(m.body.as_deref().unwrap_or_default());
    }
    let mut out = Failures::default();
    loop {
        let mut changed = false;
        for (from, to, around) in &calls {
            let mut set = around.clone();
            set.extend(out.observed.get(&group(from)).into_iter().flatten().cloned());
            let known = out.observed.entry(to.clone()).or_default();
            let n = known.len();
            known.extend(set);
            changed |= known.len() != n;
        }
        if !changed {
            break;
        }
    }
    let mut thrown: HashMap<MethodKey, BTreeSet<String>> = HashMap::new();
    loop {
        let mut changed = false;
        let mut found: Vec<(MethodKey, String)> = Vec::new();
        for (m, class, around) in &raises {
            if !caught(p, class, around) {
                found.push((group(m), class.clone()));
            }
        }
        for (from, to, around) in &calls {
            for class in thrown.get(to).into_iter().flatten() {
                if !caught(p, class, around) {
                    found.push((group(from), class.clone()));
                }
            }
        }
        for (m, class) in found {
            if out.observed.get(&m).is_some_and(|o| observes(p, &class, o)) {
                changed |= thrown.entry(m).or_default().insert(class);
            }
        }
        if !changed {
            break;
        }
    }
    out.fails = thrown.keys().cloned().collect();
    out.thrown = thrown;
    for (k, m) in &p.methods {
        let own = &mut |e: &Expr| {
            if let Some(kind) = panics(e) {
                out.implicit.entry(group(k)).or_default().insert(kind);
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), own, &mut |_| {});
    }
    loop {
        let mut changed = false;
        for (from, to, _) in &calls {
            let more = out.implicit.get(to).cloned().unwrap_or_default();
            if !more.is_empty() {
                let known = out.implicit.entry(group(from)).or_default();
                let n = known.len();
                known.extend(more);
                changed |= known.len() != n;
            }
        }
        if !changed {
            break;
        }
    }
    out
}

/// The failures that leave `body` as values.
pub fn raised_in(
    p: &Closed,
    group: &dyn Fn(&MethodKey) -> MethodKey,
    frozen: &dyn Fn(&Expr) -> bool,
    known: &Failures,
    body: &[Stmt],
) -> BTreeSet<String> {
    let (mut calls, mut raises) = (Vec::new(), Vec::new());
    let mut v = Visit {
        p,
        group,
        frozen,
        method: MethodKey::default(),
        around: Vec::new(),
        calls: &mut calls,
        raises: &mut raises,
    };
    v.stmts(body);
    let mut out: BTreeSet<String> =
        raises.into_iter().filter(|(_, c, around)| !caught(p, c, around)).map(|(_, c, _)| c).collect();
    for (_, to, around) in calls {
        out.extend(known.thrown.get(&to).into_iter().flatten().filter(|c| !caught(p, c, &around)).cloned());
    }
    out
}

/// The failures of the machine that can happen while `body` runs.
pub fn implicit_in(
    p: &Closed,
    group: &dyn Fn(&MethodKey) -> MethodKey,
    known: &Failures,
    body: &[Stmt],
) -> BTreeSet<&'static str> {
    let (mut calls, mut raises) = (Vec::new(), Vec::new());
    let mut v = Visit {
        p,
        group,
        frozen: &|_| false,
        method: MethodKey::default(),
        around: Vec::new(),
        calls: &mut calls,
        raises: &mut raises,
    };
    v.stmts(body);
    let mut out = BTreeSet::new();
    walk(body, &mut |e| out.extend(panics(e)), &mut |_| {});
    for (_, to, _) in &calls {
        out.extend(known.implicit.get(to).into_iter().flatten().copied());
    }
    out
}

/// Whether one of the catches takes every failure of the class.
fn caught(p: &Closed, class: &str, around: &BTreeSet<String>) -> bool {
    around.iter().any(|k| k != ANY && p.extends(class, k))
}

/// Whether one of the catches can take a failure of the class.
pub fn observes(p: &Closed, class: &str, around: &BTreeSet<String>) -> bool {
    around.iter().any(|k| k == ANY || p.extends(class, k) || p.extends(k, class))
}

struct Visit<'a> {
    p: &'a Closed,
    group: &'a dyn Fn(&MethodKey) -> MethodKey,
    frozen: &'a dyn Fn(&Expr) -> bool,
    method: MethodKey,
    around: Vec<String>,
    calls: &'a mut Vec<(MethodKey, MethodKey, BTreeSet<String>)>,
    raises: &'a mut Vec<(MethodKey, String, BTreeSet<String>)>,
}

impl Visit<'_> {
    fn raise(&mut self, class: &str) {
        self.raises.push((self.method.clone(), class.to_string(), self.around.iter().cloned().collect()));
    }

    fn call(&mut self, to: MethodKey) {
        let to = (self.group)(&to);
        self.calls.push((self.method.clone(), to, self.around.iter().cloned().collect()));
    }

    fn stmts(&mut self, body: &[Stmt]) {
        for s in body {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Try { resources, body, catches, last } => {
                let outer = self.around.len();
                if !last.is_empty() {
                    self.around.push(ANY.to_string());
                }
                let middle = self.around.len();
                self.around.extend(catches.iter().flat_map(|c| c.classes.iter().cloned()));
                for r in resources {
                    self.expr(&r.init);
                    self.expr(&r.close);
                }
                if !resources.is_empty() {
                    self.around.push(ANY.to_string());
                }
                self.stmts(body);
                self.around.truncate(middle);
                for c in catches {
                    self.stmts(&c.body);
                }
                self.around.truncate(outer);
                self.stmts(last);
            }
            StmtKind::Throw(e) => {
                self.expr(e);
                if let Type::Class(c, _) = &e.ty {
                    self.raise(&c.clone());
                }
            }
            _ => {
                let mut exprs = Vec::new();
                let mut stmts = Vec::new();
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e));
                stmts.into_iter().for_each(|s| self.stmt(s));
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        let mut exprs = Vec::new();
        let mut stmts = Vec::new();
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(e));
        stmts.into_iter().for_each(|s| self.stmt(s));
        match &e.kind {
            ExprKind::Call { class, method, direct, .. } => {
                if *direct {
                    self.call((class.clone(), method.clone()));
                } else {
                    for (_, owner) in self.p.targets(class, method) {
                        self.call((owner, method.clone()));
                    }
                }
            }
            ExprKind::New { ctor, .. } if ctor != "library" => {
                if let Type::Class(c, _) = &e.ty {
                    self.call((c.clone(), ctor.clone()));
                }
            }
            ExprKind::Op(name, _) => {
                let failure = if (self.frozen)(e) { Some("Unsupported") } else { raised_by(name) };
                // A program can say of one operation what it raises.
                if let Some(f) = failure
                    && let Some(class) = self.p.failures.get(name).or_else(|| self.p.failures.get(f)).cloned()
                {
                    self.raise(&class);
                }
                if name == "opt.or_else_throw" {
                    self.raise(&self.p.failures["Null"].clone());
                }
            }
            ExprKind::Cast(inner) => {
                if let (Type::Class(to, _), from) = (&e.ty, &inner.ty) {
                    let safe = matches!(from, Type::Class(c, _) if self.p.extends(c, to))
                        || matches!(from, Type::Null);
                    if !safe && let Some(class) = self.p.failures.get("Cast").cloned() {
                        self.raise(&class);
                    }
                }
            }
            _ => {}
        }
    }
}
