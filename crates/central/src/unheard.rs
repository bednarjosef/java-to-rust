//! Lists that are only ever written. A step notes what it did, `calls.add("finish")`, in a list that it
//! was given or that its object keeps, and the list goes on to other methods that do the same; but the
//! program never looks at any of them. Then nothing has to be noted.
//!
//! All places that can have the same list are followed together, through what methods are given and give
//! back. The list may be put somewhere, emptied and filled; whatever else is done with it counts as a
//! look at it.

use crate::dissolve::{Wanted, copies, drop_stmts, made_empty, put_into, takes_fields, wanted, what_acts};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::there::targets;
use hashbrown::{HashMap, HashSet};

/// Where a list can be.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Place {
    Field(String, String),
    Static(String, String),
    Local(MethodKey, String),
    Returned(MethodKey),
}

/// What becomes of a list.
#[derive(Clone)]
enum Use {
    /// Nobody takes it.
    Nothing,
    /// It goes to these places.
    To(Vec<Place>),
    /// Something looks at it, or it goes where nobody can follow it.
    Read,
}

/// Takes away what is put into such lists. The lists themselves are then used for nothing.
pub fn unheard(p: &mut Closed) -> bool {
    let wanted = wanted(p);
    let mut flows = Flows::new(p, &wanted);
    flows.program();
    if flows.written.is_empty() {
        return false;
    }
    let read = flows.read();
    let gone: HashSet<Place> = flows.written.iter().filter(|q| !read.contains(*q)).cloned().collect();
    if gone.is_empty() {
        return false;
    }
    for (k, m) in &mut p.methods {
        drop_stmts(m.body.get_or_insert_default(), &|s| {
            let StmtKind::Expr(e) = &s.kind else { return None };
            let (on, what) = written(e, &wanted)?;
            gone.contains(&place(k, on)?).then(|| what.iter().find_map(|a| what_acts(a, &wanted)).cloned())
        });
    }
    true
}

/// Whether values of the type are lists or the like.
fn is_container(ty: &Type) -> bool {
    matches!(ty, Type::List(_) | Type::Deque(_) | Type::Set(_) | Type::Map(..))
}

fn place(k: &MethodKey, e: &Expr) -> Option<Place> {
    Some(match &e.kind {
        ExprKind::Local(n) => Place::Local(k.clone(), n.clone()),
        ExprKind::Field { class, name, .. } => Place::Field(class.clone(), name.clone()),
        ExprKind::Static { class, name } => Place::Static(class.clone(), name.clone()),
        _ => return None,
    })
}

/// The list that a statement only puts something into, and what that is, if both can go.
fn written<'e>(e: &'e Expr, wanted: &Wanted) -> Option<(&'e Expr, &'e [Expr])> {
    let (on, what) = put_into(e)?;
    let object = match &on.kind {
        ExprKind::Field { obj, .. } => what_acts(obj, wanted).is_none(),
        _ => true,
    };
    let acts = what.iter().filter(|a| what_acts(a, wanted).is_some()).count();
    (object && acts < 2 && is_container(&on.ty) && !wanted.contains(&on.id)).then_some((on, what))
}

/// Which way lists go through the program.
struct Flows<'a> {
    p: &'a Closed,
    wanted: &'a Wanted,
    method: MethodKey,
    /// How many functions within the method the code is in.
    functions: usize,
    /// The places that can have the same list.
    same: HashMap<Place, Vec<Place>>,
    read: HashSet<Place>,
    written: HashSet<Place>,
    /// The locals of each method that get their value where it can be seen.
    known: HashSet<Place>,
}

