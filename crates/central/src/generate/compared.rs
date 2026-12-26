//! What a class compares in its own `equals`. Where that is each field and nothing else, Rust derives
//! it; where it is some of them, those are what goes into a hash.

use super::Gen;
use crate::fill::same;
use crate::infer::{Shape, Ty};
use crate::ir::*;
use crate::plan::{Family, Form, Storage};
use std::collections::BTreeSet;

impl Gen<'_> {
    /// The fields that have to be equal for two objects of the family to be, and the class that has
    /// them, if `equals` asks for nothing else. And whether that is all that the objects have.
    fn compared_fields(&self, family: &Family) -> Option<(String, Vec<String>, bool)> {
        let of = |m: &String| self.p.implementation(m, "equals/1");
        let owner = family.members.first().and_then(of)?;
        let one = matches!(&family.members[..], [class] if *class == owner);
        let fits = match family.form {
            Form::Struct => one && super::lineage(self.p, &owner).len() == 1,
            Form::Flat => family.members.iter().all(|m| of(m).as_ref() == Some(&owner)),
            _ => false,
        };
        if !fits {
            return None;
        }
        let m = self.p.methods.get(&(owner.clone(), "equals/1".to_string()))?;
        let other = vec![m.params.first()?.name.clone()];
        let mut look = Look { g: self, class: &owner, other, found: BTreeSet::new(), kinds: one };
        if !look.finds(m.body.as_deref()?) {
            return None;
        }
        let (found, kinds) = (look.found, look.kinds);
        let classes: BTreeSet<String> =
            family.members.iter().flat_map(|m| super::lineage(self.p, m)).collect();
        let mut has = classes.iter().flat_map(|c| self.p.classes[c].fields.iter().map(move |f| (c, &f.name)));
        let all = kinds && has.all(|(c, f)| *c == owner && found.contains(f));
        let fields = self.p.classes[&owner].fields.iter().map(|f| f.name.clone());
        let fields: Vec<String> = fields.filter(|f| found.contains(f)).collect();
        (!fields.is_empty()).then_some((owner, fields, all))
    }

    /// Whether `equals` of the family compares each of its fields, and Rust can derive that and a hash
    /// that goes with it.
    pub fn compares_all(&self, family: &Family) -> bool {
        let Some((class, compared, all)) = self.compared_fields(family) else { return false };
        let one = family.form == Form::Struct;
        let number = |t: Ty| matches!(self.f.shape(t), Shape::Prim(_)) && !self.f.null(t);
        let fits = |f: String| {
            let t = self.f.fields[&(class.clone(), f)];
            one && number(t) || self.hashable(t, 0)
        };
        all && compared.into_iter().all(fits)
    }

    /// A hash of the fields that `equals` compares, as the statements of a function.
    pub fn hash_of_compared(&mut self, i: usize) -> Option<String> {
        let family = self.plan.families[i].clone();
        let (class, compared, _) = self.compared_fields(&family)?;
        let of = |g: &Self, f: &String| g.f.fields[&(class.clone(), f.clone())];
        if !compared.iter().all(|f| self.hashable(of(self, f), 0)) {
            return None;
        }
        for f in &compared {
            self.need(of(self, f), "Hash", 1);
        }
        Some(compared.iter().map(|f| format!("self.{}.hash(state);\n", super::snake(f))).collect())
    }

    /// Whether what Rust derives, or its library has, makes a hash of the value.
    pub fn hashable(&self, t: Ty, depth: u32) -> bool {
        let n = self.f.node(t);
        let inside = |g: &Self| n.args.iter().all(|a| g.hashable(*a, depth + 1));
        depth < 6
            && match &n.shape {
                Shape::Prim(t) => !t.is_float(),
                Shape::Str => true,
                Shape::List | Shape::Array => inside(self),
                Shape::Class(c) => {
                    let family = self.family(c);
                    let own = |m: &String| {
                        self.p.implementation(m, "equals/1").is_some()
                            || self.p.classes[m].kind == ClassKind::Record
                    };
                    family.form == Form::Constants
                        || family.storage == Storage::Value
                            && !self.is_exception(c)
                            && family.members.iter().all(own)
                }
                _ => false,
            }
    }
}

struct Look<'a> {
    g: &'a Gen<'a>,
    class: &'a str,
    /// The names of the object that this one is compared with.
    other: Vec<String>,
    found: BTreeSet<String>,
    /// Whether the two are of the same class, as they can only be, or as is asked.
    kinds: bool,
}

