//! Names for the parts of an object that a method asks again and again. `this.zone.radius`,
//! `this.zone.width` and `this.zone.name`, where `this.zone` can be missing in other objects and
//! never changes, is `let zone = ..` once and then `zone.radius`.

use crate::generate::unwrapped;
use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// How often a part is asked for something before it gets a name.
const OFTEN: usize = 2;

/// A field, by its class and name.
type Field = (String, String);

/// A field of the object that a method runs on, or of the one that a local has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Part {
    of: Option<String>,
    field: Field,
}

/// The program with names for such parts, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let changing = changing(p);
    let settled = |class: &str| {
        let family = |c: &String| *c == class || p.extends(c, class) || p.extends(class, c);
        p.classes.contains_key(class) && !changing.iter().any(|(c, _)| family(c))
    };
    let fits = |field: &Field, ty: &Type| {
        matches!(ty, Type::Class(c, _) if settled(c) && p.classes[c].kind != ClassKind::Enum)
            && !changing.contains(field)
            && f.fields.get(field).is_some_and(|t| f.null(*t))
    };
    let mut out = p.clone();
    let mut found = false;
    for m in out.methods.values_mut() {
        let Some(mut body) = m.body.take() else { continue };
        let mut names = Names::of(&m.params, &body);
        names.here = m.kind != MethodKind::Ctor;
        while names.asked(&body, &fits).iter().any(|part| names.place(&mut body, part)) {
            found = true;
        }
        m.body = Some(body);
    }
    if !found {
        return None;
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

/// The fields that something writes once their object is made.
fn changing(p: &Closed) -> HashSet<Field> {
    let mut out = HashSet::new();
    for ((of, _), m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        walk(
            body,
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { obj, class, name } = &target.kind
                    && !(m.kind == MethodKind::Ctor && of == class && matches!(obj.kind, ExprKind::This))
                {
                    out.insert((class.clone(), name.clone()));
                }
            },
            &mut |_| {},
        );
    }
    out
}

/// The names in a method.
struct Names {
    taken: HashSet<String>,
    /// The locals that something writes, or that there are two of.
    changing: HashSet<String>,
    /// Whether the object that the method runs on is whole.
    here: bool,
}

