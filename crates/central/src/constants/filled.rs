//! A block of code that puts what it has written out into a table is part of the table's value:
//! `static { SIZES.put("small", 1); SIZES.put("large", 9); }`. So is a function that is called for the
//! table alone, and does nothing but make it.

use super::{Known, Name};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::touches::{self, Touches};
use hashbrown::HashMap;

pub fn improve(p: &mut Closed, known: &Known) {
    made(p, known);
    blocks(p, known);
    let (mut at, mut touches) = (0, None);
    while at < p.statics.len() {
        let block = p.statics[at].ty == Type::Void;
        if block && whole(p, at, touches.get_or_insert_with(|| Touches::find(p))).is_some() {
            // One static less, and another function.
            touches = None;
        } else {
            at += 1;
        }
    }
}

/// `static { for (Entry e : ALL) { BY_NAME.put(e.name(), e); } }`: a block that does nothing but fill one
/// table is the function that makes it.
fn whole(p: &mut Closed, at: usize, touches: &Touches) -> Option<()> {
    let init = p.statics[at].init.as_ref()?;
    let ExprKind::Call { recv: None, args, .. } = &init.kind else { return None };
    let block = called(p, init).filter(|_| args.is_empty())?;
    let body = p.methods.get(&block)?.body.clone()?;
    // The table that it changes, and nothing else that has a name.
    let mut tables: Vec<Name> = Vec::new();
    let mut ends = false;
    let mut see = |e: &Expr| {
        let changed = match &e.kind {
            ExprKind::Op(op, args) if touches::changes(op) => touches::changed(op, args),
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Index { array, .. } => Some(&**array),
                ExprKind::Static { .. } => Some(&**target),
                _ => None,
            },
            _ => None,
        };
        if let Some(Expr { kind: ExprKind::Static { class, name }, .. }) = changed {
            tables.push((class.clone(), name.clone()));
        }
    };
    walk(&body, &mut see, &mut |s| ends |= matches!(s.kind, StmtKind::Return(_)));
    tables.dedup();
    let [table] = &tables[..] else { return None };
    let i = p.statics[..at].iter().position(|s| (&s.class, &s.name) == (&table.0, &table.1))?;
    let of = &p.statics[i];
    let new = of.init.clone().filter(|e| touches::fresh(e) && of.is_final && !ends)?;
    let seen =
        |e: &Expr| touches.touched(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }], table);
    if p.statics[i + 1..at].iter().filter_map(|s| s.init.as_ref()).any(seen) {
        return None;
    }
    let (name, ty, line) = (local_name(&table.1), of.ty.clone(), new.line);
    let mut filling = body;
    rewrite_stmts(&mut filling, &mut |e| {
        if matches!(&e.kind, ExprKind::Static { class, name } if *class == table.0 && *name == table.1) {
            e.kind = ExprKind::Local(name.clone());
        }
    });
    filling.insert(
        0,
        Stmt { line, kind: StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(new) } },
    );
    if touches.alters(p, &filling) || touches.touched(p, &filling, table) {
        return None;
    }
    let id = p.exprs;
    let back = Expr { id, ty: ty.clone(), line, kind: ExprKind::Local(name.clone()) };
    filling.push(Stmt { line, kind: StmtKind::Return(Some(back)) });
    let made = (block.0.clone(), format!("{name}/0"));
    if p.methods.contains_key(&made) {
        return None;
    }
    p.exprs += 1;
    let mut m = p.methods.remove(&block)?;
    (m.name, m.short, m.ret, m.body) = (made.1.clone(), name.clone(), ty, Some(filling));
    p.methods.insert(made.clone(), m);
    let mut call = p.statics[at].init.clone()?;
    call.ty = p.statics[i].ty.clone();
    if let ExprKind::Call { class, method, .. } = &mut call.kind {
        (*class, *method) = made;
    }
    // The table gets its value where the block was: what it is filled from can come before that.
    let mut of = p.statics[i].clone();
    of.init = Some(call);
    p.statics[at] = of;
    p.statics.remove(i);
    Some(())
}

/// What a local that stands for a static is called: `byName` for `BY_NAME`.
fn local_name(name: &str) -> String {
    if name.contains(char::is_lowercase) {
        return name.to_string();
    }
    let mut out = String::new();
    for (i, word) in name.split('_').filter(|w| !w.is_empty()).enumerate() {
        let low = word.to_lowercase();
        match i {
            0 => out.push_str(&low),
            _ => out.push_str(&(low[..1].to_uppercase() + &low[1..])),
        }
    }
    out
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