impl Look<'_> {
    fn finds(&mut self, body: &[Stmt]) -> bool {
        for s in body {
            match &s.kind {
                StmtKind::If { c, t, e } if e.is_empty() => {
                    let [Stmt { kind: StmtKind::Return(Some(gives)), .. }] = &t[..] else { return false };
                    match gives.kind {
                        ExprKind::Bool(false) if self.unequal(c) => {}
                        ExprKind::Bool(true) if self.itself(c) => {}
                        _ => return false,
                    }
                }
                StmtKind::Let { name, init: Some(e), .. } if self.is_other(e) => {
                    self.other.push(name.clone());
                }
                StmtKind::Return(Some(e)) => return self.equal(e),
                _ => return false,
            }
        }
        false
    }

    fn is_other(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Local(n) => self.other.contains(n),
            ExprKind::Cast(e) => self.is_other(e),
            _ => false,
        }
    }

    /// `this == other`
    fn itself(&self, e: &Expr) -> bool {
        let ExprKind::Binary { op: BinOp::Eq, l, r } = &e.kind else { return false };
        let this = |e: &Expr| matches!(e.kind, ExprKind::This);
        this(l) && self.is_other(r) || this(r) && self.is_other(l)
    }

    /// Whether the test is that the objects are equal, or some of their fields.
    fn equal(&mut self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Bool(true) => true,
            ExprKind::Logic { and: true, l, r } => self.equal(l) && self.equal(r),
            ExprKind::Unary { op: UnOp::Not, e } => self.unequal(e),
            ExprKind::Is { e, class: Type::Class(c, _) } => c == self.class && self.is_other(e),
            ExprKind::Binary { op: BinOp::Ne, l, r } => matches!(r.kind, ExprKind::Null) && self.is_other(l),
            ExprKind::Binary { op: BinOp::Eq, l, r } => self.pair(l, r),
            ExprKind::Op(name, args) => match (name.as_str(), &args[..]) {
                ("equals", [l, r]) if !matches!(l.ty, Type::Array(_)) => self.field(l, r),
                ("array.equals", [l, r]) => {
                    !matches!(&l.ty, Type::Array(of) if matches!(**of, Type::Array(_))) && self.field(l, r)
                }
                _ => false,
            },
            ExprKind::Call { recv: Some(l), method, args, .. } if method == "equals/1" => {
                !self.g.f.null(self.g.f.of(l)) && self.field(l, &args[0])
            }
            _ => false,
        }
    }

    fn unequal(&mut self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Bool(false) => true,
            ExprKind::Logic { and: false, l, r } => self.unequal(l) && self.unequal(r),
            ExprKind::Unary { op: UnOp::Not, e } => self.equal(e),
            ExprKind::Binary { op: BinOp::Eq, l, r } => matches!(r.kind, ExprKind::Null) && self.is_other(l),
            ExprKind::Binary { op: BinOp::Ne, l, r } => self.pair(l, r),
            _ => false,
        }
    }

    /// `x == other.x`, or `compare(x, other.x) == 0`.
    fn pair(&mut self, l: &Expr, r: &Expr) -> bool {
        match (&l.kind, &r.kind) {
            (ExprKind::Op(a, x), ExprKind::Op(b, y)) if a == "class_of" && b == "class_of" => {
                let this = |e: &Expr| matches!(e.kind, ExprKind::This);
                let both = this(&x[0]) && self.is_other(&y[0]) || this(&y[0]) && self.is_other(&x[0]);
                self.kinds |= both;
                both
            }
            (ExprKind::Op(name, args), ExprKind::Int(0)) if name == "compare" => {
                args.len() == 2 && self.field(&args[0], &args[1])
            }
            _ if l.ty.is_prim() && r.ty.is_prim() => !l.ty.is_float() && self.field(l, r),
            _ => {
                let constant = |t: &Type| match t {
                    Type::Class(c, _) => self.g.p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Enum),
                    _ => false,
                };
                constant(&l.ty) && constant(&r.ty) && self.field(l, r)
            }
        }
    }

    /// Whether the two are the same field of both objects.
    fn field(&mut self, l: &Expr, r: &Expr) -> bool {
        let of = |e: &Expr| -> Option<(bool, String)> {
            let (on, name) = match &e.kind {
                ExprKind::Field { obj, name, class } if class == self.class => (&**obj, name.clone()),
                // `getName()`
                ExprKind::Call { recv: Some(on), method, args, .. } if args.is_empty() => {
                    let owner = self.g.p.implementation(self.class, method)?;
                    let body = self.g.p.methods.get(&(owner, method.clone()))?.body.as_deref()?;
                    let [Stmt { kind: StmtKind::Return(Some(gives)), .. }] = body else { return None };
                    let ExprKind::Field { obj, name, class } = &gives.kind else { return None };
                    let own = class == self.class && matches!(obj.kind, ExprKind::This);
                    (&**on, own.then(|| name.clone())?)
                }
                _ => return None,
            };
            let this = matches!(on.kind, ExprKind::This);
            (this || self.is_other(on)).then_some((this, name))
        };
        // A constant that both have.
        if same(l, r) && matches!(l.kind, ExprKind::Static { .. }) {
            return true;
        }
        match (of(l), of(r)) {
            (Some((a, x)), Some((b, y))) if a != b && x == y => {
                self.found.insert(x);
                true
            }
            _ => false,
        }
    }
}
