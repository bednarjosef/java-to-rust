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
//!
//! A part that only keeps the object it belongs to, as `new Gauge(this)` does, is no reason to wait
//! either. The two know each other, so the object lives in a pool, and where it will be there is known
//! before it is made: `let this = world.cranes.len()`.

use crate::construct::{Part, known_first, plan, returns, uses_this};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns, declared};
use crate::touches::{Touches, for_subclasses};
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;

/// The operation that says the place of the object that a constructor is about to make.
pub const PLACE: &str = "self.place";

/// What ends that part of a constructor which is done before the object is there.
pub const MADE: &str = "self.made";

/// The local that has the place.
pub const THIS: &str = "this";

pub fn improve(p: &mut Closed) {
    let touches = Touches::find(p);
    let tested = tested(p);
    let parts = for_subclasses(p);
    let stores = RefCell::default();
    let mut bodies = Vec::new();
    for (k, m) in p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Ctor) {
        let Some(body) = &m.body else { continue };
        let first = plan(body);
        let at = body.len() - first.rest.len();
        if first.rest.is_empty() {
            continue;
        }
        let kind = p.classes[&k.0].kind;
        let kept = !parts.contains(k) && matches!(kind, ClassKind::Class | ClassKind::Record);
        let ways: &[(bool, bool)] =
            if kept { &[(true, false), (true, true), (false, false)] } else { &[(false, false)] };
        for (kept, alone) in ways.iter().copied() {
            let (class, fields, stores) = (&k.0, first.fields.clone(), &stores);
            let of = Order { p, touches: &touches, tested: &tested, class, fields, kept, alone, stores };
            let Some((rest, first, placed)) = of.sorted(&body[at..]) else { continue };
            let mut all: Vec<Stmt> = body[..at].iter().cloned().chain(rest).collect();
            if let Some(ty) = placed {
                if alone {
                    let made = Expr { id: 0, line: m.line, ty: Type::Void, kind: op(MADE) };
                    all.insert(at + first, Stmt { line: m.line, kind: StmtKind::Expr(made) });
                }
                all.insert(at, place(ty, m.line));
                if crowded(p, &touches, class, &all) {
                    continue;
                }
            }
            bodies.push((k.clone(), all));
            break;
        }
    }
    for (k, body) in bodies {
        p.methods.get_mut(&k).expect("a key").body = Some(body);
    }
}

/// The program with each object used only once it is there, as it was before.
pub fn undone(p: &mut Closed) {
    for m in p.methods.values_mut().filter(|m| m.kind == MethodKind::Ctor) {
        let Some(body) = &mut m.body else { continue };
        let is = |e: &Expr, op: &str| matches!(&e.kind, ExprKind::Op(name, _) if name == op);
        let is_place = |e: &Expr| is(e, PLACE);
        body.retain(|s| match &s.kind {
            StmtKind::Let { init: Some(e), .. } => !is_place(e),
            StmtKind::Expr(e) => !is(e, MADE),
            _ => true,
        });
        rewrite_stmts(body, &mut |e| {
            if is_place(e) || matches!(&e.kind, ExprKind::Local(n) if n == THIS) {
                e.kind = ExprKind::This;
            }
        });
    }
}

fn op(name: &str) -> ExprKind {
    ExprKind::Op(name.to_string(), Vec::new())
}

/// `let this = the place of the new object;`
fn place(ty: Type, line: u32) -> Stmt {
    let init = Expr { id: 0, line, ty: ty.clone(), kind: op(PLACE) };
    Stmt { line, kind: StmtKind::Let { name: THIS.to_string(), ty, init: Some(init) } }
}

/// Whether the constructor makes another object of a kind with its own before that one is there. It
/// would take the place.
pub fn crowded(p: &Closed, touches: &Touches, class: &str, body: &[Stmt]) -> bool {
    plan(body).parts.iter().any(|part| match part {
        Part::Field(_, e) => {
            makes_another(p, touches, class, &Stmt { line: e.line, kind: StmtKind::Expr((*e).clone()) })
        }
        Part::Code(s) => makes_another(p, touches, class, s),
    })
}

fn makes_another(p: &Closed, touches: &Touches, class: &str, s: &Stmt) -> bool {
    let above = p.all_supers(class);
    let related = |c: &str| p.all_supers(c).iter().any(|s| above.contains(s));
    touches.makes(p, std::slice::from_ref(s), &related)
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
    class: &'a str,
    /// The fields that have a value before all this.
    fields: Vec<String>,
    /// Whether parts of the object can keep it before it is there.
    kept: bool,
    /// Whether no other object of its kind may be made ahead of it.
    alone: bool,
    /// Which constructors only keep an argument, by its place.
    stores: &'a RefCell<HashMap<(MethodKey, usize), bool>>,
}

