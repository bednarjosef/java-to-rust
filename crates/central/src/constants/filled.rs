//! A block of code that puts what it has written out into a table is part of the table's value:
//! `static { SIZES.put("small", 1); SIZES.put("large", 9); }`. So is a function that is called for the
//! table alone, and does nothing but make it.

use super::{Known, Name};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashMap;

pub fn improve(p: &mut Closed, known: &Known) {
    made(p, known);
    blocks(p, known);
}

/// The function that a call without an object runs.
fn called(p: &Closed, e: &Expr) -> Option<MethodKey> {
    let ExprKind::Call { class, method, recv: None, .. } = &e.kind else { return None };
    Some((p.implementation(class, method)?, method.clone()))
}

/// The kind of table that is made empty, and the operation that has such a table's values.
fn empty(e: &Expr) -> Option<&'static str> {
    let ExprKind::Op(op, args) = &e.kind else { return None };
    args.is_empty().then_some(())?;
    Some(match op.as_str() {
        "map.new_hash" | "map.new_linked" | "map.new_tree" => "map.of",
        "set.new_hash" | "set.new_linked" => "set.with",
        "list.new" => "list.with",
        _ => return None,
    })
}

/// What a statement puts into `table`.
fn put<'a>(s: &'a Stmt, table: &dyn Fn(&Expr) -> bool, known: &Known) -> Option<&'a [Expr]> {
    let StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. }) = &s.kind else { return None };
    let puts = matches!((op.as_str(), args.len()), ("map.put", 3) | ("set.add" | "list.push", 2));
    (puts && table(&args[0]) && args[1..].iter().all(|a| known.has(a))).then_some(&args[1..])
}

/// `values`, and then what comes after them. A key that comes again gets another value.
fn join(values: &mut Vec<Expr>, more: &[Expr], pairs: bool) {
    let same = |a: &Expr, b: &Expr| format!("{:?}", bare(a)) == format!("{:?}", bare(b));
    if pairs && let Some(at) = (0..values.len()).step_by(2).find(|i| same(&values[*i], &more[0])) {
        values[at + 1] = more[1].clone();
    } else {
        values.extend_from_slice(more);
    }
}

/// What is written out, without what makes a value of another type of it.
fn bare(e: &Expr) -> &ExprKind {
    match &e.kind {
        ExprKind::Cast(inner) => bare(inner),
        kind => kind,
    }
}

