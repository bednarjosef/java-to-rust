//! Collections that are walked by hand become loops over them, a removal on the way becomes
//! `remove_if`, and a stream that only waits in a local for its one use is written where it is used.

use crate::ir::*;
use crate::specialize::Closed;

pub fn walks(p: &mut Closed) {
    for m in p.methods.values_mut() {
        if let Some(body) = &mut m.body {
            let readers = m.params.iter().filter(|p| is_lines(&p.ty));
            let given: Vec<String> = readers.map(|p| p.name.clone()).collect();
            stmts(body, &given);
            rewrite_stmts(body, &mut parts);
            loops(body);
        }
    }
}

/// `scores.forEach((name, score) -> ..);` is a loop over what is in the collection.
pub fn loops(body: &mut [Stmt]) {
    for s in body {
        if let StmtKind::Expr(e) = &mut s.kind
            && let Some(kind) = as_loop(e)
        {
            s.kind = kind;
        }
        own_bodies(s, &mut |b| loops(b));
        inner_bodies(s, &mut |b| loops(b));
    }
}

fn as_loop(e: &mut Expr) -> Option<StmtKind> {
    let ExprKind::Op(op, args) = &mut e.kind else { return None };
    let entries = op == "map.for_each";
    if !entries && !(op == "for_each" && matches!(args[0].ty, Type::List(_) | Type::Set(_) | Type::Deque(_)))
    {
        return None;
    }
    let ExprKind::Lambda { params, body, method: None } = &mut args[1].kind else { return None };
    let mut body = std::mem::take(body);
    let mut inside = false;
    goes_on(&mut body, false, &mut inside);
    let label = inside.then(|| "each".to_string());
    let line = e.line;
    if !entries {
        let Param { name, ty } = params.remove(0);
        return Some(StmtKind::Each { label, name, ty, over: args.remove(0), body });
    }
    let name = format!("entry#{}", params[0].name.replace('#', "_"));
    let ty = Type::Entry(Box::new(params[0].ty.clone()), Box::new(params[1].ty.clone()));
    let make = |ty: Type, kind: ExprKind| Expr { id: 0, ty, line, kind };
    let parts = params.drain(..).zip(["entry.key", "entry.value"]).filter(|(p, _)| uses(&body, &p.name) > 0);
    let parts: Vec<Stmt> = parts
        .map(|(p, op)| {
            let entry = make(ty.clone(), ExprKind::Local(name.clone()));
            let init = make(p.ty.clone(), ExprKind::Op(op.into(), vec![entry]));
            Stmt { line, kind: StmtKind::Let { name: p.name, ty: p.ty, init: Some(init) } }
        })
        .collect();
    let over =
        make(Type::Set(Box::new(ty.clone())), ExprKind::Op("map.entries".into(), vec![args.remove(0)]));
    Some(StmtKind::Each { label, name, ty, over, body: parts.into_iter().chain(body).collect() })
}

/// The function that is left goes on with the next element. `within`: in a loop of its own.
fn goes_on(body: &mut [Stmt], within: bool, inside: &mut bool) {
    for s in body {
        if matches!(s.kind, StmtKind::Return(_)) {
            *inside |= within;
            s.kind = StmtKind::Continue(within.then(|| "each".to_string()));
        }
        let within = within || matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. });
        own_bodies(s, &mut |b| goes_on(b, within, inside));
        own_exprs(s, &mut |e| in_arms(e, within, inside));
    }
}

/// The same for the arms of a `match`; a function in the function returns for itself.
fn in_arms(e: &mut Expr, within: bool, inside: &mut bool) {
    if matches!(e.kind, ExprKind::Lambda { .. }) {
        return;
    }
    let inside = std::cell::RefCell::new(inside);
    children_mut(e, &mut |e| in_arms(e, within, &mut inside.borrow_mut()), &mut |b| {
        goes_on(b, within, &mut inside.borrow_mut())
    });
}