/// `this.field = value`: the class and the name of the field, and the value.
fn gives(s: &Stmt) -> Option<(&str, &str, &Expr)> {
    let StmtKind::Expr(e) = &s.kind else { return None };
    let ExprKind::Assign { target, value } = &e.kind else { return None };
    let ExprKind::Field { obj, class, name } = &target.kind else { return None };
    matches!(obj.kind, ExprKind::This).then_some((class, name, value))
}

impl Order<'_> {
    /// The statements with those first that give fields their values, if any of them can go ahead: how
    /// many these are, too, and the type of the object, if some of them keep it before it is there.
    fn sorted(&self, rest: &[Stmt]) -> Option<(Vec<Stmt>, usize, Option<Type>)> {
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
        let mut out: Vec<Stmt> = first.iter().map(|i| rest[*i].clone()).collect();
        let mut ty = None;
        for s in &mut out {
            // What reads fields that have their value stays; what keeps the object gets its place.
            if gives(s).is_some_and(|(_, _, value)| names_whole(value)) {
                ty = ty.or_else(|| by_place(s));
            }
        }
        if ty.is_none() && first.iter().enumerate().all(|(i, at)| i == *at) {
            return None;
        }
        let ahead: HashSet<usize> = first.iter().copied().collect();
        out.extend((0..rest.len()).filter(|i| !ahead.contains(i)).map(|i| rest[i].clone()));
        Some((out, first.len(), ty))
    }

    /// The statements that can go ahead of all others, by where they are.
    fn ahead(&self, rest: &[Stmt], wanted: &dyn Fn(&str) -> bool) -> Vec<usize> {
        let mut fields = self.fields.clone();
        // Those that hold a part which keeps the object: nothing can ask the part for anything yet.
        let mut tied: Vec<String> = Vec::new();
        let mut out = Vec::new();
        // What stays behind, without the functions in it, which run later if at all.
        let mut behind: Vec<(&Stmt, Stmt)> = Vec::new();
        for (i, s) in rest.iter().enumerate() {
            if returns(s) {
                break;
            }
            let goes = match (&s.kind, gives(s)) {
                _ if self.alone && makes_another(self.p, self.touches, self.class, s) => false,
                (_, Some((class, name, value))) => {
                    !fields.iter().chain(&tied).any(|f| f == name)
                        && (known_first(value, &fields) || self.kept && self.keeps(value, true, &fields))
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
                if let Some((_, name, value)) = gives(s) {
                    let of = if names_whole(value) { &mut tied } else { &mut fields };
                    of.push(name.to_string());
                }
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

    /// Whether working out `e` does no more with the object than to keep it, but for reading `fields`.
    /// `kept`: nothing asks what `e` gives for anything until the object is there.
    fn keeps(&self, e: &Expr, kept: bool, fields: &[String]) -> bool {
        match &e.kind {
            ExprKind::This => kept,
            ExprKind::Lambda { .. } => kept || !uses_this(e),
            ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => fields.contains(name),
            ExprKind::Cast(e) => self.keeps(e, kept, fields),
            ExprKind::Cond { c, t, e } => {
                self.keeps(c, false, fields) && self.keeps(t, kept, fields) && self.keeps(e, kept, fields)
            }
            ExprKind::New { ctor, args } => {
                let Type::Class(c, _) = &e.ty else { return !uses_this(e) };
                let key = (c.clone(), ctor.clone());
                let whole = |(i, a): (usize, &Expr)| {
                    self.keeps(a, false, fields) || self.keeps(a, self.stores(&key, i), fields)
                };
                args.iter().enumerate().all(whole)
            }
            _ => {
                let (mut ok, mut inside) = (true, false);
                children(e, &mut |c| ok &= self.keeps(c, false, fields), &mut |s| {
                    walk_stmt(s, &mut |e| inside |= matches!(e.kind, ExprKind::This), &mut |_| {});
                });
                ok && !inside
            }
        }
    }

    /// Whether the constructor does nothing with the argument but to keep it in the new object, which
    /// it does nothing with either.
    fn stores(&self, ctor: &MethodKey, i: usize) -> bool {
        let key = (ctor.clone(), i);
        if let Some(known) = self.stores.borrow().get(&key) {
            return *known;
        }
        // One that hands it on to itself does not end there.
        self.stores.borrow_mut().insert(key.clone(), false);
        let found = self.p.methods.get(ctor).is_some_and(|m| {
            let (Some(q), Some(body)) = (m.params.get(i), &m.body) else { return false };
            let mut into: Vec<&str> = Vec::new();
            body.iter().all(|s| self.stored(s, &q.name, &mut into))
                && body.iter().all(|s| into.iter().all(|f| !asks_for(s, f)))
        });
        self.stores.borrow_mut().insert(key, found);
        found
    }

    /// The same for one statement of the constructor. `into`: the fields that it goes to.
    fn stored<'a>(&self, s: &'a Stmt, name: &str, into: &mut Vec<&'a str>) -> bool {
        let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
        let mut named = false;
        walk_stmt(s, &mut |e| named |= is(e), &mut |_| {});
        if !named {
            // The new object goes nowhere either.
            return !hands_on(s);
        }
        match &s.kind {
            StmtKind::Construct { on: Type::Class(c, _), ctor, args } => {
                let key = (c.clone(), ctor.clone());
                args.iter().enumerate().all(|(i, a)| match &a.kind {
                    _ if is(a) => self.stores(&key, i),
                    _ => !mentions(a, &is) && !uses_this(a),
                })
            }
            _ => {
                let Some((_, field, value)) = gives(s) else { return false };
                into.push(field);
                self.passes_on(value, true, &is)
            }
        }
    }

    /// Whether working out `e` does nothing with what `is` finds in it but to keep it.
    fn passes_on(&self, e: &Expr, kept: bool, is: &dyn Fn(&Expr) -> bool) -> bool {
        match &e.kind {
            _ if is(e) => kept,
            ExprKind::Lambda { .. } => kept,
            ExprKind::Cast(e) => self.passes_on(e, kept, is),
            ExprKind::New { ctor, args } => {
                let Type::Class(c, _) = &e.ty else { return false };
                let key = (c.clone(), ctor.clone());
                let mut each = args.iter().enumerate();
                each.all(|(i, a)| {
                    !mentions(a, is) && !uses_this(a) || self.passes_on(a, self.stores(&key, i), is)
                })
            }
            _ => !mentions(e, is) && !uses_this(e),
        }
    }
}

fn mentions(e: &Expr, is: &dyn Fn(&Expr) -> bool) -> bool {
    let mut found = false;
    walk_expr(e, &mut |e| found |= is(e), &mut |_| {});
    found
}

/// Whether the expression uses the object for more than to read its fields.
fn names_whole(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::This => true,
        ExprKind::Lambda { .. } => uses_this(e),
        ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This) => false,
        _ => {
            let (mut found, mut inside) = (false, false);
            children(e, &mut |c| found |= names_whole(c), &mut |s| {
                walk_stmt(s, &mut |e| inside |= matches!(e.kind, ExprKind::This), &mut |_| {});
            });
            found || inside
        }
    }
}

