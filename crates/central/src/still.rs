//! Whether a way to an object, such as `bank.accounts[2]`, leads to the same object for as long as
//! some statements run.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches;
use std::collections::{HashMap, HashSet};

/// What running a piece of the program does to lists and to the fields that lead to them.
#[derive(Default, Clone, PartialEq)]
struct Deeds {
    /// The kinds of containers whose elements it moves or replaces.
    moved: HashSet<u32>,
    /// Those that it only adds elements to, behind the others.
    grown: HashSet<u32>,
    /// It does either to some that are not known.
    any: bool,
    /// The fields and statics that it gives another value.
    given: HashSet<(String, String)>,
}

impl Deeds {
    fn join(&mut self, other: &Deeds) {
        self.moved.extend(&other.moved);
        self.grown.extend(&other.grown);
        self.any |= other.any;
        self.given.extend(other.given.iter().cloned());
    }
}

/// What a piece of the program does itself, and what it calls.
#[derive(Default)]
struct Found {
    deeds: Deeds,
    calls: HashSet<MethodKey>,
    /// It runs function values, which can be any of the program's.
    unknown: bool,
}

/// What each method does, and what the functions kept in values do.
pub struct AllDeeds {
    methods: HashMap<MethodKey, Deeds>,
    functions: Deeds,
}

impl AllDeeds {
    pub fn find(p: &Closed, f: &Facts) -> AllDeeds {
        let found: HashMap<&MethodKey, Found> =
            p.methods.iter().map(|(k, m)| (k, look(p, f, m.body.as_deref().unwrap_or_default()))).collect();
        let mut functions = Vec::new();
        for m in p.methods.values() {
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        functions.push(look(p, f, body));
                    }
                },
                &mut |_| {},
            );
        }
        let mut out = AllDeeds {
            methods: found.iter().map(|(k, x)| ((*k).clone(), x.deeds.clone())).collect(),
            functions: Deeds::default(),
        };
        loop {
            let mut changed = false;
            for (k, x) in &found {
                let mine = out.of(x);
                if mine != out.methods[*k] {
                    changed = true;
                    out.methods.insert((*k).clone(), mine);
                }
            }
            let mut all = out.functions.clone();
            functions.iter().for_each(|x| all.join(&out.of(x)));
            if all != out.functions {
                changed = true;
                out.functions = all;
            }
            if !changed {
                return out;
            }
        }
    }

    /// Whether running the statements leaves the place, and what is in it, where it is. The
    /// elements of a list have to keep their positions, but more of them can come behind.
    pub fn still(&self, p: &Closed, f: &Facts, body: &[Stmt], place: &Expr) -> bool {
        let deeds = self.of(&look(p, f, body));
        let mut at = place;
        while let ExprKind::Field { obj, class, name } = &at.kind {
            if deeds.given.contains(&(class.clone(), name.clone())) {
                return false;
            }
            at = obj;
        }
        let kept = match &at.kind {
            ExprKind::Local(n) => !assigns(body, n),
            ExprKind::Static { class, name } => !deeds.given.contains(&(class.clone(), name.clone())),
            _ => true,
        };
        kept && (!holds_elements(&place.ty) || !deeds.any && !deeds.moved.contains(&f.root(f.of(place).node)))
    }

    /// Whether running the statements can add elements to a list of this kind.
    pub fn grows(&self, p: &Closed, f: &Facts, body: &[Stmt], list: &Expr) -> bool {
        let deeds = self.of(&look(p, f, body));
        deeds.any || f.exprs[list.id as usize].is_none_or(|t| deeds.grown.contains(&f.root(t.node)))
    }

    /// Whether running the statements can move or replace elements of a container of the kind.
    pub fn moves(&self, p: &Closed, f: &Facts, body: &[Stmt], node: u32) -> bool {
        let deeds = self.of(&look(p, f, body));
        deeds.any || deeds.moved.contains(&node)
    }

    /// Whether running the statements can give the field or static another value.
    pub fn gives(&self, p: &Closed, f: &Facts, body: &[Stmt], field: &(String, String)) -> bool {
        self.of(&look(p, f, body)).given.contains(field)
    }

    fn of(&self, x: &Found) -> Deeds {
        let mut all = x.deeds.clone();
        x.calls.iter().filter_map(|k| self.methods.get(k)).for_each(|d| all.join(d));
        if x.unknown {
            all.join(&self.functions);
        }
        all
    }
}

fn look(p: &Closed, f: &Facts, body: &[Stmt]) -> Found {
    let mut out = Found { calls: touches::calls(p, body), ..Found::default() };
    let root = |e: &Expr| f.exprs[e.id as usize].map(|t| f.root(t.node));
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                    out.deeds.given.insert((class.clone(), name.clone()));
                }
                ExprKind::Index { array, .. } => match root(array) {
                    Some(node) => {
                        out.deeds.moved.insert(node);
                    }
                    None => out.deeds.any = true,
                },
                _ => {}
            },
            ExprKind::Op(name, args) => {
                out.unknown |= name == "call"
                    || args.iter().any(|a| matches!(f.shape(f.of(a)), Shape::Fn | Shape::Unknown));
                let prints = name.starts_with("out.") || name.starts_with("err.");
                if matches!(name.as_str(), "list.push" | "array.push") {
                    match root(&args[0]) {
                        Some(node) => {
                            out.deeds.grown.insert(node);
                        }
                        None => out.deeds.any = true,
                    }
                } else if !touches::reads(name) && !prints && name != "list.view" {
                    out.deeds.any |= name.starts_with("iter.");
                    out.deeds.moved.extend(args.iter().filter(|a| holds_elements(&a.ty)).filter_map(root));
                }
            }
            _ => {}
        },
        &mut |_| {},
    );
    out
}

fn holds_elements(t: &Type) -> bool {
    matches!(t, Type::Array(_) | Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..))
}

/// Whether the expression only names a place, step by step.
pub fn path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } => true,
        ExprKind::Field { obj, .. } => path(obj),
        _ => false,
    }
}

/// The local that a place is reached from.
pub fn root_local(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::Field { obj, .. } => root_local(obj),
        _ => None,
    }
}

/// Whether the statements name the local.
pub fn mentions(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(body, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
    found
}

/// The statements up to the last that names the local.
pub fn used<'a>(body: &'a [Stmt], name: &str) -> &'a [Stmt] {
    let end = body.iter().rposition(|s| mentions(std::slice::from_ref(s), name)).map_or(0, |i| i + 1);
    &body[..end]
}
