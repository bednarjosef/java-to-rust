//! A method that is given a format and the values for it, `log("%d of %s", 3, name)`, is given the
//! finished text instead: the format is a literal where the method is called, and Rust's formats are
//! literals.

use crate::dissolve::{Numbers, Targets, constructs, each_expr, each_stmt, groups};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use crate::touches::UNSAID;
use std::collections::{HashMap, HashSet};

/// Hands texts to the methods that would format them.
pub fn formats(p: &mut Closed) {
    // A method that hands its format on to another one formats it itself after that one's turn.
    while round(p) {}
}

fn round(p: &mut Closed) -> bool {
    let targets = Targets::new(p);
    let mut called: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| called.extend(targets.of(e)));
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| called.extend(constructs(s)));
    }
    let made: HashSet<MethodKey> = p
        .classes
        .iter()
        .flat_map(|(n, c)| c.constants.iter().map(move |k| (n.clone(), k.ctor.clone())))
        .collect();
    let mut found: HashMap<MethodKey, (usize, usize)> = HashMap::new();
    for g in groups(p, &targets) {
        let (Some(k), 1) = (g.first(), g.len()) else { continue };
        if called.contains(k)
            && !made.contains(k)
            && *k != p.entry
            && !UNSAID.contains(&k.1.as_str())
            && let Some(at) = formatted(&p.methods[k])
        {
            found.insert(k.clone(), at);
        }
    }
    if found.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    for (k, m) in &mut p.methods {
        let body = m.body.get_or_insert_default();
        if let Some(&(format, values)) = found.get(k) {
            let name = m.params[format].name.clone();
            m.params.remove(values);
            let taken = |n: &str| m.params.iter().any(|p| p.name == n) || names(body).contains(n);
            let new = if taken("text") { name.clone() } else { "text".to_string() };
            m.params.iter_mut().filter(|p| p.name == name).for_each(|p| p.name = new.clone());
            rewrite_stmts(body, &mut |e| finished(e, &name));
            rewrite_stmts(body, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                    e.kind = ExprKind::Local(new.clone());
                }
            });
        }
        each_stmt(body, &mut |s| {
            let k = constructs(s);
            if let (Some(&at), StmtKind::Construct { args, .. }) =
                (k.and_then(|k| found.get(&k)), &mut s.kind)
            {
                format_here(args, at, &mut numbers);
            }
        });
        rewrite_stmts(body, &mut |e| call(e, &targets, &found, &mut numbers));
    }
    let statics = p.statics.iter_mut().filter_map(|s| s.init.as_mut());
    let constants = p.classes.values_mut().flat_map(|c| &mut c.constants).flat_map(|k| &mut k.args);
    for e in statics.chain(constants) {
        rewrite(e, &mut |e| call(e, &targets, &found, &mut numbers));
    }
    numbers.give_back(p);
    true
}

fn call(e: &mut Expr, targets: &Targets, found: &HashMap<MethodKey, (usize, usize)>, numbers: &mut Numbers) {
    let to = targets.of(e);
    if let Some(&at) = to.first().and_then(|k| found.get(k))
        && let ExprKind::Call { args, .. } | ExprKind::New { args, .. } = &mut e.kind
    {
        format_here(args, at, numbers);
    }
}

/// Puts the text in the place of the format and its values.
fn format_here(args: &mut Vec<Expr>, (format, values): (usize, usize), numbers: &mut Numbers) {
    let values = args.remove(values);
    let first = std::mem::replace(&mut args[format], Expr { kind: ExprKind::Null, ..values.clone() });
    let plain = matches!(&values.kind, ExprKind::Items(items) if items.is_empty())
        && matches!(&first.kind, ExprKind::Str(s) if !s.contains('%'));
    args[format] = match plain {
        true => first,
        false => Expr {
            id: numbers.id(),
            ty: Type::Str,
            line: first.line,
            kind: ExprKind::Op("str.format".into(), vec![first, values]),
        },
    };
}

