//! Sets that are written out and only asked whether they have something are lists, and so is a parameter
//! or a local that gets nothing but such sets, and what is under the keys of a map of such sets.

use super::{Known, Name, listed, values};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};

/// How many values such a list has at most.
const FEW: usize = 100;

/// Whether a list answers the same as a set.
fn asks(op: &str) -> bool {
    matches!(op, "has" | "len" | "is_empty")
}

/// Where a set is held.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Place {
    Static(Name),
    /// Under any key of this map.
    Under(Name),
    /// A parameter or a local of the method.
    Local(MethodKey, String),
}

impl Place {
    /// The place that `e` names, in the code of `method`.
    fn of(method: Option<&MethodKey>, e: &Expr) -> Option<Place> {
        Some(match &e.kind {
            ExprKind::Static { class, name } => Place::Static((class.clone(), name.clone())),
            ExprKind::Local(name) => Place::Local(method?.clone(), name.clone()),
            ExprKind::Op(op, args) if matches!(op.as_str(), "map.get" | "map.get_or") => {
                let ExprKind::Static { class, name } = &args[0].kind else { return None };
                Place::Under((class.clone(), name.clone()))
            }
            _ => return None,
        })
    }

    /// Whether what is there is written out.
    fn fixed(&self) -> bool {
        !matches!(self, Place::Local(..))
    }
}

/// Sets that nothing changes, by where they are held, and which of the places get the same ones.
struct Sets<'a> {
    p: &'a Closed,
    known: &'a Known,
    /// Each place's index in the lists below.
    at: HashMap<Place, usize>,
    /// Another place of the same group, or the place itself.
    up: Vec<usize>,
    /// Whether something is done with what the place holds that a list does not do.
    bad: Vec<bool>,
    /// How often each is named, and how often for what a list does, too.
    met: Vec<usize>,
    good: Vec<usize>,
}