/// `static Map<String, Integer> SIZES = sizes();`
fn made(p: &mut Closed, known: &Known) {
    let mut calls: HashMap<MethodKey, usize> = HashMap::new();
    let mut see = |e: &Expr| {
        if let Some(key) = called(p, e) {
            *calls.entry(key).or_default() += 1;
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(init, &mut see, &mut |_| {});
    }
    for i in 0..p.statics.len() {
        let Some(init) = &p.statics[i].init else { continue };
        let ExprKind::Call { args, recv: None, .. } = &init.kind else { continue };
        let Some(key) = called(p, init) else { continue };
        let Some(Method { body: Some(body), kind: MethodKind::Static, .. }) = p.methods.get(&key) else {
            continue;
        };
        if !args.is_empty() || calls.get(&key) != Some(&1) {
            continue;
        }
        let [Stmt { kind: StmtKind::Let { name, init: Some(new), .. }, .. }, puts @ .., last] = &body[..]
        else {
            continue;
        };
        let table = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
        let StmtKind::Return(Some(back)) = &last.kind else { continue };
        let back = match &back.kind {
            ExprKind::Op(op, args) if matches!(op.as_str(), "map.view" | "set.view" | "list.view") => {
                &args[0]
            }
            _ => back,
        };
        let Some(of) = empty(new).filter(|_| table(back) && !puts.is_empty()) else { continue };
        let mut values = Vec::new();
        let all = puts
            .iter()
            .all(|s| put(s, &table, known).map(|more| join(&mut values, more, of == "map.of")).is_some());
        if !all || !ordered(p, i, new, of) {
            continue;
        }
        p.methods.remove(&key);
        let init = p.statics[i].init.as_mut().expect("it was there");
        init.kind = ExprKind::Op(of.into(), values);
    }
}

/// Whether nobody can tell that the table is made with its values: a map that is written out never
/// changes, and has no order.
fn ordered(p: &Closed, i: usize, new: &Expr, of: &str) -> bool {
    let ExprKind::Op(op, _) = &new.kind else { return false };
    of != "map.of" || super::lookups::only_read(p, &p.statics[i], op == "map.new_hash")
}

/// `static { SIZES.put("small", 1); }`
fn blocks(p: &mut Closed, known: &Known) {
    for at in 0..p.statics.len() {
        let block = &p.statics[at];
        let Some(init) = block.init.as_ref().filter(|_| block.ty == Type::Void) else { continue };
        let ExprKind::Call { recv: None, args, .. } = &init.kind else { continue };
        let Some(key) = called(p, init).filter(|_| args.is_empty()) else { continue };
        let Some(mut body) = p.methods.get_mut(&key).and_then(|m| m.body.take()) else { continue };
        while let [Stmt { kind: StmtKind::Block(inner), .. }] = &mut body[..] {
            body = std::mem::take(inner);
        }
        let mut kept: Vec<Stmt> = Vec::new();
        let filled: Vec<Option<Name>> = body
            .iter()
            .map(|s| table_of(s).filter(|t| !calls_before(&body, s) && puts_only(&body, t, known)))
            .collect();
        for (s, table) in body.into_iter().zip(filled) {
            let of = |t: &Name| p.statics[..at].iter().position(|s| (&s.class, &s.name) == (&t.0, &t.1));
            match table.as_ref().and_then(of) {
                Some(i) if fill(p, i, at, &s, known) => {}
                _ => kept.push(s),
            }
        }
        let empty = kept.is_empty();
        if let Some(m) = p.methods.get_mut(&key) {
            m.body = Some(kept);
        }
        if empty {
            p.statics[at].init = None;
            p.methods.remove(&key);
        }
    }
    p.statics.retain(|s| s.ty != Type::Void || s.init.is_some());
}

/// Whether the code before the statement runs other code, which can ask for a table.
fn calls_before(body: &[Stmt], s: &Stmt) -> bool {
    let mut calls = false;
    walk(
        &body[..body.iter().position(|t| std::ptr::eq(t, s)).unwrap_or_default()],
        &mut |e| calls |= matches!(e.kind, ExprKind::Call { .. } | ExprKind::New { .. }),
        &mut |_| {},
    );
    calls
}

/// Whether the code does nothing with the table but to put what is known into it.
fn puts_only(body: &[Stmt], table: &Name, known: &Known) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Static { class, name } if *class == table.0 && *name == table.1);
    let mut met = 0;
    walk(body, &mut |e| met += usize::from(is_it(e)), &mut |_| {});
    met == body.iter().filter(|s| put(s, &is_it, known).is_some()).count()
}

/// The table that the statement puts something into.
fn table_of(s: &Stmt) -> Option<Name> {
    let StmtKind::Expr(Expr { kind: ExprKind::Op(_, args), .. }) = &s.kind else { return None };
    let ExprKind::Static { class, name } = &args.first()?.kind else { return None };
    Some((class.clone(), name.clone()))
}

/// Puts what the statement puts into the static `i` into its value, if that is written out too.
fn fill(p: &mut Closed, i: usize, at: usize, s: &Stmt, known: &Known) -> bool {
    let table = &p.statics[i];
    let (class, name) = (table.class.clone(), table.name.clone());
    let is_it =
        |e: &Expr| matches!(&e.kind, ExprKind::Static { class: c, name: n } if *c == class && *n == name);
    let Some(more) = put(s, &is_it, known) else { return false };
    let Some(init) = table.init.as_ref().filter(|_| table.is_final) else { return false };
    let of = match &init.kind {
        // What this has put there before.
        ExprKind::Op(op, _) if op == "map.of" => "map.of",
        ExprKind::Op(op, _) if op == "set.with" => "set.with",
        ExprKind::Op(op, _) if op == "list.with" => "list.with",
        _ => match empty(init) {
            Some(of) if ordered(p, i, init, of) => of,
            _ => return false,
        },
    };
    // Nothing that runs between the two can see the difference.
    let between = p.statics[i + 1..at].iter().filter_map(|s| s.init.as_ref()).any(|e| {
        let mut sees = false;
        walk_expr(
            e,
            &mut |e| sees |= is_it(e) || matches!(e.kind, ExprKind::Call { .. } | ExprKind::New { .. }),
            &mut |_| {},
        );
        sees
    });
    if between {
        return false;
    }
    let init = p.statics[i].init.as_mut().expect("it was there");
    let mut values = match &mut init.kind {
        ExprKind::Op(_, values) => std::mem::take(values),
        _ => Vec::new(),
    };
    join(&mut values, more, of == "map.of");
    init.kind = ExprKind::Op(of.into(), values);
    true
}
