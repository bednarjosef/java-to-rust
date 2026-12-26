//! Methods that always give something: each of their returns has a new object, a text that they put
//! together, or what another one of them gives.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use hashbrown::{HashMap, HashSet};

pub struct Gives<'a> {
    p: &'a Closed,
    /// The values that are known to be there where they are used.
    known: &'a HashSet<ExprId>,
    methods: HashSet<&'a MethodKey>,
}

/// What a method gives, and the first values of its variables that never get another one.
struct Returns<'a> {
    values: Vec<&'a Expr>,
    locals: HashMap<&'a str, &'a Expr>,
}

impl<'a> Gives<'a> {
    pub fn find(p: &'a Closed, known: &'a HashSet<ExprId>) -> Gives<'a> {
        let mut returns: HashMap<&MethodKey, Returns> = HashMap::new();
        for (k, m) in p.methods.iter().filter(|(_, m)| !m.ret.is_prim() && m.ret != Type::Void) {
            let Some(body) = m.body.as_deref() else { continue };
            let mut of = Returns { values: Vec::new(), locals: HashMap::new() };
            // What the functions in it give is something else.
            let mut inner: HashSet<*const Expr> = HashSet::new();
            let mut functions = |e: &Expr| {
                if let ExprKind::Lambda { body, .. } = &e.kind {
                    walk(body, &mut |_| {}, &mut |s| {
                        inner.extend(returned(s).map(std::ptr::from_ref));
                    });
                }
            };
            walk(body, &mut functions, &mut |_| {});
            walk(body, &mut |_| {}, &mut |s| {
                of.values.extend(returned(s).filter(|e| !inner.contains(&std::ptr::from_ref(*e))));
            });
            let named: HashSet<&str> = of.values.iter().filter_map(|e| local(e)).collect();
            if !named.is_empty() {
                walk(body, &mut |_| {}, &mut |s| {
                    if let StmtKind::Let { name, init: Some(e), .. } = &s.kind
                        && named.contains(name.as_str())
                        && !assigns(body, name)
                    {
                        of.locals.insert(name, e);
                    }
                });
            }
            returns.insert(k, of);
        }
        let mut out = Gives { p, known, methods: returns.keys().copied().collect() };
        loop {
            let fails = |k: &&&MethodKey| {
                let of = &returns[**k];
                !of.values.iter().all(|e| {
                    let e = local(e).and_then(|n| of.locals.get(n)).unwrap_or(e);
                    out.something(e)
                })
            };
            let less: Vec<&MethodKey> = out.methods.iter().filter(fails).copied().collect();
            if less.is_empty() {
                return out;
            }
            less.iter().for_each(|k| _ = out.methods.remove(*k));
        }
    }

    /// How many methods there are of that kind.
    pub fn count(&self) -> usize {
        self.methods.len()
    }

    /// Whether the value is one that is there.
    pub fn something(&self, e: &Expr) -> bool {
        match &e.kind {
            _ if self.known.contains(&e.id) => true,
            ExprKind::New { .. }
            | ExprKind::Str(_)
            | ExprKind::Concat(_)
            | ExprKind::NewArray(_)
            | ExprKind::Items(_)
            | ExprKind::Enum { .. }
            | ExprKind::Lambda { .. } => true,
            ExprKind::Op(name, _) => makes(name),
            ExprKind::Cast(of) => self.something(of),
            ExprKind::Cond { t, e, .. } => self.something(t) && self.something(e),
            ExprKind::Call { .. } => {
                let to = super::targets(self.p, e);
                !to.is_empty() && to.iter().all(|k| self.methods.contains(k))
            }
            _ => false,
        }
    }
}

/// Whether the operation makes a new container, builder or text, whatever it is given.
fn makes(op: &str) -> bool {
    let (of, does) = op.split_once('.').unwrap_or((op, ""));
    match of {
        "text" => does.is_empty(),
        "sb" => matches!(does, "new" | "from" | "text"),
        "str" => {
            let word = does.split('_').next().unwrap_or(does);
            matches!(
                word,
                "bytes"
                    | "chars"
                    | "concat"
                    | "format"
                    | "from"
                    | "join"
                    | "lines"
                    | "lower"
                    | "repeat"
                    | "replace"
                    | "split"
                    | "strip"
                    | "sub"
                    | "trim"
                    | "units"
                    | "upper"
                    | "words"
            )
        }
        "stream" => matches!(does, "to_array" | "to_frozen_list"),
        "list" | "deque" | "set" | "map" | "array" => {
            does.starts_with("new")
                || does.starts_with("copy")
                || matches!(does, "of" | "copies" | "sized" | "empty" | "clone" | "frozen_copy")
        }
        "rand" => matches!(does, "new" | "seeded"),
        _ => false,
    }
}

fn returned(s: &Stmt) -> Option<&Expr> {
    if let StmtKind::Return(Some(e)) = &s.kind { Some(e) } else { None }
}

fn local(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        _ => None,
    }
}