/// A function over a map's entries that only looks at their keys and values takes those, and one
/// for all that an iterator still has takes what the iterator is over.
fn parts(e: &mut Expr) {
    let ExprKind::Op(op, args) = &mut e.kind else { return };
    if op == "iter.for_each"
        && let ExprKind::Op(from, inner) = &mut args[0].kind
        && from == "iter"
    {
        args[0] = inner.remove(0);
        *op = "for_each".into();
    }
    if op != "for_each" && op != "remove_if" {
        return;
    }
    let ExprKind::Op(view, map) = &args[0].kind else { return };
    let Type::Set(entry) = &args[0].ty else { return };
    let (Type::Entry(k, v), true) = (&**entry, view == "map.entries") else { return };
    let ExprKind::Lambda { params, body, method: None } = &args[1].kind else { return };
    let name = params[0].name.clone();
    let mut read = 0;
    walk(
        body,
        &mut |e| {
            let ExprKind::Op(op, of) = &e.kind else { return };
            read += usize::from((op == "entry.key" || op == "entry.value") && is_local(&of[0], &name));
        },
        &mut |_| {},
    );
    if read != uses(body, &name) {
        return;
    }
    let part = |what: &str| format!("{what}#{}", name.replace('#', "_"));
    let mut body = body.clone();
    rewrite_stmts(&mut body, &mut |e| {
        if let ExprKind::Op(op, of) = &e.kind
            && (op == "entry.key" || op == "entry.value")
            && is_local(&of[0], &name)
        {
            e.kind = ExprKind::Local(part(&op[6..]));
        }
    });
    let params = vec![
        Param { name: part("key"), ty: (**k).clone() },
        Param { name: part("value"), ty: (**v).clone() },
    ];
    let result = if op == "for_each" { Type::Void } else { Type::Bool };
    let function = Expr {
        ty: Type::Fn(vec![(**k).clone(), (**v).clone()], Box::new(result)),
        kind: ExprKind::Lambda { params, body, method: None },
        ..args[1].clone()
    };
    *op = format!("map.{op}");
    *args = vec![map[0].clone(), function];
}

/// `given`: the names from outside that nothing uses after the statements.
fn stmts(body: &mut Vec<Stmt>, given: &[String]) {
    let mut i = 0;
    while i < body.len() {
        let mut readers: Vec<String> = body[..i]
            .iter()
            .filter_map(|s| match &s.kind {
                StmtKind::Let { name, ty, .. } if is_lines(ty) => Some(name.clone()),
                _ => None,
            })
            .chain(given.iter().cloned())
            .collect();
        readers.retain(|r| uses(&body[i + 1..], r) == 0);
        nested(&mut body[i], &readers);
        if lines(body, i, given) {
            continue;
        }
        if i + 1 < body.len() {
            if let Some((s, at)) = first_and_more(body, i) {
                body[i + 1] = s;
                body.drain(at..=i);
                i = at;
                continue;
            }
            let to = beside(body, i);
            if let Some(s) = looped(&body[i], &body[to], &body[to + 1..]) {
                body[to] = s;
                body.remove(i);
                continue;
            }
            let mut after = body.split_off(i + 1);
            name_later(&body[i], &mut after);
            body.append(&mut after);
            if waits(&body[i], &body[i + 1..]) {
                let StmtKind::Let { name, init: Some(stream), .. } = body.remove(i).kind else {
                    unreachable!("just looked at")
                };
                let mut stream = Some(stream);
                rewrite_stmts(body, &mut |e| {
                    if is_local(e, &name)
                        && let Some(stream) = stream.take()
                    {
                        *e = stream;
                    }
                });
                // What it was made of can be such a local, too.
                i = i.saturating_sub(1);
                continue;
            }
        }
        i += 1;
    }
    // A block that held a walk's iterator holds nothing but the loop now.
    for s in body {
        if let StmtKind::Block(inner) = &mut s.kind
            && let [Stmt { kind: StmtKind::Each { .. }, .. }] = &inner[..]
        {
            *s = inner.remove(0);
        }
    }
}

fn is_lines(ty: &Type) -> bool {
    matches!(ty, Type::Lib(name) if name == "Lines")
}

