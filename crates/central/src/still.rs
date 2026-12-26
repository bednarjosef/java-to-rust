//! Whether a way to an object, such as `bank.accounts[2]`, leads to the same object for as long as
//! some statements run.

use crate::infer::{Facts, Shape};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::spread::{Nodes, Places, spread};
use crate::touches;
use hashbrown::{HashMap, HashSet};

/// What running a piece of the program does to lists and to the fields that lead to them.
#[derive(Default, Clone)]
struct Deeds {
    /// The kinds of containers whose elements it moves or replaces.
    moved: Nodes,
    /// Those that it only adds elements to, behind the others.
    grown: Nodes,
    /// It does either to some that are not known.
    any: bool,
    /// The fields and statics that it gives another value.
    given: Places,
}

impl Deeds {
    /// Adds what the other does, and says whether that is anything new.
    fn join(&mut self, other: &Deeds) -> bool {
        let mut new = other.any && !self.any;
        self.any |= other.any;
        new |= self.moved.join(&other.moved);
        new |= self.grown.join(&other.grown);
        self.given.join(&other.given) || new
    }

    /// Whether the fields that the place goes by stay as they are, for the statements that do this.
    fn keep(&self, body: &[Stmt], place: &Expr) -> bool {
        let mut at = place;
        while let ExprKind::Field { obj, class, name } = &at.kind {
            if self.given.contains(&(class.clone(), name.clone())) {
                return false;
            }
            at = obj;
        }
        match &at.kind {
            ExprKind::Local(n) => !assigns(body, n),
            ExprKind::Static { class, name } => !self.given.contains(&(class.clone(), name.clone())),
            _ => true,
        }
    }
}

/// What a piece of the program does itself, and what it calls.
#[derive(Default)]
struct Found {
    deeds: Deeds,
    calls: HashSet<MethodKey>,
}

/// What each method does, and what the functions kept in values do.
pub struct AllDeeds(HashMap<MethodKey, Deeds>);

/// What stands for all functions that are kept in values.
fn functions() -> MethodKey {
    (String::new(), "functions".to_string())
}

impl AllDeeds {
    pub fn find(p: &Closed, f: &Facts) -> AllDeeds {
        let (mut does, mut calls) = (HashMap::new(), HashMap::new());
        let mut add = |k: MethodKey, found: Found| {
            does.insert(k.clone(), found.deeds);
            calls.insert(k, found.calls);
        };
        // What the functions kept in values do, together.
        let mut functions = Found::default();
        let parts = touches::for_subclasses(p);
        for (k, m) in &p.methods {
            let body = m.body.as_deref().unwrap_or_default();
            let mut found = look(p, f, body);
            // Nobody has seen the object before.
            if m.kind == MethodKind::Ctor && !parts.contains(k) {
                found.deeds.given = touches::given_to_others(body);
            }
            add(k.clone(), found);
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        let found = look(p, f, body);
                        functions.deeds.join(&found.deeds);
                        functions.calls.extend(found.calls);
                    }
                },
                &mut |_| {},
            );
        }
        add(self::functions(), functions);
        add(touches::unsaid(), Found { calls: p.unsaid().cloned().collect(), ..Found::default() });
        spread(&mut does, &calls, Deeds::join);
        AllDeeds(does)
    }

    /// Whether running the statements leaves the place, and what is in it, where it is. The
    /// elements of a list have to keep their positions, but more of them can come behind.
    pub fn still(&self, p: &Closed, f: &Facts, body: &[Stmt], place: &Expr) -> bool {
        let deeds = self.of(&look(p, f, body));
        let moves = || deeds.any || f.of_place(place).is_none_or(|t| deeds.moved.contains(&f.root(t.node)));
        deeds.keep(body, place) && !(holds_elements(&place.ty) && moves())
    }

    /// Whether the place leads to the same container after running the statements, whatever is in it.
    pub fn same(&self, p: &Closed, f: &Facts, body: &[Stmt], place: &Expr) -> bool {
        self.of(&look(p, f, body)).keep(body, place)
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

    /// Whether running the expression does no more than to make an object, if anything: it can run
    /// before or after another such one.
    pub fn only_makes(&self, p: &Closed, f: &Facts, e: &Expr) -> bool {
        let body = [Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }];
        let mut fine = true;
        walk(
            &body,
            &mut |e| match &e.kind {
                ExprKind::Assign { .. } | ExprKind::Update { .. } => fine = false,
                ExprKind::Op(name, _) => fine &= touches::reads(name),
                _ => {}
            },
            &mut |_| {},
        );
        let deeds = self.of(&look(p, f, &body));
        let own = |class: &String| matches!(&e.ty, Type::Class(c, _) if p.extends(c, class));
        fine && !deeds.any
            && deeds.moved.is_empty()
            && deeds.grown.is_empty()
            && !deeds.given.any(|(class, _)| !own(class))
    }

    fn of(&self, x: &Found) -> Deeds {
        let mut all = x.deeds.clone();
        x.calls.iter().filter_map(|k| self.0.get(k)).for_each(|d| _ = all.join(d));
        all
    }
}

fn look(p: &Closed, f: &Facts, body: &[Stmt]) -> Found {
    let mut out = Found { calls: touches::direct_calls(p, body), ..Found::default() };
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
                let any = |a: &Expr| matches!(f.shape(f.of(a)), Shape::Fn | Shape::Unknown);
                if name == "call" || args.iter().any(any) {
                    out.calls.insert(functions());
                }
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

pub fn holds_elements(t: &Type) -> bool {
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
