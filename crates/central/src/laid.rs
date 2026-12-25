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
        let StmtKind::Expr(e) = &s.kind else {
            out.push(s);
            continue;
        };
        match assigned(p, e).or_else(|| one_of_two(e)) {
            Some(several) => out.extend(several),
            None => out.push(s),
        }
    }
    *body = out;
}

/// `a = b = c`: the places, the first first, and what they get.
fn chain(e: &Expr) -> Option<(Vec<&Expr>, &Expr)> {
    let (mut places, mut at) = (Vec::new(), e);
    while let ExprKind::Assign { target, value } = &at.kind {
        places.push(&**target);
        at = value;
    }
    (places.len() > 1).then_some((places, at))
}

fn assigned(p: &Closed, e: &Expr) -> Option<Vec<Stmt>> {
    let (places, value) = chain(e)?;
    // Simple places read well as they are, each from the one before.
    if places.iter().all(|t| pure(t) || matches!(&t.kind, ExprKind::Local(_))) {
        return None;
    }
    let constant = match &value.kind {
        ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Char(_) | ExprKind::Null | ExprKind::Str(_) => true,
        ExprKind::Local(n) => !places.iter().any(|t| matches!(&t.kind, ExprKind::Local(m) if m == n)),
        _ => false,
    };
    // Where the places are found must not depend on what the others get.
    let roots: Vec<&str> = places.iter().filter_map(|t| root(t)).collect();
    if !constant || roots.len() < places.len() || places.iter().any(|t| !settled(p, t, &roots, true)) {
        return None;
    }
    let one = |target: &Expr| {
        let kind = ExprKind::Assign { target: Box::new(target.clone()), value: Box::new(value.clone()) };
        let e = Expr { id: 0, ty: target.ty.clone(), line: e.line, kind };
        Stmt { line: e.line, kind: StmtKind::Expr(e) }
    };
    Some(places.into_iter().map(one).collect())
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
