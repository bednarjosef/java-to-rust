//! Constructors that give an object all of its fields before they do anything with it.
//!
//! ```text
//! Unit(World world, int x) {              fn new(world, x) {
//!     world.register(this);                   let unit = world.add(Unit { position: x });
//!     position = x;                           world.register(unit);
//! }                                       }
//! ```
//!
//! In Java the object is there from the first line on, with fields that are missing until the
//! constructor comes to them. Rust makes it with its fields. What a constructor does with the whole
//! object waits therefore until those fields are there whose values it cannot change, and that it
//! cannot ask for: otherwise each of them would be one that can be missing for good.

use crate::construct::{known_first, plan, returns};
use crate::ir::*;
use crate::specialize::{Closed, assigns, declared};
use crate::touches::Touches;
use hashbrown::HashSet;

pub fn improve(p: &mut Closed) {
    let touches = Touches::find(p);
    let tested = tested(p);
    let mut bodies = Vec::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let Some(body) = &m.body else { continue };
        let first = plan(body);
        let at = body.len() - first.rest.len();
        if first.rest.len() < 2 {
            continue;
        }
        let of = Order { p, touches: &touches, tested: &tested, fields: first.fields };
        if let Some(rest) = of.sorted(&body[at..]) {
            let body: Vec<Stmt> = body[..at].iter().cloned().chain(rest).collect();
            bodies.push((k.clone(), body));
        }
    }
    for (k, body) in bodies {
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
}

/// The fields that something asks whether they are there.
fn tested(p: &Closed) -> HashSet<(String, String)> {
    let mut out = HashSet::new();
    let mut look = |e: &Expr| {
        if let ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } = &e.kind {
            for (a, b) in [(l, r), (r, l)] {
                if let (ExprKind::Field { class, name, .. }, ExprKind::Null) = (&a.kind, &b.kind) {
                    out.insert((class.clone(), name.clone()));
                }
            }
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    out
}

struct Order<'a> {
    p: &'a Closed,
    touches: &'a Touches,
    tested: &'a HashSet<(String, String)>,
    /// The fields that have a value before all this.
    fields: Vec<String>,
}

/// `this.field = value`: the class and the name of the field, and the value.
fn gives(s: &Stmt) -> Option<(&str, &str, &Expr)> {
    let StmtKind::Expr(e) = &s.kind else { return None };
    let ExprKind::Assign { target, value } = &e.kind else { return None };
    let ExprKind::Field { obj, class, name } = &target.kind else { return None };
    matches!(obj.kind, ExprKind::This).then_some((class, name, value))
}

impl Order<'_> {
    /// The statements with those first that give fields their values, if any of them can go ahead.
    fn sorted(&self, rest: &[Stmt]) -> Option<Vec<Stmt>> {
        // A local goes ahead only for a field.
        let all = self.ahead(rest, &|_| true);
        let mut wanted: HashSet<&str> = HashSet::new();
        for i in all.iter().rev() {
            let value = match &rest[*i].kind {
                StmtKind::Let { name, init: Some(e), .. } if wanted.contains(name.as_str()) => e,
                _ => match gives(&rest[*i]) {
                    Some((_, _, value)) => value,
                    None => continue,
                },
            };
            walk_expr(
                value,
                &mut |e| {
                    if let ExprKind::Local(n) = &e.kind {
                        wanted.insert(n);
                    }
                },
                &mut |_| {},
            );
        }
        let first = self.ahead(rest, &|name| wanted.contains(name));
        if first.iter().enumerate().all(|(i, at)| i == *at) {
            return None;
        }
        let ahead: HashSet<usize> = first.iter().copied().collect();
        let later = (0..rest.len()).filter(|i| !ahead.contains(i));
        Some(first.iter().copied().chain(later).map(|i| rest[i].clone()).collect())
    }

    /// The statements that can go ahead of all others, by where they are.
    fn ahead(&self, rest: &[Stmt], wanted: &dyn Fn(&str) -> bool) -> Vec<usize> {
        let mut fields = self.fields.clone();
        let mut out = Vec::new();
        // What stays behind, without the functions in it, which run later if at all.
        let mut behind: Vec<(&Stmt, Stmt)> = Vec::new();
        for (i, s) in rest.iter().enumerate() {
            if returns(s) {
                break;
            }
            let goes = match (&s.kind, gives(s)) {
                (_, Some((class, name, value))) => {
                    !fields.iter().any(|f| f == name)
                        && known_first(value, &fields)
                        && self.passes(&behind, value)
                        && self.unseen(&behind, &(class.to_string(), name.to_string()))
                }
                (StmtKind::Let { name, init: Some(value), .. }, _) => {
                    wanted(name)
                        && known_first(value, &fields)
                        && !assigns(rest, name)
                        && self.passes(&behind, value)
                }
                _ => false,
            };
            if goes {
                out.push(i);
                fields.extend(gives(s).map(|(_, name, _)| name.to_string()));
                continue;
            }
            let mut bare = s.clone();
            rewrite_stmt(&mut bare, &mut |e| {
                if let ExprKind::Lambda { body, .. } = &mut e.kind {
                    body.clear();
                }
            });
            behind.push((s, bare));
        }
        out
    }

    /// Whether the value can be worked out before the statements: neither can tell.
    fn passes(&self, behind: &[(&Stmt, Stmt)], value: &Expr) -> bool {
        let mut names: HashSet<&str> = HashSet::new();
        let mut assigned = false;
        walk_expr(
            value,
            &mut |e| match &e.kind {
                ExprKind::Local(n) => _ = names.insert(n),
                ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                    assigned |= matches!(target.kind, ExprKind::Local(_));
                }
                _ => {}
            },
            &mut |_| {},
        );
        let of = [Stmt { line: value.line, kind: StmtKind::Expr(value.clone()) }];
        !assigned
            && behind.iter().all(|(s, bare)| {
                let s = std::slice::from_ref(*s);
                !declared(s).iter().any(|n| names.contains(n.as_str()))
                    && !names.iter().any(|n| assigns(s, n))
                    && !self.touches.meet(self.p, std::slice::from_ref(bare), &of)
            })
    }

    /// Whether the statements cannot find the field missing.
    fn unseen(&self, behind: &[(&Stmt, Stmt)], field: &(String, String)) -> bool {
        behind.iter().all(|(s, bare)| {
            !self.touches.touched(self.p, std::slice::from_ref(bare), field)
                && (!self.tested.contains(field)
                    || !self.touches.touched(self.p, std::slice::from_ref(*s), field))
        })
    }
}