impl<'a> Flows<'a> {
    fn new(p: &'a Closed, wanted: &'a Wanted) -> Flows<'a> {
        Flows {
            p,
            wanted,
            method: p.entry.clone(),
            functions: 0,
            same: HashMap::new(),
            read: HashSet::new(),
            written: HashSet::new(),
            known: HashSet::new(),
        }
    }

    fn program(&mut self) {
        let p = self.p;
        for s in &p.statics {
            if let Some(e) = &s.init {
                self.value(e, &Use::To(vec![Place::Static(s.class.clone(), s.name.clone())]));
            }
        }
        for a in p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args) {
            self.value(a, &Use::Read);
        }
        for (k, m) in &p.methods {
            self.method = k.clone();
            self.stmts(m.body.as_deref().unwrap_or_default());
        }
        // What a record holds is also read where two of them are compared, or one becomes a text.
        for c in p.classes.values().filter(|c| c.kind != ClassKind::Class) {
            self.read.extend(c.fields.iter().map(|f| Place::Field(c.name.clone(), f.name.clone())));
        }
        // What a method is given by the library, or a loop by its list, others can have, too.
        let locals = self.same.keys().chain(&self.written).filter(|q| matches!(q, Place::Local(..)));
        let open: Vec<Place> = locals.filter(|q| !self.known.contains(*q)).cloned().collect();
        self.read.extend(open);
    }

    /// The places whose list something looks at.
    fn read(&self) -> HashSet<Place> {
        let mut out = self.read.clone();
        let mut work: Vec<Place> = out.iter().cloned().collect();
        while let Some(q) = work.pop() {
            for to in self.same.get(&q).into_iter().flatten() {
                if out.insert(to.clone()) {
                    work.push(to.clone());
                }
            }
        }
        out
    }

    fn goes(&mut self, from: Place, used: &Use) {
        match used {
            Use::Nothing => {}
            Use::Read => _ = self.read.insert(from),
            Use::To(places) => {
                for to in places {
                    self.same.entry(from.clone()).or_default().push(to.clone());
                    self.same.entry(to.clone()).or_default().push(from.clone());
                }
            }
        }
    }

    fn arguments(&mut self, to: &[MethodKey], args: &'a [Expr]) {
        for (i, a) in args.iter().enumerate() {
            let param = |k: &MethodKey| {
                let q = self.p.methods.get(k)?.params.get(i)?;
                Some(Place::Local(k.clone(), q.name.clone()))
            };
            let places: Vec<Place> = to.iter().filter_map(param).collect();
            self.known.extend(places.iter().cloned());
            let followed = !places.is_empty() && places.len() == to.len();
            self.value(a, &if followed { Use::To(places) } else { Use::Read });
        }
    }

    /// The expression, whose value is used like that.
    fn value(&mut self, e: &'a Expr, used: &Use) {
        match &e.kind {
            ExprKind::Local(_) | ExprKind::Static { .. } | ExprKind::Field { .. } => {
                if is_container(&e.ty)
                    && let Some(q) = place(&self.method, e)
                {
                    self.goes(q, used);
                }
                children(e, &mut |x| self.value(x, &Use::Read), &mut |_| {});
            }
            ExprKind::Assign { target, value } if is_container(&target.ty) => {
                let to = place(&self.method, target);
                if to.is_none() || !matches!(target.kind, ExprKind::Local(_)) {
                    children(target, &mut |x| self.value(x, &Use::Read), &mut |_| {});
                }
                match (to, used) {
                    (Some(to), Use::Nothing) => self.value(value, &Use::To(vec![to])),
                    (Some(to), Use::To(places)) => {
                        let all = places.iter().cloned().chain([to]).collect();
                        self.value(value, &Use::To(all));
                    }
                    _ => {
                        self.value(target, &Use::Read);
                        self.value(value, &Use::Read);
                    }
                }
            }
            ExprKind::Cast(of) if is_container(&of.ty) => self.value(of, used),
            ExprKind::Cond { c, t, e } => {
                self.value(c, &Use::Read);
                self.value(t, used);
                self.value(e, used);
            }
            ExprKind::Call { recv, args, .. } => {
                recv.iter().for_each(|r| self.value(r, &Use::Read));
                let to = targets(self.p, e);
                self.arguments(&to, args);
                if is_container(&e.ty) {
                    to.into_iter().for_each(|k| self.goes(Place::Returned(k), used));
                }
            }
            ExprKind::New { ctor, args } => match &targets(self.p, e)[..] {
                [k] if takes_fields(ctor) && self.p.methods.contains_key(k) => {
                    for (q, a) in self.p.methods[k].params.iter().zip(args) {
                        self.known.insert(Place::Local(k.clone(), q.name.clone()));
                        let of = self.p.declaring(&k.0, &q.name).unwrap_or(&k.0).to_string();
                        self.value(a, &Use::To(vec![Place::Field(of, q.name.clone())]));
                    }
                }
                to => self.arguments(to, args),
            },
            ExprKind::Lambda { body, .. } => {
                self.functions += 1;
                self.stmts(body);
                self.functions -= 1;
            }
            ExprKind::Op(name, args) if made_empty(name) => {
                args.iter().for_each(|a| self.value(a, &Use::Read));
            }
            _ => {
                // What comes from elsewhere can be there twice, not be there at all, or take nothing.
                let own = matches!(&e.kind, ExprKind::Op(name, _) if copies(name) && !name.ends_with("frozen_copy"));
                if let (Use::To(places), false) = (used, own) {
                    self.read.extend(places.iter().cloned());
                }
                children(e, &mut |x| self.value(x, &Use::Read), &mut |_| {});
            }
        }
        if let ExprKind::Match { arms, .. } = &e.kind {
            arms.iter().for_each(|a| self.stmts(&a.body));
        }
    }

    fn stmts(&mut self, body: &'a [Stmt]) {
        body.iter().for_each(|s| self.stmt(s));
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let { name, init, ty } => {
                let here = Place::Local(self.method.clone(), name.clone());
                if is_container(ty) {
                    self.known.insert(here.clone());
                }
                init.iter().for_each(|e| self.value(e, &Use::To(vec![here.clone()])));
            }
            StmtKind::Expr(e) => match written(e, self.wanted) {
                Some((on, what)) if let Some(q) = place(&self.method, on) => {
                    self.written.insert(q);
                    children(on, &mut |x| self.value(x, &Use::Read), &mut |_| {});
                    what.iter().for_each(|a| self.value(a, &Use::Read));
                }
                _ => self.value(e, &Use::Nothing),
            },
            StmtKind::Return(Some(e)) => {
                let returned = Use::To(vec![Place::Returned(self.method.clone())]);
                self.value(e, if self.functions == 0 { &returned } else { &Use::Read });
            }
            StmtKind::Construct { on, ctor, args } => {
                let to: Vec<MethodKey> = match on {
                    Type::Class(c, _) => vec![(c.clone(), ctor.clone())],
                    _ => Vec::new(),
                };
                self.arguments(&to, args);
            }
            _ => {
                let mut inner: (Vec<&'a Expr>, Vec<&'a Stmt>) = Default::default();
                stmt_children(s, &mut |e| inner.0.push(e), &mut |s| inner.1.push(s));
                inner.0.into_iter().for_each(|e| self.value(e, &Use::Read));
                inner.1.into_iter().for_each(|s| self.stmt(s));
            }
        }
    }
}
