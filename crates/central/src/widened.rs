//! Copies of a collection for values of any kind, `new ArrayList<Object>(names)`: each element becomes
//! one of any kind there, and the collection that it comes from keeps what it has.

use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::Closed;

/// Says for each element of such a copy what it becomes; says whether there was one.
pub fn widened(p: &mut Closed) -> bool {
    let mut numbers = Numbers::take(p);
    let mut changed = false;
    let mut widen = |e: &mut Expr| {
        let ExprKind::Op(op, args) = &mut e.kind else { return };
        let (from, of) = match op.as_str() {
            "to_array" | "array.to_list" | "list.copy" | "list.frozen_copy" | "deque.copy"
            | "set.copy_hash" | "set.copy_linked" | "set.copy_tree" | "set.frozen_copy" => (0, &e.ty),
            "add_all" => (1, &args[0].ty),
            "list.insert_all" => (2, &args[0].ty),
            _ => return,
        };
        let one = |t: &Type| t.parts().first().cloned();
        let (Some(any), Some(known)) = (one(of), args.get(from).and_then(|a| one(&a.ty))) else { return };
        if any != Type::Any || matches!(known, Type::Any | Type::Null) {
            return;
        }
        changed = true;
        let line = e.line;
        let mut new = |ty: Type, kind: ExprKind| Expr { id: numbers.id(), ty, line, kind };
        let source = std::mem::replace(&mut args[from], new(Type::Null, ExprKind::Null));
        let things = new(Type::Stream(Box::new(known.clone())), ExprKind::Op("stream".into(), vec![source]));
        let name = format!("it#{}", things.id);
        let it = new(known.clone(), ExprKind::Local(name.clone()));
        let body = vec![Stmt { line, kind: StmtKind::Return(Some(it)) }];
        let params = vec![Param { name, ty: known.clone() }];
        let function = new(
            Type::Fn(vec![known], Box::new(any.clone())),
            ExprKind::Lambda { params, body, method: None },
        );
        let made = ExprKind::Op("stream.map".into(), vec![things, function]);
        let made = new(Type::Stream(Box::new(any.clone())), made);
        if op == "to_array" {
            e.kind = ExprKind::Op("stream.to_array".into(), vec![made]);
        } else {
            let list = Type::List(Box::new(any));
            args[from] = new(list, ExprKind::Op("stream.to_frozen_list".into(), vec![made]));
        }
    };
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut widen);
    }
    for init in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut widen);
    }
    for constant in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        constant.args.iter_mut().for_each(|e| rewrite(e, &mut widen));
    }
    numbers.give_back(p);
    changed
}