fn names(body: &[Stmt]) -> HashSet<String> {
    let mut out = HashSet::new();
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Local(n) => _ = out.insert(n.clone()),
            ExprKind::Lambda { params, .. } => out.extend(params.iter().map(|p| p.name.clone())),
            _ => {}
        },
        &mut |_| {},
    );
    out
}

/// Where the method takes a format and the values for it, if it does nothing with them but that.
fn formatted(m: &Method) -> Option<(usize, usize)> {
    let body = m.body.as_deref()?;
    m.params.iter().enumerate().find_map(|(i, format)| {
        if format.ty != Type::Str {
            return None;
        }
        let j = m.params.iter().position(|v| {
            matches!(v.ty, Type::Array(_)) && !assigns(body, &v.name) && !assigns(body, &format.name) && {
                let (mut each, mut both) = ([0, 0], 0);
                walk(
                    body,
                    &mut |e| match &e.kind {
                        ExprKind::Local(n) if *n == format.name => each[0] += 1,
                        ExprKind::Local(n) if *n == v.name => each[1] += 1,
                        _ => both += usize::from(formats_with(e, &format.name, &v.name)),
                    },
                    &mut |_| {},
                );
                both > 0 && each == [both, both]
            }
        })?;
        // The values as they are at the start are the values that are written.
        let steady = |t: &Type| match t {
            Type::Array(of) => matches!(&**of, Type::Str | Type::Boxed(_)) || of.is_prim(),
            _ => false,
        };
        let v = &m.params[j];
        let first = body.iter().find(|s| !matches!(s.kind, StmtKind::Fields))?;
        let at_once = uses(std::slice::from_ref(first), &v.name) == uses(body, &v.name)
            && !matches!(first.kind, StmtKind::Loop { .. } | StmtKind::Each { .. } | StmtKind::Try { .. });
        (at_once || steady(&v.ty)).then_some((i, j))
    })
}

fn uses(body: &[Stmt], name: &str) -> usize {
    let mut n = 0;
    walk(body, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name)), &mut |_| {});
    n
}

/// Whether the operation writes the values in the way of the format, with more text around it at most.
fn formats_with(e: &Expr, format: &str, values: &str) -> bool {
    let ExprKind::Op(op, args) = &e.kind else { return false };
    let ("str.format" | "out.printf" | "err.printf", [f, v]) = (op.as_str(), &args[..]) else { return false };
    let own = |e: &Expr, name: &str| matches!(&e.kind, ExprKind::Local(n) if n == name);
    own(v, values)
        && match &f.kind {
            ExprKind::Concat(parts) => {
                parts.iter().filter(|p| own(p, format)).count() == 1
                    && parts
                        .iter()
                        .all(|p| own(p, format) || matches!(&p.kind, ExprKind::Str(s) if cooked(s).is_some()))
            }
            _ => own(f, format),
        }
}

/// A part of a format that takes no value, as text.
fn cooked(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '%' => match chars.next()? {
                'n' => '\n',
                '%' => '%',
                _ => return None,
            },
            c => c,
        });
    }
    Some(out)
}

/// The operation on the finished text.
fn finished(e: &mut Expr, format: &str) {
    let ExprKind::Op(op, args) = &mut e.kind else { return };
    let [f, Expr { kind: ExprKind::Local(values), .. }] = &mut args[..] else { return };
    let values = values.clone();
    let (f, op) = (f.clone(), op.clone());
    if !formats_with(e, format, &values) {
        return;
    }
    let mut text = f;
    if let ExprKind::Concat(parts) = &mut text.kind {
        for p in parts {
            if let ExprKind::Str(s) = &mut p.kind {
                *s = cooked(s).unwrap_or_default();
            }
        }
    }
    match op.strip_suffix("printf") {
        Some(to) => e.kind = ExprKind::Op(format!("{to}print"), vec![text]),
        None => *e = text,
    }
}
