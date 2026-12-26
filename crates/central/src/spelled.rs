//! Records that get an `equals` and a `hashCode` written out, where Rust can derive neither: what is
//! in a part of them is in a pool, and says itself what is equal to it.

use crate::ir::*;
use crate::simplify::{make, number};
use crate::specialize::Closed;

/// Gives the records what they lack of both, part by part, as the language has it. False if that is
/// nothing.
pub fn improve(p: &mut Closed, records: &[String]) -> bool {
    let mut changed = false;
    for record in records {
        let Some(class) = p.classes.get(record).filter(|c| c.kind == ClassKind::Record) else { continue };
        let parts: Vec<Field> = class.fields.iter().filter(|f| !f.is_static).cloned().collect();
        // Numbers with a fraction have an equality of their own, too.
        if parts.is_empty() || parts.iter().any(|f| f.ty.is_float()) {
            continue;
        }
        let line = p.methods.iter().find(|(k, _)| k.0 == *record).map_or(0, |(_, m)| m.line);
        let ty = Type::Class(record.clone(), Vec::new());
        let object = |kind| Box::new(make(ty.clone(), line, kind));
        let part = |f: &Field, of: ExprKind| {
            let kind = ExprKind::Field { obj: object(of), class: record.clone(), name: f.name.clone() };
            make(f.ty.clone(), line, kind)
        };
        let other = || ExprKind::Local("other".into());
        // One of several kinds asks first whether the other is of the same.
        let mut near = p.classes.values().filter(|c| c.name != *record);
        let kinds = near.any(|c| c.supers.iter().any(|s| class.supers.contains(s)));
        let is = ExprKind::Is { e: object(other()), class: ty.clone() };
        let tests = parts.iter().map(|f| {
            let (l, r) = (part(f, ExprKind::This), part(f, other()));
            if f.ty.is_prim() {
                ExprKind::Binary { op: BinOp::Eq, l: Box::new(l), r: Box::new(r) }
            } else {
                ExprKind::Op("equals".into(), vec![l, r])
            }
        });
        let equal = kinds.then_some(is).into_iter().chain(tests).map(|t| make(Type::Bool, line, t));
        let equal = equal.reduce(|l, r| {
            make(Type::Bool, line, ExprKind::Logic { and: true, l: Box::new(l), r: Box::new(r) })
        });
        let both = |op, l, r| make(Type::I32, line, ExprKind::Binary { op, l: Box::new(l), r: Box::new(r) });
        let codes = parts
            .iter()
            .map(|f| make(Type::I32, line, ExprKind::Op("hash".into(), vec![part(f, ExprKind::This)])));
        let code = codes.reduce(|all, code| {
            both(BinOp::Add, both(BinOp::Mul, make(Type::I32, line, ExprKind::Int(31)), all), code)
        });
        let other = Param { name: "other".into(), ty: ty.clone() };
        for (name, short, params, ret, value) in [
            ("equals/1", "equals", vec![other], Type::Bool, equal),
            ("hashCode/0", "hashCode", Vec::new(), Type::I32, code),
        ] {
            if p.implementation(record, name).is_some() {
                continue;
            }
            changed = true;
            let method = Method {
                name: name.into(),
                short: short.into(),
                kind: MethodKind::Instance,
                params,
                ret,
                body: Some(vec![Stmt { line, kind: StmtKind::Return(value) }]),
                tparams: Vec::new(),
                tests: Vec::new(),
                line,
            };
            p.methods.insert((record.clone(), name.into()), method);
        }
    }
    if changed {
        number(p);
        p.settle();
    }
    changed
}
