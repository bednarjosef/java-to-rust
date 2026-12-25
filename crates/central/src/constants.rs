//! What a program has written out once and never changes is known when it is compiled, so that nothing
//! has to be made of it when the program starts.
//!
//! - `filled`: a block of code that only puts such values into a table is part of the table's value.
//! - Sets that are only asked whether they have something are lists: `const KEYWORDS: [&str; 4]`, and
//!   `KEYWORDS.contains(&word)`. Looking through a few values is quicker than hashing one. The same goes
//!   for a parameter that gets nothing but such sets.
//! - `lookups`: a map that is only looked into is a function: `match name { "small" => Some(1), .. }`.

mod filled;
mod lookups;

use crate::ir::{Expr, ExprKind, MethodKind, StmtKind, Type, rewrite, rewrite_stmts, walk, walk_expr};
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};

/// How many values such a list has at most.
const FEW: usize = 100;

type Name = (String, String);

pub fn improve(p: &mut Closed) {
    let known = Known::of(p);
    filled::improve(p, &known);
    sets(p, &known);
    lookups::improve(p, &known);
}

/// The statics that are a number, a text or the like, written out.
struct Known(HashSet<Name>);

impl Known {
    fn of(p: &Closed) -> Known {
        let mut known = Known(HashSet::new());
        // One can be named after another that comes later.
        loop {
            let before = known.0.len();
            for s in p.statics.iter().filter(|s| s.is_final) {
                if s.init.as_ref().is_some_and(|e| known.has(e)) {
                    known.0.insert((s.class.clone(), s.name.clone()));
                }
            }
            if known.0.len() == before {
                return known;
            }
        }
    }

    /// Whether the expression is a number, a text or the like, written out.
    fn has(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Enum { .. } => true,
            ExprKind::Unary { e, .. } | ExprKind::Cast(e) => self.has(e),
            ExprKind::Static { class, name } => self.0.contains(&(class.clone(), name.clone())),
            _ => false,
        }
    }
}

/// Whether a list answers the same as a set.
fn asks(op: &str) -> bool {
    matches!(op, "has" | "len" | "is_empty")
}

/// The values that such an operation is given: side by side, or in an array.
fn listed(args: &[Expr]) -> &[Expr] {
    match args {
        [Expr { kind: ExprKind::Items(items), .. }] => items,
        _ => args,
    }
}

/// The values of a set that is written out.
fn values(e: &Expr) -> Option<&[Expr]> {
    let ExprKind::Op(op, args) = &e.kind else { return None };
    match (op.as_str(), &args[..]) {
        ("set.of" | "set.with" | "set.enum_of" | "set.new_hash" | "set.new_linked", _) => Some(listed(args)),
        ("set.copy_hash" | "set.copy_linked" | "set.frozen_copy" | "set.view", [from]) => match &from.kind {
            ExprKind::Op(op, args) if matches!(op.as_str(), "array.to_list" | "list.of") => {
                Some(listed(args))
            }
            _ => values(from),
        },
        _ => None,
    }
}

/// Where a set is held.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Static(Name),
    Param(MethodKey, String),
}

/// Sets that nothing changes, by where they are held, and which of the places get the same ones.
struct Sets<'a> {
    p: &'a Closed,
    /// Each place's index in the lists below.
    at: HashMap<Place, usize>,
    /// Another place of the same group, or the place itself.
    up: Vec<usize>,
    /// Whether something is done with what the place holds that a list does not do.
    bad: Vec<bool>,
}

