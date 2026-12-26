//! Sorted maps and sets in the reversed order of what is in them, `new TreeMap<>(reverseOrder())`:
//! Rust's are in the natural order, and who walks one starts at its end. The first is then the last,
//! what is above is below, and `for (k, v) in &map` is `for (k, v) in map.iter().rev()`.

use crate::dissolve::Numbers;
use crate::infer::{Facts, Made, Shape};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// What an operation does with a map or a set that it is given.
enum Role {
    /// Its order makes no difference.
    Any,
    /// It goes over what is in it.
    Walks,
    /// It writes its text.
    Shows,
    Unknown,
}

/// The program with such maps and sets in their natural order, or `None` where it has none.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    let mut turned = Turned { f, roots: HashSet::new() };
    let mut others: HashSet<u32> = HashSet::new();
    let mut made = |e: &Expr| {
        let ExprKind::Op(name, args) = &e.kind else { return };
        let Some(t) = f.exprs.get(e.id as usize).copied().flatten() else { return };
        if !matches!(f.shape(t), Shape::Map | Shape::Set) {
            return;
        }
        let root = f.root(t.node);
        if matches!(name.as_str(), "map.new_tree_by" | "set.new_tree_by") && is_reversed(&args[0]) {
            turned.roots.insert(root);
        } else if [".new_", ".copy_", ".of", ".all_of", ".enum_"].iter().any(|n| name.contains(n)) {
            others.insert(root);
        }
    };
    each(p, &mut made);
    let only = |root: &u32| {
        let made = &f.nodes[*root as usize].made;
        !others.contains(root) && made.len() == 1 && made.contains(&Made::Tree)
    };
    turned.roots.retain(|r| only(r));
    if turned.roots.is_empty() {
        return None;
    }
    // What is asked of one in a way that is not known here leaves it as it is.
    let mut unknown: HashSet<u32> = HashSet::new();
    each(p, &mut |e| turned.look(e, &mut unknown));
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Let { init: Some(e), .. } | StmtKind::Return(Some(e)) | StmtKind::Yield(e) =
                &s.kind
                && let Some((root, true)) = turned.of(e)
            {
                unknown.insert(root);
            }
        });
    }
    turned.roots.retain(|r| !unknown.contains(r));
    if turned.roots.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    let turned = &turned;
    for m in out.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        rewrite_stmts(body, &mut |e| turned.expr(e, &mut numbers));
        crate::dissolve::each_stmt(body, &mut |s| {
            if let StmtKind::Each { over, .. } = &mut s.kind
                && turned.of(over).is_some_and(|(root, _)| turned.seen(root))
            {
                backwards(over, &mut numbers);
            }
        });
    }
    for s in &mut out.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut |e| turned.expr(e, &mut numbers)));
    }
    numbers.give_back(&mut out);
    out.settle();
    Some(out)
}

fn each(p: &Closed, f: &mut dyn FnMut(&Expr)) {
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |e| f(e), &mut |_| {});
    }
    for e in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(e, &mut |e| f(e), &mut |_| {});
    }
}

/// Whether the order is the natural one turned around.
fn is_reversed(by: &Expr) -> bool {
    match &by.kind {
        ExprKind::Op(name, args) => match name.as_str() {
            "cmp.reverse" => true,
            "cmp.reversed" => matches!(&args[0].kind, ExprKind::Op(n, _) if n == "cmp.natural"),
            _ => false,
        },
        ExprKind::Lambda { params, body, .. } => {
            let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = &body[..] else { return false };
            let (l, r) = match &e.kind {
                ExprKind::Op(name, args) if name == "compare" => (&args[0], &args[1]),
                ExprKind::Call { method, recv: Some(l), args, .. } if method == "compareTo/1" => {
                    (&**l, &args[0])
                }
                ExprKind::Binary { op: BinOp::Sub, l, r } if e.ty == Type::I32 => (&**l, &**r),
                _ => return false,
            };
            let is = |e: &Expr, p: &Param| {
                let mut e = e;
                // One that takes a part of a number away has the same for some that are not the same.
                while let ExprKind::Cast(inner) = &e.kind
                    && (!inner.ty.is_prim() || inner.ty == e.ty)
                {
                    e = inner;
                }
                matches!(&e.kind, ExprKind::Local(n) if *n == p.name)
            };
            is(l, &params[1]) && is(r, &params[0])
        }
        _ => false,
    }
}