/// `given`: as for `stmts`.
fn nested(s: &mut Stmt, given: &[String]) {
    match &mut s.kind {
        StmtKind::If { c, t, e } => {
            lambdas(c);
            stmts(t, given);
            stmts(e, given);
        }
        StmtKind::Loop { cond, update, body, .. } => {
            if let Some(c) = cond {
                lambdas(c);
            }
            stmts(update, &[]);
            stmts(body, &[]);
        }
        StmtKind::Each { over, body, .. } => {
            lambdas(over);
            stmts(body, &[]);
        }
        StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => stmts(b, given),
        StmtKind::Try { body, catches, last, .. } => {
            stmts(body, given);
            catches.iter_mut().for_each(|c| stmts(&mut c.body, &[]));
            stmts(last, &[]);
        }
        StmtKind::Let { init: Some(e), .. }
        | StmtKind::Expr(e)
        | StmtKind::Return(Some(e))
        | StmtKind::Throw(e)
        | StmtKind::Yield(e) => lambdas(e),
        _ => {}
    }
}

fn lambdas(e: &mut Expr) {
    children_mut(e, &mut lambdas, &mut |body| stmts(body, &[]));
}

fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

fn uses(body: &[Stmt], name: &str) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(is_local(e, name)), &mut |_| {});
    n
}

/// Whether the statement keeps a stream that only one later statement uses, once and at once. It runs there,
/// also in Java: what its functions do shows only then, and what it goes through is as it is by then.
fn waits(s: &Stmt, rest: &[Stmt]) -> bool {
    let StmtKind::Let { name, init: Some(init), .. } = &s.kind else { return false };
    let streams = match &init.kind {
        ExprKind::Op(op, _) if op == "lines.of" => true,
        ExprKind::Op(op, _) => {
            matches!(&init.ty, Type::Stream(_)) && (op.contains("stream") || op == "fs.list")
        }
        _ => false,
    };
    streams && uses(rest, name) == 1 && {
        let at = rest.iter().position(|s| uses(std::slice::from_ref(s), name) > 0).expect("it has a use");
        if at > 0 && !same_later(init, &rest[..at]) {
            return false;
        }
        let first = match &rest[at].kind {
            StmtKind::Let { init: Some(e), .. }
            | StmtKind::Expr(e)
            | StmtKind::Return(Some(e))
            | StmtKind::Yield(e)
            | StmtKind::If { c: e, .. }
            | StmtKind::Each { over: e, .. } => e,
            _ => return false,
        };
        direct(first, name)
    }
}

/// Whether a stream that is made after the statements goes through the same as one that is made before them,
/// as it is by then.
fn same_later(e: &Expr, body: &[Stmt]) -> bool {
    match &e.kind {
        ExprKind::Op(_, args) if matches!(e.ty, Type::Stream(_)) => args.iter().all(|a| same_later(a, body)),
        ExprKind::Items(args) => args.iter().all(|a| same_later(a, body)),
        // It asks for things when it runs.
        ExprKind::Lambda { .. } => true,
        ExprKind::Str(_) | ExprKind::Char(_) | ExprKind::Float(_) | ExprKind::Bool(_) => true,
        _ => crate::fill::stays(e, body),
    }
}