impl Sets<'_> {
    fn root(&self, mut i: usize) -> usize {
        while self.up[i] != i {
            i = self.up[i];
        }
        i
    }

    /// The place that `e` names, in the code of `method`.
    fn place(&self, method: Option<&MethodKey>, e: &Expr) -> Option<usize> {
        let place = match &e.kind {
            ExprKind::Static { class, name } => Place::Static((class.clone(), name.clone())),
            ExprKind::Local(name) => Place::Param(method?.clone(), name.clone()),
            _ => return None,
        };
        self.at.get(&place).copied()
    }

    fn see(&mut self, method: Option<&MethodKey>, e: &Expr, met: &mut [usize], good: &mut [usize]) {
        if let Some(i) = self.place(method, e) {
            met[i] += 1;
        }
        match &e.kind {
            ExprKind::Op(op, args) if asks(op) => {
                if let Some(i) = self.place(method, &args[0]) {
                    good[i] += 1;
                }
            }
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                let into = targets(self.p, e);
                for (n, arg) in args.iter().enumerate() {
                    let from = self.place(method, arg);
                    for key in &into {
                        let to = self.p.methods.get(key).and_then(|m| m.params.get(n));
                        let to = to.and_then(|q| self.at.get(&Place::Param(key.clone(), q.name.clone())));
                        match (from, to.copied()) {
                            (Some(a), Some(b)) => {
                                let (a, b) = (self.root(a), self.root(b));
                                self.up[a] = b;
                            }
                            (Some(i), None) | (None, Some(i)) => self.bad[i] = true,
                            (None, None) => {}
                        }
                    }
                    if let Some(i) = from
                        && !into.is_empty()
                    {
                        good[i] += 1;
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether no other class has a method in this one's place, and nothing but the program calls it.
fn alone(p: &Closed, key: &MethodKey, kind: MethodKind) -> bool {
    match kind {
        MethodKind::Static | MethodKind::Ctor => true,
        MethodKind::Instance => {
            let kin = |c: &str| c != key.0 && (p.extends(c, &key.0) || p.extends(&key.0, c));
            !p.methods.keys().chain(&p.declared).any(|(c, m)| *m == key.1 && kin(c))
        }
    }
}

fn sets(p: &mut Closed, known: &Known) {
    let mut places: Vec<Place> = Vec::new();
    for s in p.statics.iter().filter(|s| s.is_final && matches!(s.ty, Type::Set(_))) {
        if let Some(items) = s.init.as_ref().and_then(values)
            && items.len() <= FEW
            && items.iter().all(|i| known.has(i))
        {
            places.push(Place::Static((s.class.clone(), s.name.clone())));
        }
    }
    if places.is_empty() {
        return;
    }
    for (key, m) in &p.methods {
        for q in &m.params {
            if matches!(q.ty, Type::Set(_)) && m.body.is_some() && alone(p, key, m.kind) {
                places.push(Place::Param(key.clone(), q.name.clone()));
            }
        }
    }
    // What is never in there is known where it is asked for, so that nothing has to hold such a set.
    let none: HashSet<Place> = p
        .statics
        .iter()
        .filter(|s| s.init.as_ref().and_then(values).is_some_and(<[Expr]>::is_empty))
        .map(|s| Place::Static((s.class.clone(), s.name.clone())))
        .collect();
    let n = places.len();
    let mut sets = Sets {
        p,
        at: places.iter().cloned().enumerate().map(|(i, place)| (place, i)).collect(),
        up: (0..n).collect(),
        bad: vec![false; n],
    };
    let (mut met, mut good) = (vec![0; n], vec![0; n]);
    for (key, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        let mut over = Vec::new();
        walk(body, &mut |e| sets.see(Some(key), e, &mut met, &mut good), &mut |s| {
            if let StmtKind::Each { over: e, .. } = &s.kind {
                over.push(e);
            }
        });
        for e in over {
            let Some(i) = sets.place(Some(key), e) else { continue };
            good[i] += 1;
            sets.bad[i] |= none.contains(&places[i]);
        }
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(init, &mut |e| sets.see(None, e, &mut met, &mut good), &mut |_| {});
    }
    for i in 0..n {
        if sets.bad[i] || met[i] != good[i] {
            let root = sets.root(i);
            sets.bad[root] = true;
        }
    }
    // A parameter that no such set gets to stays what it is.
    let fixed: HashSet<usize> = (0..n)
        .filter(|i| matches!(places[*i], Place::Static(_)))
        .map(|i| sets.root(i))
        .filter(|root| !sets.bad[*root])
        .collect();
    let lists: HashSet<Place> =
        (0..n).filter(|i| fixed.contains(&sets.root(*i))).map(|i| places[i].clone()).collect();
    to_lists(p, &lists, &none);
}

/// Makes lists of the sets in these places.
fn to_lists(p: &mut Closed, lists: &HashSet<Place>, none: &HashSet<Place>) {
    let change = |method: Option<&MethodKey>, e: &mut Expr| {
        let place = match &e.kind {
            ExprKind::Static { class, name } => Place::Static((class.clone(), name.clone())),
            ExprKind::Local(name) if method.is_some() => Place::Param(method.unwrap().clone(), name.clone()),
            ExprKind::Op(op, args) if asks(op) && is_empty(&args[0]) && args[1..].iter().all(quiet) => {
                e.kind = match op.as_str() {
                    "len" => ExprKind::Int(0),
                    op => ExprKind::Bool(op == "is_empty"),
                };
                return;
            }
            _ => return,
        };
        if lists.contains(&place) {
            to_list(&mut e.ty);
            if none.contains(&place) {
                e.kind = ExprKind::Op("list.of".into(), Vec::new());
            }
        }
    };
    for (key, m) in &mut p.methods {
        for q in &mut m.params {
            if matches!(q.ty, Type::Set(_)) && lists.contains(&Place::Param(key.clone(), q.name.clone())) {
                to_list(&mut q.ty);
            }
        }
        if let Some(body) = &mut m.body {
            rewrite_stmts(body, &mut |e| change(Some(key), e));
        }
    }
    p.statics.retain(|s| {
        let place = Place::Static((s.class.clone(), s.name.clone()));
        !lists.contains(&place) || !none.contains(&place)
    });
    for s in &mut p.statics {
        let Some(init) = &mut s.init else { continue };
        rewrite(init, &mut |e| change(None, e));
        if lists.contains(&Place::Static((s.class.clone(), s.name.clone()))) {
            to_list(&mut s.ty);
            to_list(&mut init.ty);
            let items = values(init).unwrap_or_default().to_vec();
            init.kind = ExprKind::Op("list.of".into(), items);
        }
    }
}

fn is_empty(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(op, args) if op == "list.of" && args.is_empty())
}

/// Whether nobody can tell that the expression is not evaluated.
fn quiet(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_)
        | ExprKind::This
        | ExprKind::Static { .. }
        | ExprKind::Int(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Field { obj: e, .. } | ExprKind::Cast(e) => quiet(e),
        _ => false,
    }
}

fn to_list(ty: &mut Type) {
    if let Type::Set(elem) = ty {
        *ty = Type::List(std::mem::replace(elem, Box::new(Type::Void)));
    }
}
