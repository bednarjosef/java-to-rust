//! A constructor that checks what it is given, and then only keeps it, has nothing to check where all
//! of that is written out and is right: such an object is written out itself.

use super::Known;
use crate::dissolve::{FIELDS, Numbers, add_maker, all_filled, stands_alone, takes_fields, worked_out};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// How many fields such an object has at most.
const FEW: usize = 16;

/// A constructor without its checks.
struct Bare {
    checks: Vec<Expr>,
    params: Vec<Param>,
    fields: Vec<Param>,
    values: Vec<Expr>,
    /// What the constructor that gets the fields is called.
    name: String,
}

pub fn improve(p: &mut Closed, known: &Known) {
    let mut wanted: HashSet<MethodKey> = HashSet::new();
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(
            init,
            &mut |e| {
                if let ExprKind::New { ctor, .. } = &e.kind
                    && let Type::Class(c, _) = &e.ty
                    && !takes_fields(ctor)
                {
                    wanted.insert((c.clone(), ctor.clone()));
                }
            },
            &mut |_| {},
        );
    }
    let mut bare: HashMap<MethodKey, Bare> = HashMap::new();
    for key in wanted {
        if let Some(b) = without_checks(p, &key) {
            bare.insert(key, b);
        }
    }
    if bare.is_empty() {
        return;
    }
    let mut numbers = Numbers::take(p);
    let mut made: HashSet<MethodKey> = HashSet::new();
    for init in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut |e| {
            let ExprKind::New { ctor, args } = &mut e.kind else { return };
            let Type::Class(c, _) = &e.ty else { return };
            let key = (c.clone(), ctor.clone());
            let Some(b) = bare.get(&key) else { return };
            let written = |e: &Expr| {
                known.has(e) || matches!(&e.kind, ExprKind::New { ctor, .. } if takes_fields(ctor))
            };
            let given = Given { params: &b.params, args };
            let right = b.checks.iter().all(|c| matches!(given.value(c), Some(Value::Bool(false))));
            if right
                && args.iter().all(written)
                && let Some(values) =
                    all_filled(b.values.clone(), &b.params, args, &mut numbers, &HashSet::new())
            {
                (*ctor, *args) = (b.name.clone(), values);
                made.insert(key);
            }
        });
    }
    for key in made {
        let Bare { fields, name, .. } = bare.remove(&key).expect("it made one");
        add_maker(p, &mut numbers, &key, name, fields);
    }
    numbers.give_back(p);
}

fn without_checks(p: &Closed, key: &MethodKey) -> Option<Bare> {
    let m = p.methods.get(key).filter(|m| m.kind == MethodKind::Ctor)?;
    let class = p.classes.get(&key.0).filter(|_| stands_alone(p, &key.0))?;
    let body = m.body.as_deref()?;
    let check = |s: &Stmt| match &s.kind {
        StmtKind::If { c, t, e } if e.is_empty() => {
            matches!(&t[..], [Stmt { kind: StmtKind::Throw(_), .. }]).then(|| c.clone())
        }
        _ => None,
    };
    let checks: Vec<Expr> = body.iter().map_while(check).collect();
    if checks.is_empty() {
        return None;
    }
    let mut plain = m.clone();
    plain.body = Some(body[checks.len()..].to_vec());
    let (fields, values) = worked_out(class, &plain, FEW)?;
    let names = |fields: &[Param]| fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    let other = p.methods.get(&(key.0.clone(), FIELDS.to_string()));
    let name = if other.is_some_and(|other| names(&other.params) != names(&fields)) {
        format!("{FIELDS}/{}", names(&fields).join(","))
    } else {
        FIELDS.to_string()
    };
    Some(Bare { checks, params: m.params.clone(), fields, values, name })
}

/// What is known of a value.
enum Value {
    Int(i64),
    Bool(bool),
    Text(String),
    Null,
    /// It is not `null`.
    There,
}

struct Given<'a> {
    params: &'a [Param],
    args: &'a [Expr],
}

impl Given<'_> {
    /// What the expression is where the parameters are the arguments.
    fn value(&self, e: &Expr) -> Option<Value> {
        Some(match &e.kind {
            ExprKind::Int(n) => Value::Int(*n),
            ExprKind::Bool(b) => Value::Bool(*b),
            ExprKind::Str(s) => Value::Text(s.clone()),
            ExprKind::Null => Value::Null,
            ExprKind::Enum { .. } | ExprKind::New { .. } => Value::There,
            ExprKind::Local(n) => {
                let i = self.params.iter().position(|p| p.name == *n)?;
                let alone = Given { params: &[], args: &[] };
                return alone.value(&self.args[i]);
            }
            ExprKind::Cast(of) if of.ty == e.ty || !e.ty.is_prim() => return self.value(of),
            ExprKind::Unary { op: UnOp::Not, e } => match self.value(e)? {
                Value::Bool(b) => Value::Bool(!b),
                _ => return None,
            },
            ExprKind::Unary { op: UnOp::Neg, e } => match self.value(e)? {
                Value::Int(n) => Value::Int(n.checked_neg()?),
                _ => return None,
            },
            ExprKind::Logic { and, l, r } => match self.value(l)? {
                Value::Bool(b) if b != *and => Value::Bool(b),
                Value::Bool(_) => return self.value(r),
                _ => return None,
            },
            ExprKind::Binary { op, l, r } => match (self.value(l)?, self.value(r)?) {
                (Value::Int(a), Value::Int(b)) => Value::Bool(match op {
                    BinOp::Lt => a < b,
                    BinOp::Le => a <= b,
                    BinOp::Gt => a > b,
                    BinOp::Ge => a >= b,
                    BinOp::Eq => a == b,
                    BinOp::Ne => a != b,
                    _ => return None,
                }),
                (Value::Null, Value::Null) => Value::Bool(*op == BinOp::Eq),
                (Value::Null, Value::There | Value::Text(_))
                | (Value::There | Value::Text(_), Value::Null) => Value::Bool(*op == BinOp::Ne),
                _ => return None,
            },
            ExprKind::Op(op, args) => match (op.as_str(), self.value(args.first()?)?) {
                ("str.is_empty", Value::Text(s)) => Value::Bool(s.is_empty()),
                ("str.is_blank", Value::Text(s)) => Value::Bool(s.trim().is_empty()),
                ("str.len", Value::Text(s)) => Value::Int(s.encode_utf16().count() as i64),
                _ => return None,
            },
            _ => return None,
        })
    }
}