/// `while (line = reader.next()) != null { .. }`, and the same as a `for`, go over the lines that
/// are left. A reader of a text that nothing holds gets a local for the text.
fn lines(body: &mut Vec<Stmt>, i: usize, given: &[String]) -> bool {
    if let StmtKind::Let { name, init: Some(Expr { kind: ExprKind::Op(op, args), .. }), .. } =
        &mut body[i].kind
        && op == "lines.of"
        && matches!(&args[0].kind, ExprKind::Op(made, _) if made != "resource" && made != "str.trim")
    {
        let text = Expr { kind: ExprKind::Local(format!("content#{name}")), ..args[0].clone() };
        let init = Some(std::mem::replace(&mut args[0], text));
        let kind = StmtKind::Let { name: format!("content#{name}"), ty: Type::Str, init };
        let line = body[i].line;
        body.insert(i, Stmt { line, kind });
        return false;
    }
    let StmtKind::Loop { label, cond: Some(cond), update, body: inside, after: false } = &body[i].kind else {
        return false;
    };
    let ExprKind::Binary { op: BinOp::Ne, l, r } = &cond.kind else { return false };
    if !matches!(r.kind, ExprKind::Null) {
        return false;
    }
    let read = |e: &Expr| match &e.kind {
        ExprKind::Op(op, args) if op == "lines.next" => match &args[0].kind {
            ExprKind::Local(reader) => Some((reader.clone(), args[0].clone())),
            _ => None,
        },
        _ => None,
    };
    let assigned = |e: &Expr| match &e.kind {
        ExprKind::Assign { target, value } => match &target.kind {
            ExprKind::Local(line) => read(value).map(|r| (line.clone(), r)),
            _ => None,
        },
        _ => None,
    };
    let declared = |name: &str| {
        body[..i].iter().rposition(|s| matches!(&s.kind, StmtKind::Let { name: n, .. } if n == name))
    };
    let (line, (reader, lines), at) = match (&l.kind, &update[..]) {
        (ExprKind::Assign { .. }, []) => {
            let Some((line, from)) = assigned(l) else { return false };
            let Some(at) = declared(&line) else { return false };
            if !matches!(&body[at].kind, StmtKind::Let { init: None, .. }) || uses(&body[at..i], &line) > 0 {
                return false;
            }
            (line, from, at)
        }
        (ExprKind::Local(line), [Stmt { kind: StmtKind::Expr(next), .. }]) if i > 0 => {
            let Some((to, from)) = assigned(next) else { return false };
            let first = match &body[i - 1].kind {
                StmtKind::Let { name, init: Some(e), .. } if name == line => read(e),
                _ => None,
            };
            if to != *line || first.is_none_or(|f| f.0 != from.0) {
                return false;
            }
            (to, from, i - 1)
        }
        _ => return false,
    };
    if uses(inside, &reader) > 0 || uses(&body[i + 1..], &line) > 0 {
        return false;
    }
    let last = uses(&body[i + 1..], &reader) == 0 && (given.contains(&reader) || declared(&reader).is_some());
    let over = Expr {
        ty: Type::List(Box::new(Type::Str)),
        kind: ExprKind::Op(if last { "lines.all" } else { "lines.rest" }.into(), vec![lines]),
        ..cond.clone()
    };
    let each = StmtKind::Each { label: label.clone(), name: line, ty: Type::Str, over, body: inside.clone() };
    body[i].kind = each;
    body.remove(at);
    true
}

/// Whether the local is read when the expression is, and not later, by a function in it.
fn direct(e: &Expr, name: &str) -> bool {
    if is_local(e, name) {
        return true;
    }
    if matches!(e.kind, ExprKind::Lambda { .. }) {
        return false;
    }
    let mut found = false;
    children(e, &mut |e| found |= direct(e, name), &mut |_| {});
    found
}

fn on<'a>(e: &'a Expr, op: &str, name: &str) -> Option<&'a Expr> {
    match &e.kind {
        ExprKind::Op(o, args) if o == op && args.first().is_some_and(|a| is_local(a, name)) => Some(e),
        ExprKind::Cast(e) => on(e, op, name),
        _ => None,
    }
}

/// Where the loop is that goes with the iterator that the statement at `i` makes: only locals that
/// start with something plain are between the two.
fn beside(body: &[Stmt], i: usize) -> usize {
    let StmtKind::Let { name, init: Some(Expr { kind: ExprKind::Op(op, _), .. }), .. } = &body[i].kind else {
        return i + 1;
    };
    let plain = |s: &Stmt| {
        uses(std::slice::from_ref(s), name) == 0
            && matches!(&s.kind, StmtKind::Let { init, .. } if init.as_ref().is_none_or(crate::infer::pure))
    };
    let after = body[i + 1..].iter().take_while(|s| op == "iter" && plain(s)).count();
    if i + 1 + after < body.len() { i + 1 + after } else { i + 1 }
}