impl Names {
    fn of(params: &[Param], body: &[Stmt]) -> Names {
        let mut taken: HashSet<String> = HashSet::new();
        let mut changing = HashSet::new();
        let mut add = |n: &String| {
            if !taken.insert(n.clone()) {
                changing.insert(n.clone());
            }
        };
        params.iter().for_each(|q| add(&q.name));
        let mut written = HashSet::new();
        let declared = std::cell::RefCell::new(add);
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    if let ExprKind::Local(n) = &target.kind {
                        written.insert(n.clone());
                    }
                }
                ExprKind::Lambda { params, .. } => {
                    params.iter().for_each(|q| (declared.borrow_mut())(&q.name));
                }
                ExprKind::Match { arms, .. } => {
                    for pat in arms.iter().flat_map(|a| &a.pats) {
                        bound(pat, &mut |n| (declared.borrow_mut())(n));
                    }
                }
                _ => {}
            },
            &mut |s| match &s.kind {
                StmtKind::Let { name, .. } | StmtKind::Each { name, .. } => (declared.borrow_mut())(name),
                StmtKind::Try { resources, catches, .. } => {
                    resources.iter().for_each(|r| (declared.borrow_mut())(&r.name));
                    catches.iter().for_each(|c| (declared.borrow_mut())(&c.name));
                }
                _ => {}
            },
        );
        changing.extend(written);
        Names { taken, changing, here: true }
    }

    /// The part that an expression reads, if it is one that stays what it is.
    fn part(&self, e: &Expr) -> Option<Part> {
        let ExprKind::Field { obj, class, name } = &unwrapped(e).kind else { return None };
        let of = match &unwrapped(obj).kind {
            ExprKind::This if self.here => None,
            ExprKind::Local(n) if !self.changing.contains(n) => Some(n.clone()),
            _ => return None,
        };
        Some(Part { of, field: (class.clone(), name.clone()) })
    }

    /// The part that has to be there for the expression: it is asked for something.
    fn needed(&self, e: &Expr) -> Option<(Part, Type)> {
        let of = match &e.kind {
            ExprKind::Field { obj, .. } => obj,
            ExprKind::Call { recv: Some(recv), .. } => recv,
            _ => return None,
        };
        Some((self.part(of)?, unwrapped(of).ty.clone()))
    }

    /// The parts that are asked often enough, those first that others are parts of.
    fn asked(&self, body: &[Stmt], fits: &dyn Fn(&Field, &Type) -> bool) -> Vec<Part> {
        let mut counts: Vec<(Part, usize)> = Vec::new();
        walk(
            body,
            &mut |e| {
                let Some((part, ty)) = self.needed(e) else { return };
                if let Some(known) = counts.iter_mut().find(|(q, _)| *q == part) {
                    known.1 += 1;
                } else if fits(&part.field, &ty) {
                    counts.push((part, 1));
                }
            },
            &mut |_| {},
        );
        counts.retain(|(_, n)| *n >= OFTEN);
        counts.into_iter().map(|(q, _)| q).collect()
    }

    /// Gives the part a name before the first statement of a list that asks it in any case.
    fn place(&mut self, list: &mut Vec<Stmt>, part: &Part) -> bool {
        for i in 0..list.len() {
            let sure = stmt_heads(&list[i]).iter().find_map(|e| self.surely(e, part));
            if let Some(read) = sure
                && self.times(&list[i..], part) >= OFTEN
            {
                let Some(name) = self.name(part) else { return false };
                for s in &mut list[i..] {
                    rewrite_stmt(s, &mut |e| {
                        if matches!(e.kind, ExprKind::Field { .. }) && self.part(e).as_ref() == Some(part) {
                            e.kind = ExprKind::Local(name.clone());
                        }
                    });
                }
                let init = Some(Expr { id: 0, ..read });
                let ty = init.as_ref().expect("it was read").ty.clone();
                let line = list[i].line;
                list.insert(i, Stmt { line, kind: StmtKind::Let { name, ty, init } });
                return true;
            }
            let mut placed = false;
            let mut within = |body: &mut Vec<Stmt>| placed = placed || self.place(body, part);
            own_bodies(&mut list[i], &mut within);
            inner_bodies(&mut list[i], &mut within);
            if placed {
                return true;
            }
        }
        false
    }

    fn times(&self, list: &[Stmt], part: &Part) -> usize {
        let mut times = 0;
        walk(
            list,
            &mut |e| times += usize::from(self.needed(e).is_some_and(|(q, _)| q == *part)),
            &mut |_| {},
        );
        times
    }

    /// The part as the expression reads it, where it asks it for something whatever else is the case.
    fn surely(&self, e: &Expr, part: &Part) -> Option<Expr> {
        let first: Vec<&Expr> = match &e.kind {
            ExprKind::Logic { l, .. } => vec![l],
            ExprKind::Cond { c, .. } => vec![c],
            ExprKind::Match { subject, .. } => vec![subject],
            _ => {
                let mut all = Vec::new();
                children(e, &mut |e| all.push(e), &mut |_| {});
                all
            }
        };
        if let Some(read) = first.into_iter().find_map(|e| self.surely(e, part)) {
            return Some(read);
        }
        let of = match &e.kind {
            ExprKind::Field { obj, .. } => obj,
            ExprKind::Call { recv: Some(recv), .. } => recv,
            _ => return None,
        };
        (self.part(of).as_ref() == Some(part)).then(|| unwrapped(of).clone())
    }

    /// `zone`, or `target_zone` for that of the target.
    fn name(&mut self, part: &Part) -> Option<String> {
        let own = part.field.1.clone();
        let long = part.of.as_ref().map(|of| {
            let mut letters = own.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            format!("{of}{first}{}", letters.as_str())
        });
        let name = [Some(own), long].into_iter().flatten().find(|n| !self.taken.contains(n))?;
        self.taken.insert(name.clone());
        Some(name)
    }
}

/// The names that a pattern gives.
fn bound(pat: &Pat, f: &mut dyn FnMut(&String)) {
    match pat {
        Pat::Type { bind, .. } => bind.iter().for_each(f),
        Pat::Record { subs, .. } => subs.iter().for_each(|s| bound(s, f)),
        _ => {}
    }
}

/// What a statement works out before it does anything else.
fn stmt_heads(s: &Stmt) -> Vec<&Expr> {
    match &s.kind {
        StmtKind::Let { init: Some(e), .. }
        | StmtKind::Expr(e)
        | StmtKind::Throw(e)
        | StmtKind::Yield(e)
        | StmtKind::Return(Some(e))
        | StmtKind::If { c: e, .. }
        | StmtKind::Loop { cond: Some(e), after: false, .. }
        | StmtKind::Each { over: e, .. } => vec![e],
        _ => Vec::new(),
    }
}