impl Sets<'_> {
    fn root(&self, mut i: usize) -> usize {
        while self.up[i] != i {
            i = self.up[i];
        }
        i
    }

    fn place(&self, method: Option<&MethodKey>, e: &Expr) -> Option<usize> {
        self.at.get(&Place::of(method, e)?).copied()
    }

    /// One of the places gets what the other holds.
    fn same(&mut self, from: Option<usize>, to: Option<usize>) {
        match (from, to) {
            (Some(a), Some(b)) => {
                let (a, b) = (self.root(a), self.root(b));
                self.up[a] = b;
            }
            (Some(i), None) | (None, Some(i)) => self.bad[i] = true,
            (None, None) => {}
        }
        if let Some(i) = from {
            self.good[i] += 1;
        }
    }

    fn asked(&mut self, method: Option<&MethodKey>, e: &Expr) {
        if let Some(i) = self.place(method, e) {
            self.good[i] += 1;
        }
    }

    fn see(&mut self, method: Option<&MethodKey>, e: &Expr) {
        if let Some(i) = self.place(method, e) {
            self.met[i] += 1;
        }
        match &e.kind {
            ExprKind::Op(op, args) if asks(op) => self.asked(method, &args[0]),
            ExprKind::Op(op, args) if op == "map.get_or" => {
                if let Some(i) = self.place(method, e)
                    && !values(&args[2]).is_some_and(|items| items.iter().all(|i| self.known.has(i)))
                {
                    self.bad[i] = true;
                }
            }
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => match (&l.kind, &r.kind) {
                (_, ExprKind::Null) => self.asked(method, l),
                (ExprKind::Null, _) => self.asked(method, r),
                _ => {}
            },
            ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                let into = targets(self.p, e);
                for (n, arg) in args.iter().enumerate() {
                    let from = self.place(method, arg);
                    for (i, key) in into.iter().enumerate() {
                        let to = self.p.methods.get(key).and_then(|m| m.params.get(n));
                        let to = to.and_then(|q| self.at.get(&Place::Local(key.clone(), q.name.clone())));
                        self.same(from, to.copied());
                        // It is named once, however many methods it can get to.
                        if let Some(from) = from.filter(|_| i > 0) {
                            self.good[from] -= 1;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn statement(&mut self, key: &MethodKey, s: &Stmt, none: &HashSet<Place>) {
        match &s.kind {
            StmtKind::Each { over, .. } => {
                self.asked(Some(key), over);
                if let Some(place) = Place::of(Some(key), over).filter(|p| none.contains(p))
                    && let Some(i) = self.at.get(&place)
                {
                    self.bad[*i] = true;
                }
            }
            StmtKind::Let { name, init, .. } => {
                let to = self.at.get(&Place::Local(key.clone(), name.clone())).copied();
                let from = init.as_ref().and_then(|e| self.place(Some(key), e));
                self.same(from, to);
            }
            _ => {}
        }
    }
}

/// Whether no other class has a method in this one's place.
fn alone(p: &Closed, key: &MethodKey, kind: MethodKind) -> bool {
    match kind {
        MethodKind::Static | MethodKind::Ctor => true,
        MethodKind::Instance => {
            let kin = |c: &str| c != key.0 && (p.extends(c, &key.0) || p.extends(&key.0, c));
            !p.methods.keys().chain(&p.declared).any(|(c, m)| *m == key.1 && kin(c))
        }
    }
}

/// The places whose sets are written out: statics, and maps that are only looked into.
fn written(p: &Closed, known: &Known) -> Vec<Place> {
    let few =
        |e: &Expr| values(e).is_some_and(|items| items.len() <= FEW && items.iter().all(|i| known.has(i)));
    let mut places = Vec::new();
    for s in p.statics.iter().filter(|s| s.is_final) {
        let name = (s.class.clone(), s.name.clone());
        match (&s.ty, &s.init) {
            (Type::Set(_), Some(init)) if few(init) => places.push(Place::Static(name)),
            (Type::Map(_, of), Some(Expr { kind: ExprKind::Op(op, items), .. }))
                if op == "map.of"
                    && matches!(**of, Type::Set(_))
                    && listed(items).iter().skip(1).step_by(2).all(few)
                    && super::lookups::only_read(p, s, false) =>
            {
                places.push(Place::Under(name));
            }
            _ => {}
        }
    }
    places
}

pub fn improve(p: &mut Closed, known: &Known) {
    let mut places = written(p, known);
    if places.is_empty() {
        return;
    }
    for (key, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let alone = alone(p, key, m.kind);
        for q in m.params.iter().filter(|q| alone && matches!(q.ty, Type::Set(_))) {
            places.push(Place::Local(key.clone(), q.name.clone()));
        }
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Let { name, ty: Type::Set(_), init: Some(_) } = &s.kind {
                places.push(Place::Local(key.clone(), name.clone()));
            }
        });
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
        known,
        at: places.iter().cloned().enumerate().map(|(i, place)| (place, i)).collect(),
        up: (0..n).collect(),
        bad: vec![false; n],
        met: vec![0; n],
        good: vec![0; n],
    };
    for (key, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        let mut stmts = Vec::new();
        walk(body, &mut |e| sets.see(Some(key), e), &mut |s| stmts.push(s));
        stmts.into_iter().for_each(|s| sets.statement(key, s, &none));
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(init, &mut |e| sets.see(None, e), &mut |_| {});
    }
    for i in 0..n {
        if sets.bad[i] || sets.met[i] != sets.good[i] {
            let root = sets.root(i);
            sets.bad[root] = true;
        }
    }
    // A parameter that no such set gets to stays what it is.
    let fixed: HashSet<usize> =
        (0..n).filter(|i| places[*i].fixed()).map(|i| sets.root(i)).filter(|root| !sets.bad[*root]).collect();
    let lists: HashSet<Place> =
        (0..n).filter(|i| fixed.contains(&sets.root(*i))).map(|i| places[i].clone()).collect();
    to_lists(p, &lists, &none);
}

/// Makes lists of the sets in these places.
fn to_lists(p: &mut Closed, lists: &HashSet<Place>, none: &HashSet<Place>) {
    let is_list = |place: Place| lists.contains(&place);
    let change = |method: Option<&MethodKey>, e: &mut Expr| {
        if let ExprKind::Op(op, args) = &e.kind
            && asks(op)
            && is_empty(&args[0])
            && args[1..].iter().all(quiet)
        {
            e.kind = match op.as_str() {
                "len" => ExprKind::Int(0),
                op => ExprKind::Bool(op == "is_empty"),
            };
            return;
        }
        if let ExprKind::Static { class, name } = &e.kind
            && is_list(Place::Under((class.clone(), name.clone())))
        {
            values_to_lists(&mut e.ty);
            return;
        }
        let Some(place) = Place::of(method, e).filter(|p| lists.contains(p)) else { return };
        to_list(&mut e.ty);
        if none.contains(&place) {
            e.kind = ExprKind::Op("list.of".into(), Vec::new());
        }
        if let ExprKind::Op(_, args) = &mut e.kind
            && let Some(other) = args.get_mut(2)
        {
            as_list(other);
        }
    };
    for (key, m) in &mut p.methods {
        for q in &mut m.params {
            if is_list(Place::Local(key.clone(), q.name.clone())) {
                to_list(&mut q.ty);
            }
        }
        if let Some(body) = &mut m.body {
            rewrite_stmts(body, &mut |e| change(Some(key), e));
            each_let(body, &mut |name, ty| {
                if is_list(Place::Local(key.clone(), name.to_string())) {
                    to_list(ty);
                }
            });
        }
    }
    p.statics.retain(|s| {
        let place = Place::Static((s.class.clone(), s.name.clone()));
        !lists.contains(&place) || !none.contains(&place)
    });
    for s in &mut p.statics {
        let Some(init) = &mut s.init else { continue };
        rewrite(init, &mut |e| change(None, e));
        let name = (s.class.clone(), s.name.clone());
        if is_list(Place::Static(name.clone())) {
            to_list(&mut s.ty);
            as_list(init);
        } else if is_list(Place::Under(name))
            && let ExprKind::Op(_, items) = &mut init.kind
        {
            values_to_lists(&mut s.ty);
            values_to_lists(&mut init.ty);
            let items = match &mut items[..] {
                [Expr { kind: ExprKind::Items(items), .. }] => items,
                _ => items,
            };
            items.iter_mut().skip(1).step_by(2).for_each(as_list);
        }
    }
}

/// Calls `f` with each local that the code declares, and its type.
fn each_let(body: &mut [Stmt], f: &mut dyn FnMut(&str, &mut Type)) {
    for s in body {
        if let StmtKind::Let { name, ty, .. } = &mut s.kind {
            f(name, ty);
        }
        own_bodies(s, &mut |b| each_let(b, f));
        inner_bodies(s, &mut |b| each_let(b, f));
    }
}

/// The set as the list of its values.
fn as_list(e: &mut Expr) {
    let items = values(e).unwrap_or_default().to_vec();
    to_list(&mut e.ty);
    e.kind = ExprKind::Op("list.of".into(), items);
}

fn values_to_lists(ty: &mut Type) {
    if let Type::Map(_, value) = ty {
        to_list(value);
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