/// The same for a statement.
fn hands_on(s: &Stmt) -> bool {
    let (mut found, mut inside) = (false, false);
    stmt_children(s, &mut |e| found |= names_whole(e), &mut |s| inside |= hands_on(s));
    found || inside
}

/// Whether the statement reads the field of the object, but for functions in it, which run later.
fn asks_for(s: &Stmt, field: &str) -> bool {
    fn within(e: &Expr, field: &str) -> bool {
        match &e.kind {
            ExprKind::Lambda { .. } => false,
            ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => name == field,
            _ => {
                let (mut found, mut inside) = (false, false);
                children(e, &mut |c| found |= within(c, field), &mut |s| inside |= asks_for(s, field));
                found || inside
            }
        }
    }
    if let Some((_, _, value)) = gives(s) {
        return within(value, field);
    }
    let (mut found, mut inside) = (false, false);
    stmt_children(s, &mut |e| found |= within(e, field), &mut |s| inside |= asks_for(s, field));
    found || inside
}

/// Has the place of the object where the statement `this.field = value` keeps it, and says its type.
fn by_place(s: &mut Stmt) -> Option<Type> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) = &mut s.kind else { return None };
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == THIS);
    let mut ty = None;
    rewrite(value, &mut |e| match &mut e.kind {
        ExprKind::This => {
            ty = Some(e.ty.clone());
            e.kind = ExprKind::Local(THIS.to_string());
        }
        ExprKind::Field { obj, .. } if is(obj) => obj.kind = ExprKind::This,
        // A function runs later, when the object is there.
        ExprKind::Lambda { body, .. } => rewrite_stmts(body, &mut |e| {
            if matches!(e.kind, ExprKind::This) {
                ty = Some(e.ty.clone());
                e.kind = ExprKind::Local(THIS.to_string());
            }
        }),
        _ => {}
    });
    ty
}
