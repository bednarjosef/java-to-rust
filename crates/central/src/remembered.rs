//! What an object works out once and then remembers: its text, or its hash code. Rust asks an object
//! for these without letting it change, and where they come out the same each time, nothing is lost
//! but the field: `if text == null { text = ..; } return text;` is `return ..;`. So is what another
//! method remembers that takes no work to speak of.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashSet;

type Place = (String, String);

/// Forgets what objects remember of themselves, where that is all that the fields are for.
pub fn forget(p: &mut Closed) {
    let mut found: Vec<(MethodKey, Vec<Stmt>)> = Vec::new();
    let asked = |k: &MethodKey| matches!(k.1.as_str(), "toString/0" | "hashCode/0" | "literal/0");
    let quick = |m: &Method| {
        m.params.is_empty()
            && (m.ret == Type::Str || m.ret.is_prim())
            && quick(p, m.body.as_deref().unwrap_or_default(), &mut HashSet::new())
    };
    let methods = p.methods.iter().filter(|(_, m)| m.kind == MethodKind::Instance);
    let candidates = methods.filter(|(k, m)| asked(k) || quick(m));
    let candidates: Vec<_> =
        candidates.filter_map(|(k, m)| Some((k, worked_out(m.body.as_ref()?)?))).collect();
    if candidates.is_empty() {
        return;
    }
    let candidates: Vec<_> =
        candidates.into_iter().filter(|(k, (place, _))| only_there(p, k, place)).collect();
    let mut changed = changed(p);
    candidates.iter().for_each(|(_, (place, _))| _ = changed.remove(place));
    for (k, (place, body)) in candidates {
        if (Look { p, changed: &changed, kept: false, seen: HashSet::new() }).same(&body, &place) {
            found.push((k.clone(), body));
        }
    }
    for (k, body) in found {
        p.methods.get_mut(&k).expect("it was found there").body = Some(body);
    }
}

/// Whether the code of a method of an exception gives the same each time that it runs. What one was
/// made with stays as it is, unless the program changes it through the exception.
pub fn steady(p: &Closed, body: &[Stmt]) -> bool {
    let changed = changed(p);
    Look { p, changed: &changed, kept: true, seen: HashSet::new() }.same(body, &Default::default())
}

/// Whether the code does nothing again and again. `around`: the methods that call it.
fn quick(p: &Closed, body: &[Stmt], around: &mut HashSet<MethodKey>) -> bool {
    let mut quick = true;
    walk(body, &mut |_| {}, &mut |s| {
        quick &= !matches!(s.kind, StmtKind::Loop { .. } | StmtKind::Each { .. })
    });
    quick
        && crate::touches::calls(p, body).into_iter().all(|k| {
            let body = p.methods.get(&k).and_then(|m| m.body.as_deref()).unwrap_or_default();
            let quick = around.len() < 5 && around.insert(k.clone()) && self::quick(p, body, around);
            around.remove(&k);
            quick
        })
}

/// The field that the method remembers its answer in, and the method without that.
fn worked_out(body: &[Stmt]) -> Option<(Place, Vec<Stmt>)> {
    let own = |e: &Expr| match &e.kind {
        ExprKind::Field { obj, class, name } if matches!(obj.kind, ExprKind::This) => {
            Some((class.clone(), name.clone()))
        }
        _ => None,
    };
    let (named, rest) = match body {
        [Stmt { kind: StmtKind::Let { name, init: Some(e), .. }, .. }, rest @ ..] => {
            (Some((name, own(e)?)), rest)
        }
        _ => (None, body),
    };
    let [Stmt { kind: StmtKind::If { c, t, e }, .. }, Stmt { kind: StmtKind::Return(Some(answer)), line }] =
        rest
    else {
        return None;
    };
    let (made, Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }), .. }) =
        t.split_last().map(|(last, made)| (made, last))?
    else {
        return None;
    };
    let place = own(target)?;
    let is = |e: &Expr| match (&e.kind, &named) {
        (ExprKind::Local(n), Some((name, of))) => n == *name && *of == place,
        _ => own(e).as_ref() == Some(&place),
    };
    let ExprKind::Binary { op: BinOp::Eq, l, r } = &c.kind else { return None };
    let empty = |e: &Expr| matches!(e.kind, ExprKind::Null | ExprKind::Int(0));
    if !e.is_empty() || !(is(l) && empty(r) || is(r) && empty(l)) || !is(answer) {
        return None;
    }
    // What the name for the answer has at the end is what the field gets.
    let answers = matches!(&answer.kind, ExprKind::Local(_));
    if answers && !matches!((&value.kind, &answer.kind), (ExprKind::Local(a), ExprKind::Local(b)) if a == b) {
        return None;
    }
    let mut out = Vec::new();
    if let Some((name, _)) = &named
        && let Stmt { kind: StmtKind::Let { ty, init: Some(first), .. }, line } = &body[0]
    {
        let start = if empty(l) { (**l).clone() } else { (**r).clone() };
        let init = Some(Expr { ty: first.ty.clone(), ..start });
        out.push(Stmt { line: *line, kind: StmtKind::Let { name: name.to_string(), ty: ty.clone(), init } });
    }
    out.extend(made.iter().cloned());
    out.push(Stmt { line: *line, kind: StmtKind::Return(Some((**value).clone())) });
    Some((place, out))
}