/// `it = xs.iter(); while (it.has_next()) { x = it.next(); .. }`
fn looped(first: &Stmt, second: &Stmt, rest: &[Stmt]) -> Option<Stmt> {
    let StmtKind::Let { name: it, init: Some(Expr { kind: ExprKind::Op(op, args), .. }), .. } = &first.kind
    else {
        return None;
    };
    let StmtKind::Loop { label, cond: Some(cond), update, body, after: false } = &second.kind else {
        return None;
    };
    if op != "iter" || !update.is_empty() || uses(rest, it) > 0 || on(cond, "iter.has_next", it).is_none() {
        return None;
    }
    let named = named_first(body, it, format!("{}#{}", one_of(&args[0]), it.replace('#', "_")));
    let body = named.as_ref().unwrap_or(body);
    let (Stmt { kind: StmtKind::Let { name, ty, init: Some(next) }, .. }, inside) = body.split_first()?
    else {
        return None;
    };
    on(next, "iter.next", it)?;
    let each = |kind| Some(Stmt { line: second.line, kind });
    match uses(inside, it) {
        0 => each(StmtKind::Each {
            label: label.clone(),
            name: name.clone(),
            ty: ty.clone(),
            over: args[0].clone(),
            body: inside.to_vec(),
        }),
        1 if label.is_none() => {
            let remove = removal(name, ty, &args[0], inside, it)?;
            each(StmtKind::Expr(remove))
        }
        _ => None,
    }
}

/// Loops that go on with an iterator that has given something before.
fn name_later(made: &Stmt, after: &mut Vec<Stmt>) {
    let StmtKind::Let { name: it, init: Some(Expr { kind: ExprKind::Op(op, args), .. }), .. } = &made.kind
    else {
        return;
    };
    if op != "iter" {
        return;
    }
    let mut at = 0;
    crate::unrelated::every(after, &mut |s| {
        if let StmtKind::Loop { cond: Some(cond), update, body, after: false, .. } = &mut s.kind
            && update.is_empty()
            && on(cond, "iter.has_next", it).is_some()
        {
            let name = format!("{}#{}_{at}", one_of(&args[0]), it.replace('#', "_"));
            if let Some(named) = named_first(body, it, name) {
                *body = named;
                at += 1;
            }
        }
    });
}

/// `if (it.hasNext()) { use(it.next()); while (it.hasNext()) { between(); use(it.next()); } }` is a
/// loop over all elements with something between them. With it goes another iterator that is asked for
/// one element each time. The loop, and where the first of its iterators is made.
fn first_and_more(body: &[Stmt], at: usize) -> Option<(Stmt, usize)> {
    let made = |s: &Stmt| match &s.kind {
        StmtKind::Let { name, init: Some(Expr { kind: ExprKind::Op(op, args), .. }), .. }
            if op == "iter" && matches!(args[0].ty, Type::List(_)) =>
        {
            Some((name.clone(), args[0].clone()))
        }
        _ => None,
    };
    let StmtKind::If { c, t, e } = &body[at + 1].kind else { return None };
    let (
        Stmt {
            kind: StmtKind::Loop { label: None, cond: Some(cond), update, body: more, after: false }, ..
        },
        first,
    ) = t.split_last()?
    else {
        return None;
    };
    if !e.is_empty() || !update.is_empty() || first.is_empty() || more.len() <= first.len() {
        return None;
    }
    let (between, again) = more.split_at(more.len() - first.len());
    let from = (0..=at).rev().take_while(|i| made(&body[*i]).is_some()).last()?;
    let its: Vec<(String, Expr)> = body[from..=at].iter().filter_map(made).collect();
    let (it, list) = its.iter().find(|(it, _)| on(c, "iter.has_next", it).is_some())?;
    // Each of them gives one element for each turn, and nothing jumps over that.
    let mut jumps = false;
    walk(more, &mut |_| {}, &mut |s| {
        jumps |= matches!(s.kind, StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Loop { .. })
            || matches!(s.kind, StmtKind::Return(_) | StmtKind::Each { .. });
    });
    let once = |it: &str| {
        uses(first, it) == 1
            && uses(between, it) == 0
            && uses(again, it) == 1
            && uses(&body[at + 2..], it) == 0
    };
    if jumps
        || on(cond, "iter.has_next", it).is_none()
        || uses(&body[from..=at], it) > 0
        || !its.iter().all(|(it, _)| once(it) && given_first(first, it))
        || shape(first) != shape(again)
    {
        return None;
    }
    let line = body[at + 1].line;
    let make = |ty: Type, kind: ExprKind| Expr { id: 0, ty, line, kind };
    let i = || make(Type::I32, ExprKind::Local(format!("i#{}", it.replace('#', "_"))));
    let ExprKind::Local(counter) = i().kind else { return None };
    let mut rest = first.to_vec();
    let mut lets = Vec::new();
    for (it, list) in &its {
        let Type::List(of) = &list.ty else { return None };
        let name = format!("{}#{}", one_of(list), it.replace('#', "_"));
        let get = make((**of).clone(), ExprKind::Op("list.get".into(), vec![list.clone(), i()]));
        rewrite_stmts(&mut rest, &mut |e| {
            if on(e, "iter.next", it).is_some() && matches!(e.kind, ExprKind::Op(..)) {
                e.kind = ExprKind::Local(name.clone());
            }
        });
        // `T x = it.next();` has the name for it.
        let own = rest.iter().position(|s| {
            matches!(&s.kind, StmtKind::Let { init: Some(e), ty, .. } if is_local(e, &name) && *ty == **of)
        });
        let name = match own.map(|n| rest.remove(n).kind) {
            Some(StmtKind::Let { name, .. }) => name,
            _ => name,
        };
        lets.push(Stmt { line, kind: StmtKind::Let { name, ty: (**of).clone(), init: Some(get) } });
    }
    let zero = || make(Type::I32, ExprKind::Int(0));
    let later = make(Type::Bool, ExprKind::Binary { op: BinOp::Gt, l: Box::new(i()), r: Box::new(zero()) });
    lets.push(Stmt { line, kind: StmtKind::If { c: later, t: between.to_vec(), e: Vec::new() } });
    lets.append(&mut rest);
    let length = make(Type::I32, ExprKind::Op("len".into(), vec![list.clone()]));
    let more = make(Type::Bool, ExprKind::Binary { op: BinOp::Lt, l: Box::new(i()), r: Box::new(length) });
    let one = Box::new(make(Type::I32, ExprKind::Int(1)));
    let next =
        ExprKind::Update { target: Box::new(i()), op: BinOp::Add, value: one, at: Type::I32, post: true };
    let next = Stmt { line, kind: StmtKind::Expr(make(Type::I32, next)) };
    let start = StmtKind::Let { name: counter, ty: Type::I32, init: Some(zero()) };
    let turns =
        StmtKind::Loop { label: None, cond: Some(more), update: vec![next], body: lets, after: false };
    let whole = StmtKind::Block(vec![Stmt { line, kind: start }, Stmt { line, kind: turns }]);
    Some((Stmt { line, kind: whole }, from))
}

