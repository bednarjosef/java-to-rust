//! Statements that do several things at once, as several statements: `rows[r] = columns[c] = true`
//! is two of them, and a text that gets one of two ends, one of which has to be put together, gets
//! it in one of two statements.

use crate::infer::pure;
use crate::ir::*;
use crate::specialize::Closed;

pub fn laid(p: &Closed, body: &mut Vec<Stmt>) {
    let mut out = Vec::with_capacity(body.len());
    for mut s in std::mem::take(body) {
        match &mut s.kind {
            StmtKind::If { t, e, .. } => {
                laid(p, t);
                laid(p, e);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => laid(p, body),
            StmtKind::Try { body, catches, last, .. } => {
                laid(p, body);
                catches.iter_mut().for_each(|c| laid(p, &mut c.body));
                laid(p, last);
            }
            _ => {}
        }
        inner_bodies(&mut s, &mut |b| laid(p, b));
        let several = match &s.kind {
            StmtKind::Expr(e) => assigned(p, e).or_else(|| one_of_two(e)),
            StmtKind::Let { name, ty, init: Some(e) } => kept(e).map(|(mut before, value)| {
                let kind = StmtKind::Let { name: name.clone(), ty: ty.clone(), init: Some(value) };
                before.push(Stmt { line: s.line, kind });
                before
            }),
            _ => None,
        };
        match several {
            Some(several) => out.extend(several),
            None => out.push(s),
        }
    }
    *body = out;
}

/// `a = b = c`: the places, the first first, and what they get.
fn chain(e: &Expr) -> Option<(Vec<&Expr>, &Expr)> {
    let (mut places, mut at) = (Vec::new(), e);
    loop {
        match &at.kind {
            ExprKind::Assign { target, value } => {
                places.push(&**target);
                at = value;
            }
            ExprKind::Cast(of) if of.ty.is_prim() && matches!(of.kind, ExprKind::Assign { .. }) => at = of,
            _ => break,
        }
    }
    (places.len() > 1).then_some((places, at))
}

/// `a = b = c` as `b = c` and `a = b`, or as `b = 0` and `a = 0`.
fn assigned(p: &Closed, e: &Expr) -> Option<Vec<Stmt>> {
    let (places, value) = chain(e)?;
    // Simple places read well as they are, each from the one before.
    if places.iter().all(|t| pure(t) || matches!(&t.kind, ExprKind::Local(_))) {
        return None;
    }
    // Where the places are found must not depend on what the others get, or on what the value does.
    let roots: Vec<&str> = places.iter().filter_map(|t| root(t)).collect();
    if roots.len() < places.len() || places.iter().any(|t| !settled(p, t, &roots, true)) {
        return None;
    }
    let same = match &value.kind {
        ExprKind::Local(n) => !places.iter().any(|t| matches!(&t.kind, ExprKind::Local(m) if m == n)),
        _ => constant(value),
    };
    let copied = places.iter().all(|t| t.ty.is_prim());
    if !same && (!copied || !quiet(value)) {
        return None;
    }
    let mut out = Vec::new();
    last_first(e, same, &mut out);
    // What does not depend on the others comes in the order it is written in.
    if same && places.iter().all(|t| t.ty == value.ty) {
        out.reverse();
    }
    Some(out)
}

/// `return x = f();` as what it does and what it gives, and `if (..) { ..; return x; } return x;` with
/// one end for both.
pub fn returns(body: &mut Vec<Stmt>) {
    crate::dissolve::each_list(body, &mut |list| {
        if let Some(Stmt { kind: StmtKind::Return(Some(e)), .. }) = list.last()
            && returned(e)
            && let Some(several) = given_back(e)
        {
            list.pop();
            list.extend(several);
        }
        // Both ways of the last choice end the same.
        if let Some(Stmt { kind: StmtKind::If { t, e, .. }, .. }) = list.last_mut()
            && let (Some(a), Some(b)) = (t.last(), e.last())
            && same_end(a, b)
        {
            t.pop();
            let end = e.pop();
            list.extend(end);
        } else if let [.., Stmt { kind: StmtKind::If { t, e, .. }, .. }, end] = &mut list[..]
            && e.is_empty()
            && t.len() > 1
            && same_end(&t[t.len() - 1], end)
        {
            t.pop();
        }
        // A choice that does nothing on its first way, on the other.
        if let [.., Stmt { kind: StmtKind::If { c, t, e }, .. }, _] = &mut list[..]
            && t.is_empty()
            && !e.is_empty()
        {
            std::mem::swap(t, e);
            *c = crate::tidy::not(c);
        }
    });
}

/// `return x;` twice.
fn same_end(a: &Stmt, b: &Stmt) -> bool {
    matches!((&a.kind, &b.kind), (StmtKind::Return(Some(a)), StmtKind::Return(Some(b)))
        if crate::fill::same(a, b))
}

/// Whether a `return` of the value assigns something first: `return memo[n] = f(n - 1) + f(n - 2)`.
fn returned(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Assign { .. } => true,
        ExprKind::Cast(e) => returned(e),
        ExprKind::Cond { t, e, .. } => returned(t) || returned(e),
        _ => false,
    }
}