/// The operation that does the same in the other direction.
fn other_way(name: &str) -> Option<String> {
    let (of, what) = name.split_once('.')?;
    if !matches!(of, "map" | "set") {
        return None;
    }
    let turned = match what.split_once('_').map_or((what, ""), |(a, b)| (a, b)) {
        ("first", rest) => ("last", rest),
        ("last", rest) => ("first", rest),
        ("floor", rest) => ("ceiling", rest),
        ("ceiling", rest) => ("floor", rest),
        ("lower", rest) => ("higher", rest),
        ("higher", rest) => ("lower", rest),
        ("poll", "first") => ("poll", "last"),
        ("poll", "last") => ("poll", "first"),
        ("head", "") => ("tail", ""),
        ("tail", "") => ("head", ""),
        ("range", "") => ("range", ""),
        _ => return None,
    };
    let more = if turned.1.is_empty() { String::new() } else { format!("_{}", turned.1) };
    Some(format!("{of}.{}{more}", turned.0))
}

fn role(name: &str, at: usize, view: bool) -> Role {
    match (name, at) {
        (
            "len"
            | "is_empty"
            | "has"
            | "clear"
            | "remove_if"
            | "hash"
            | "equals"
            | "add_all"
            | "list.max"
            | "list.min"
            | "map.put"
            | "map.get"
            | "map.get_or"
            | "map.has"
            | "map.has_value"
            | "map.known"
            | "map.merge"
            | "map.compute"
            | "map.compute_if_absent"
            | "map.compute_if_present"
            | "map.put_if_absent"
            | "map.remove"
            | "map.remove_if"
            | "map.replace_all"
            | "map.put_all"
            | "set.add"
            | "set.remove"
            | "map.keys"
            | "map.values"
            | "map.entries",
            0,
        )
        | ("remove_all" | "retain_all" | "has_all" | "equals", _)
        | ("set.copy_hash" | "map.copy_hash" | "map.copy_concurrent", 0) => Role::Any,
        ("set.copy_tree", 0) if view => Role::Any,
        ("stream" | "iter" | "for_each" | "list.copy" | "set.copy_linked" | "to_array", 0)
        | ("add_all" | "str.join", 1) => Role::Walks,
        ("text" | "out.print" | "out.println" | "err.println", 0) | ("sb.push", 1) => Role::Shows,
        ("out.printf" | "str.format", 1..) => Role::Shows,
        _ if at == 0 && other_way(name).is_some() => Role::Any,
        _ => Role::Unknown,
    }
}

/// `list.reversed(things)`
fn backwards(things: &mut Expr, numbers: &mut Numbers) {
    let element = match &things.ty {
        Type::Set(e) | Type::List(e) => e.clone(),
        _ => return,
    };
    let line = things.line;
    let new = Expr { id: numbers.id(), ty: Type::List(element), line, kind: ExprKind::Null };
    let old = std::mem::replace(things, new);
    things.kind = ExprKind::Op("list.reversed".into(), vec![old]);
}

struct Turned<'a> {
    f: &'a Facts,
    /// The maps and sets, by their nodes.
    roots: HashSet<u32>,
}