/// What to call an element of the list: `name` for `names`.
fn one_of(list: &Expr) -> &str {
    let name = match &list.kind {
        ExprKind::Local(n) | ExprKind::Field { name: n, .. } | ExprKind::Static { name: n, .. } => n,
        _ => return "item",
    };
    let one = name.split('#').next().and_then(|n| n.strip_suffix('s'));
    one.filter(|n| n.len() > 1 && !n.ends_with(['s', 'e'])).unwrap_or(match name.strip_suffix("es") {
        Some(_) if name.len() > 3 => &name[..name.len() - 1],
        _ => "item",
    })
}

/// Whether the next element is asked for in a statement that runs in any case.
fn given_first(body: &[Stmt], it: &str) -> bool {
    body.iter().any(|s| {
        let of = match &s.kind {
            StmtKind::Let { init: Some(e), .. } | StmtKind::Expr(e) => e,
            _ => return false,
        };
        let mut unsure = false;
        walk_expr(
            of,
            &mut |e| {
                let inner = match &e.kind {
                    ExprKind::Cond { .. } | ExprKind::Logic { .. } => e,
                    ExprKind::Lambda { .. } | ExprKind::Match { .. } => e,
                    _ => return,
                };
                unsure |= !matches!(inner.kind, ExprKind::Local(_)) && direct_in(inner, it);
            },
            &mut |_| {},
        );
        uses(std::slice::from_ref(s), it) == 1 && !unsure
    })
}

fn direct_in(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= is_local(x, name), &mut |_| {});
    found
}

/// The statements without what tells one copy of them from another.
fn shape(body: &[Stmt]) -> String {
    let mut body = body.to_vec();
    let names = crate::specialize::declared(&body);
    let new = |(i, n): (usize, String)| (n, ExprKind::Local(format!("local {i}")));
    crate::specialize::rename(&mut body, &names.into_iter().enumerate().map(new).collect());
    rewrite_stmts(&mut body, &mut |e| (e.id, e.line) = (0, 0));
    crate::unrelated::every(&mut body, &mut |s| s.line = 0);
    format!("{body:?}")
}