/// `memo[n] = f(n)` and `return memo[n]`; for a choice, one of two such ends.
fn given_back(e: &Expr) -> Option<Vec<Stmt>> {
    let one = |kind| Stmt { line: e.line, kind };
    if let ExprKind::Cond { c, t, e: other } = &e.kind {
        let kind = StmtKind::If { c: (**c).clone(), t: given_back(t)?, e: given_back(other)? };
        return Some(vec![one(kind)]);
    }
    let (mut before, value) = kept(e).or_else(|| (!returned(e)).then(|| (Vec::new(), e.clone())))?;
    before.push(one(StmtKind::Return(Some(value))));
    Some(before)
}

/// `x = v` as the value of something: the assignment on its own, and `x`.
fn kept(e: &Expr) -> Option<(Vec<Stmt>, Expr)> {
    match &e.kind {
        ExprKind::Assign { target, value } if !returned(value) => {
            let mut names = Vec::new();
            walk_expr(
                target,
                &mut |x| names.extend(root(x).filter(|_| !matches!(x.kind, ExprKind::Index { .. }))),
                &mut |_| {},
            );
            let mut still = quiet(target) && !matches!(target.kind, ExprKind::Local(_));
            let mut see = |x: &Expr| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &x.kind {
                    still &= root(target).is_some_and(|n| !names.contains(&n));
                }
            };
            walk_expr(value, &mut see, &mut |_| {});
            let s = Stmt { line: e.line, kind: StmtKind::Expr(Expr { id: 0, ..e.clone() }) };
            still.then(|| (vec![s], (**target).clone()))
        }
        ExprKind::Cast(of) => {
            let (before, value) = kept(of)?;
            Some((before, Expr { kind: ExprKind::Cast(Box::new(value)), ..e.clone() }))
        }
        _ => None,
    }
}

/// The assignments in `e`, the last first, and what stands for its value once they are done.
/// `same`: the value itself does.
fn last_first(e: &Expr, same: bool, out: &mut Vec<Stmt>) -> Expr {
    match &e.kind {
        ExprKind::Assign { target, value } => {
            let value = last_first(value, same, out);
            let gives = if same { value.clone() } else { (**target).clone() };
            let kind = ExprKind::Assign { target: target.clone(), value: Box::new(value) };
            let e = Expr { id: 0, ty: target.ty.clone(), line: e.line, kind };
            out.push(Stmt { line: e.line, kind: StmtKind::Expr(e) });
            gives
        }
        ExprKind::Cast(of) if matches!(of.kind, ExprKind::Assign { .. }) => {
            Expr { kind: ExprKind::Cast(Box::new(last_first(of, same, out))), ..e.clone() }
        }
        _ => e.clone(),
    }
}

fn constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Char(_)
        | ExprKind::Null
        | ExprKind::Str(_)
        | ExprKind::Enum { .. } => true,
        ExprKind::Cast(of) | ExprKind::Unary { e: of, .. } => e.ty.is_prim() && constant(of),
        _ => false,
    }
}