/// The fields that something gives another value than the constructor of their class, or changes
/// the container in.
fn changed(p: &Closed) -> HashSet<Place> {
    let mut out = HashSet::new();
    let mut within = |e: &Expr| {
        let of = match &e.kind {
            ExprKind::Op(op, args) if crate::touches::changes(op) => crate::touches::changed(op, args),
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
                ExprKind::Index { array, .. } => Some(&**array),
                _ => None,
            },
            _ => None,
        };
        if let Some(Expr { kind: ExprKind::Field { class, name, .. }, .. }) = of {
            out.insert((class.clone(), name.clone()));
        }
    };
    crate::dissolve::each_expr(p, &mut within);
    for (k, m) in &p.methods {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                    && let ExprKind::Field { obj, class, name } = &target.kind
                    && !(m.kind == MethodKind::Ctor
                        && p.extends(&k.0, class)
                        && matches!(obj.kind, ExprKind::This))
                {
                    out.insert((class.clone(), name.clone()));
                }
            },
            &mut |_| {},
        );
    }
    out
}

/// Whether nothing but the method and what gives the field its empty first value names the field.
fn only_there(p: &Closed, of: &MethodKey, place: &Place) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Field { class, name, .. } if (class, name) == (&place.0, &place.1));
    let mut count = 0;
    for (k, m) in p.methods.iter().filter(|(k, _)| *k != of) {
        let mut look = |e: &Expr| {
            count += i32::from(is(e));
            if m.kind == MethodKind::Ctor
                && k.0 == place.0
                && let ExprKind::Assign { target, value } = &e.kind
                && is(target)
                && matches!(value.kind, ExprKind::Null | ExprKind::Int(0))
            {
                count -= 1;
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    let mut look = |e: &Expr| count += i32::from(is(e));
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    count == 0
}

/// Looks whether code gives the same each time that it runs.
struct Look<'a> {
    p: &'a Closed,
    changed: &'a HashSet<Place>,
    /// Whether containers stay as they are where nothing in `changed` says otherwise.
    kept: bool,
    seen: HashSet<MethodKey>,
}

impl Look<'_> {
    fn same(&mut self, body: &[Stmt], memory: &Place) -> bool {
        let mut same = true;
        walk(
            body,
            &mut |e| {
                same &= match &e.kind {
                    ExprKind::Field { class, name, .. } => {
                        (class, name) != (&memory.0, &memory.1)
                            && !self.changed.contains(&(class.clone(), name.clone()))
                            && self.lasts(&e.ty, 0)
                    }
                    ExprKind::Static { .. } => self.lasts(&e.ty, 0),
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        matches!(target.kind, ExprKind::Local(_))
                    }
                    ExprKind::Op(name, _) => !["out.", "err.", "input.", "rand.", "sys.", "time.", "fs."]
                        .iter()
                        .any(|of| name.starts_with(of)),
                    _ => true,
                }
            },
            &mut |_| {},
        );
        same && crate::touches::calls(self.p, body).into_iter().all(|k| {
            let body = self.p.methods.get(&k).and_then(|m| m.body.as_deref());
            !self.seen.insert(k) || self.same(body.unwrap_or_default(), memory)
        })
    }

    /// Whether what is of the type stays as it is for good.
    fn lasts(&self, t: &Type, depth: u32) -> bool {
        match t {
            Type::Str | Type::Fn(..) => true,
            Type::Boxed(_) => true,
            Type::Class(c, _) => {
                let kinds = self.p.classes.iter().filter(|(k, _)| self.p.extends(k, c));
                depth < 4
                    && kinds.clone().flat_map(|(k, of)| of.fields.iter().map(move |f| (k, f))).all(
                        |(k, f)| {
                            !self.changed.contains(&(k.clone(), f.name.clone()))
                                && self.lasts(&f.ty, depth + 1)
                        },
                    )
            }
            Type::List(of) | Type::Array(of) | Type::Set(of) if self.kept => self.lasts(of, depth),
            Type::Map(key, of) if self.kept => self.lasts(key, depth) && self.lasts(of, depth),
            t => t.is_prim(),
        }
    }
}