impl Turned<'_> {
    /// Which of them the expression is, and whether it is only what a map has in it.
    fn of(&self, e: &Expr) -> Option<(u32, bool)> {
        if let ExprKind::Op(name, args) = &e.kind
            && matches!(name.as_str(), "map.keys" | "map.values" | "map.entries")
        {
            return self.of(&args[0]).map(|(root, _)| (root, true));
        }
        let t = self.f.exprs.get(e.id as usize).copied().flatten()?;
        let root = self.f.root(t.node);
        (matches!(self.f.shape(t), Shape::Map | Shape::Set) && self.roots.contains(&root))
            .then_some((root, false))
    }

    /// Whether something can tell the order.
    fn seen(&self, root: u32) -> bool {
        self.f.nodes[root as usize].ordered
    }

    fn look(&self, e: &Expr, unknown: &mut HashSet<u32>) {
        let of = |e: &Expr| self.of(e);
        match &e.kind {
            ExprKind::Op(name, args) => {
                for (i, a) in args.iter().enumerate() {
                    if let Some((root, view)) = of(a)
                        && matches!(role(name, i, view), Role::Unknown)
                    {
                        unknown.insert(root);
                    }
                }
                // One that keeps its own order gets it from the other.
                if name == "map.put_all"
                    && let Some((root, _)) = of(&args[1])
                    && self.f.node(self.f.of(&args[0])).made.contains(&Made::Linked)
                {
                    unknown.insert(root);
                }
            }
            ExprKind::Concat(_) => {}
            // What a map has in it, handed on.
            _ => children(
                e,
                &mut |e| {
                    if let Some((root, true)) = of(e) {
                        unknown.insert(root);
                    }
                },
                &mut |_| {},
            ),
        }
    }

    fn expr(&self, e: &mut Expr, numbers: &mut Numbers) {
        match &mut e.kind {
            ExprKind::Op(name, _) => {
                if name.ends_with(".new_tree_by") && self.of(e).is_some() {
                    let ExprKind::Op(name, args) = &mut e.kind else { return };
                    args.clear();
                    *name = name.trim_end_matches("_by").to_string();
                    return;
                }
                let ExprKind::Op(name, args) = &mut e.kind else { return };
                let Some((_, view)) = args.iter().find_map(|a| self.of(a)) else { return };
                for (i, a) in args.iter_mut().enumerate() {
                    match role(name, i, view) {
                        Role::Walks if self.of(a).is_some_and(|(root, _)| self.seen(root)) => {
                            backwards(a, numbers);
                        }
                        Role::Shows => self.shown(a, numbers),
                        _ => {}
                    }
                }
                if !args.first().and_then(|a| self.of(a)).is_some_and(|(_, view)| !view) {
                    return;
                }
                if name == "map.for_each" {
                    self.each_entry(e, numbers);
                } else if let Some(other) = other_way(name) {
                    let mut flag = |b: bool, line: u32| Expr {
                        id: numbers.id(),
                        ty: Type::Bool,
                        line,
                        kind: ExprKind::Bool(b),
                    };
                    let line = args[0].line;
                    match (&name[4..], args.len()) {
                        // `headMap(to)` is without `to`, and `tailMap(from)` with it.
                        ("head", 2) => args.push(flag(false, line)),
                        ("tail", 2) => args.push(flag(true, line)),
                        ("range", 3) => {
                            let from = args.remove(1);
                            args.extend([flag(false, line), from, flag(true, line)]);
                        }
                        ("range", 5) => {
                            args.swap(1, 3);
                            args.swap(2, 4);
                        }
                        _ => {}
                    }
                    *name = other;
                }
            }
            ExprKind::Concat(parts) => {
                parts.iter_mut().for_each(|part| self.shown(part, numbers));
            }
            _ => {}
        }
    }

    /// Something whose text is written.
    fn shown(&self, e: &mut Expr, numbers: &mut Numbers) {
        match self.of(e) {
            Some((root, _)) if !self.seen(root) => {}
            Some((_, false)) => text_of(e, numbers),
            Some(_) => backwards(e, numbers),
            None => {}
        }
    }

    /// `map.forEach((k, v) -> ..)`
    fn each_entry(&self, e: &mut Expr, numbers: &mut Numbers) {
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        let Type::Map(k, v) = args[0].ty.clone() else { return };
        let ExprKind::Lambda { params, body, .. } = &mut args[1].kind else { return };
        let entry = Param { name: numbers.name("entry"), ty: Type::Entry(k, v) };
        rewrite_stmts(body, &mut |e| {
            let ExprKind::Local(n) = &e.kind else { return };
            let Some(i) = params.iter().position(|p| p.name == *n) else { return };
            let name = if i == 0 { "entry.key" } else { "entry.value" };
            let of = Expr {
                id: numbers.id(),
                ty: entry.ty.clone(),
                line: e.line,
                kind: ExprKind::Local(entry.name.clone()),
            };
            e.kind = ExprKind::Op(name.into(), vec![of]);
        });
        *params = vec![entry];
        *name = "for_each".into();
        args[1].ty = Type::Fn(vec![params[0].ty.clone()], Box::new(Type::Void));
        entries(&mut args[0], numbers);
    }
}

/// The entries of the map, from the last to the first.
fn entries(map: &mut Expr, numbers: &mut Numbers) {
    let Type::Map(k, v) = map.ty.clone() else { return };
    let ty = Type::Set(Box::new(Type::Entry(k, v)));
    let line = map.line;
    let new = Expr { id: numbers.id(), ty, line, kind: ExprKind::Null };
    let old = std::mem::replace(map, new);
    map.kind = ExprKind::Op("map.entries".into(), vec![old]);
    backwards(map, numbers);
}

/// The text of the map or the set, from the last to the first: `text(map, true)`.
fn text_of(things: &mut Expr, numbers: &mut Numbers) {
    let mut e = |ty: Type, kind: ExprKind| Expr { id: numbers.id(), ty, line: things.line, kind };
    let back = e(Type::Bool, ExprKind::Bool(true));
    let new = e(Type::Str, ExprKind::Null);
    let old = std::mem::replace(things, new);
    things.kind = ExprKind::Op("text".into(), vec![old, back]);
}