/// Whether working out the value changes nothing.
fn quiet(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Index { array, index } => quiet(array) && quiet(index),
        ExprKind::Field { obj, .. } => quiet(obj),
        ExprKind::Binary { l, r, .. } => quiet(l) && quiet(r),
        ExprKind::Cast(e) | ExprKind::Unary { e, .. } => quiet(e),
        ExprKind::Cond { c, t, e } => quiet(c) && quiet(t) && quiet(e),
        ExprKind::Op(name, args) if name == "list.get" || name == "str.char_at" => args.iter().all(quiet),
        _ => pure(e),
    }
}

/// The name of the local or field that a place is in.
fn root(place: &Expr) -> Option<&str> {
    match &place.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::Field { name, .. } | ExprKind::Static { name, .. } => Some(name),
        ExprKind::Index { array, .. } => root(array),
        _ => None,
    }
}

/// Whether finding the place changes nothing, and gives the same once those under `roots` have
/// another value.
fn settled(p: &Closed, e: &Expr, roots: &[&str], place: bool) -> bool {
    match &e.kind {
        ExprKind::Index { array, index } => {
            settled(p, array, roots, place) && settled(p, index, roots, false)
        }
        ExprKind::Local(n) => place || !roots.contains(&n.as_str()),
        ExprKind::Field { obj, name, .. } => {
            (place || !roots.contains(&name.as_str())) && settled(p, obj, roots, false)
        }
        ExprKind::Static { name, .. } => place || !roots.contains(&name.as_str()),
        ExprKind::This | ExprKind::Int(_) | ExprKind::Char(_) => true,
        ExprKind::Binary { l, r, .. } => settled(p, l, roots, false) && settled(p, r, roots, false),
        ExprKind::Cast(e) | ExprKind::Unary { e, .. } => settled(p, e, roots, false),
        ExprKind::Call { class, method, recv: None, args, .. } => {
            let targets = p.targets(class, method);
            let plain = |(_, owner): &(String, String)| {
                let m = &p.methods[&(owner.clone(), method.clone())];
                matches!(m.body.as_deref(), Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) if reckons(e))
            };
            !targets.is_empty()
                && targets.iter().all(plain)
                && args.iter().all(|a| settled(p, a, roots, false))
        }
        _ => false,
    }
}

/// Whether the value is worked out from locals and constants alone.
fn reckons(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::Int(_) | ExprKind::Char(_) | ExprKind::Bool(_) => true,
        ExprKind::Binary { l, r, .. } => reckons(l) && reckons(r),
        ExprKind::Cast(e) | ExprKind::Unary { e, .. } => e.ty.is_prim() && reckons(e),
        _ => false,
    }
}

/// `out.append(empty ? "." : String.valueOf(n))` puts together a text only to copy it.
fn one_of_two(e: &Expr) -> Option<Vec<Stmt>> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let at = match (name.as_str(), args.len()) {
        ("sb.push", 2) if matches!(args[0].kind, ExprKind::Local(_)) => 1,
        ("out.print" | "out.println", 1) => 0,
        _ => return None,
    };
    let ExprKind::Cond { c, t, e: other } = &args[at].kind else { return None };
    let made = |e: &Expr| {
        matches!(&e.kind, ExprKind::Concat(_))
            || matches!(&e.kind, ExprKind::Op(name, _) if name == "text" || name == "str.format" || name == "str.repeat")
    };
    if !made(t) && !made(other) || args[at].ty != Type::Str {
        return None;
    }
    let one = |value: &Expr| {
        let mut args = args.clone();
        args[at] = value.clone();
        // `append(String.valueOf(n))` is `append(n)`.
        if let ExprKind::Op(text, of) = &value.kind
            && text == "text"
            && let [of] = &of[..]
            && of.ty.is_prim()
        {
            args[at] = of.clone();
        }
        let e = Expr { id: 0, ty: e.ty.clone(), line: e.line, kind: ExprKind::Op(name.clone(), args) };
        vec![Stmt { line: e.line, kind: StmtKind::Expr(e) }]
    };
    let kind = StmtKind::If { c: (**c).clone(), t: one(t), e: one(other) };
    Some(vec![Stmt { line: e.line, kind }])
}