/// `while (it.hasNext()) use(it.next());` with a name for what the iterator gives.
fn named_first(body: &[Stmt], it: &str, name: String) -> Option<Vec<Stmt>> {
    /// The one place in the expression that is always worked out, and gives the next one.
    fn next<'e>(e: &'e mut Expr, it: &str) -> Option<&'e mut Expr> {
        if matches!(&e.kind, ExprKind::Op(op, args) if op == "iter.next" && is_local(&args[0], it)) {
            return Some(e);
        }
        // What follows a test may not be.
        let sure = match &e.kind {
            ExprKind::Lambda { .. } | ExprKind::Match { .. } => 0,
            ExprKind::Cond { .. } | ExprKind::Logic { .. } => 1,
            _ => usize::MAX,
        };
        let mut parts: Vec<*mut Expr> = Vec::new();
        children_mut(e, &mut |e| parts.push(e), &mut |_| {});
        // SAFETY: the parts are apart from one another, and `e` is not used any more.
        parts.into_iter().take(sure).find_map(|part| next(unsafe { &mut *part }, it))
    }
    if uses(body, it) != 1 {
        return None;
    }
    let at = body.iter().position(|s| uses(std::slice::from_ref(s), it) > 0)?;
    let mut leaves = false;
    walk(&body[..at], &mut |_| {}, &mut |s| {
        leaves |= matches!(
            s.kind,
            StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Throw(_)
        );
    });
    let mut out = body.to_vec();
    let first = match &mut out[at].kind {
        StmtKind::Let { init: Some(e), .. }
            if !matches!(&e.kind, ExprKind::Op(op, _) if op == "iter.next") || at > 0 =>
        {
            e
        }
        StmtKind::Expr(e) | StmtKind::Return(Some(e)) | StmtKind::Throw(e) | StmtKind::If { c: e, .. } => e,
        StmtKind::Each { over: e, .. } => e,
        _ => return None,
    };
    let found = next(first, it).filter(|_| !leaves)?;
    let line = found.line;
    let local = Expr { kind: ExprKind::Local(name.clone()), ..found.clone() };
    let init = std::mem::replace(found, local);
    out.insert(0, Stmt { line, kind: StmtKind::Let { name, ty: init.ty.clone(), init: Some(init) } });
    Some(out)
}

/// `if (c) { ..; it.remove(); }` as the whole body: what `c` is true for goes.
fn removal(name: &str, ty: &Type, over: &Expr, body: &[Stmt], it: &str) -> Option<Expr> {
    let [Stmt { kind: StmtKind::If { c, t, e }, line }] = body else { return None };
    let (Stmt { kind: StmtKind::Expr(last), .. }, before) = t.split_last()? else { return None };
    if !e.is_empty() || on(last, "iter.remove", it).is_none() {
        return None;
    }
    let mut jumps = false;
    walk(before, &mut |_| {}, &mut |s| {
        jumps |= matches!(s.kind, StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_));
    });
    if jumps {
        return None;
    }
    let make = |ty, kind| Expr { id: 0, line: *line, ty, kind };
    let stmt = |kind| Stmt { line: *line, kind };
    let body = if before.is_empty() {
        vec![stmt(StmtKind::Return(Some(c.clone())))]
    } else {
        let mut gone = before.to_vec();
        gone.push(stmt(StmtKind::Return(Some(make(Type::Bool, ExprKind::Bool(true))))));
        vec![
            stmt(StmtKind::If { c: c.clone(), t: gone, e: Vec::new() }),
            stmt(StmtKind::Return(Some(make(Type::Bool, ExprKind::Bool(false))))),
        ]
    };
    let function = make(
        Type::Fn(vec![ty.clone()], Box::new(Type::Bool)),
        ExprKind::Lambda {
            params: vec![Param { name: name.to_string(), ty: ty.clone() }],
            body,
            method: None,
        },
    );
    Some(make(Type::Bool, ExprKind::Op("remove_if".into(), vec![over.clone(), function])))
}
