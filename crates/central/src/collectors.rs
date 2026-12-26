//! Collectors that are values, which a method of the program gives or a variable holds. Rust has no
//! such thing: one is the function from all elements to what they make, and `x.collect(c)` calls it.
//! A method that does nothing but give one is itself that function, with the elements as its last
//! parameter: `x.collect(sorted(order))` is `sorted(order, x.toList())`.

use crate::ir::*;
use crate::phantom::class_types;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Program) {
    let mut names = 0;
    let giving = giving(p);
    for c in &mut p.classes {
        let mut there = false;
        class_types(c, &mut |t| there |= matches!(t, Type::Collector(..)));
        if !there {
            continue;
        }
        let inits = c.fields.iter_mut().filter_map(|f| f.init.as_mut());
        for e in inits.chain(c.constants.iter_mut().flat_map(|k| &mut k.args)) {
            rewrite(e, &mut |e| parts(e, &mut names));
            value(e, &mut names);
        }
        for body in c.methods.iter_mut().filter_map(|m| m.body.as_mut()) {
            rewrite_stmts(body, &mut |e| parts(e, &mut names));
            statements(body, &mut names);
        }
        class_types(c, &mut |t| *t = function(t));
    }
    for c in &mut p.classes {
        let inits = c.fields.iter_mut().filter_map(|f| f.init.as_mut());
        for e in inits.chain(c.constants.iter_mut().flat_map(|k| &mut k.args)) {
            rewrite(e, &mut still);
            rewrite(e, &mut |e| called(e, &giving, &mut names));
        }
        for m in &mut c.methods {
            if giving.contains(&(c.name.clone(), m.name.clone())) {
                takes(m);
            }
            if let Some(body) = &mut m.body {
                rewrite_stmts(body, &mut still);
                rewrite_stmts(body, &mut |e| called(e, &giving, &mut names));
            }
        }
    }
}

/// The methods that only give a collector: the class and the name of each.
type Giving = HashSet<(String, String)>;

/// How what a collector is given relates to where the elements come from.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// It collects right there.
    There,
    /// It is a part of one that collects right there.
    Inside,
}

fn giving(p: &Program) -> Giving {
    let methods = || p.classes.iter().flat_map(|c| c.methods.iter().map(move |m| (c, m)));
    let mut out: Giving = methods()
        .filter(|(_, m)| m.kind == MethodKind::Static && matches!(m.ret, Type::Collector(..)))
        .filter(|(_, m)| given(m).is_some())
        .map(|(c, m)| (c.name.clone(), m.name.clone()))
        .collect();
    let mut before = usize::MAX;
    while !out.is_empty() && out.len() < before {
        before = out.len();
        for (c, m) in methods() {
            let mut places: HashMap<*const Expr, Place> = HashMap::new();
            if out.contains(&(c.name.clone(), m.name.clone())) {
                places.extend(given(m).map(|e| (std::ptr::from_ref(peeled(e)), Place::There)));
            }
            let body = m.body.as_deref().unwrap_or_default();
            walk(
                body,
                &mut |e| {
                    let ExprKind::Op(op, args) = &e.kind else { return };
                    let place = if op == "stream.collect" { Place::There } else { Place::Inside };
                    if op.starts_with("into.") || place == Place::There {
                        places.extend(args.iter().map(|a| (std::ptr::from_ref(peeled(a)), place)));
                    }
                },
                &mut |_| (),
            );
            // Where one is a value, what it is given has to be the same later.
            walk(
                body,
                &mut |e| {
                    let ExprKind::Call { class, method, args, .. } = &e.kind else { return };
                    let place = places.get(&std::ptr::from_ref(e));
                    let same = args.iter().all(|a| match a.kind {
                        ExprKind::Lambda { .. } | ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Null => {
                            true
                        }
                        ExprKind::Local(_) => place.is_some(),
                        _ => place == Some(&Place::There),
                    });
                    if !same {
                        out.remove(&(class.clone(), method.clone()));
                    }
                },
                &mut |_| (),
            );
        }
    }
    out
}

/// What the method gives, if it does nothing else.
fn given(m: &Method) -> Option<&Expr> {
    match m.body.as_deref()? {
        [Stmt { kind: StmtKind::Return(Some(e)), .. }] => Some(e),
        _ => None,
    }
}

fn peeled(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Cast(inner) if matches!(inner.ty, Type::Collector(..)) => peeled(inner),
        _ => e,
    }
}

/// Gives the method the elements as its last parameter.
fn takes(m: &mut Method) {
    let Type::Fn(of, to) = &m.ret else { return };
    let (of, to) = (of[0].clone(), (**to).clone());
    let Some([Stmt { kind: StmtKind::Return(Some(e)), line }]) = m.body.as_deref_mut() else { return };
    let line = *line;
    let mut f = std::mem::replace(e, Expr { id: 0, ty: Type::Null, line, kind: ExprKind::Null });
    while let ExprKind::Cast(inner) = f.kind {
        f = *inner;
    }
    let (name, body) = match f.kind {
        ExprKind::Lambda { mut params, body, .. } if m.params.iter().all(|q| q.name != params[0].name) => {
            (params.remove(0).name, body)
        }
        kind => {
            let mut name = "elements".to_string();
            while m.params.iter().any(|q| q.name == name) {
                name.push('_');
            }
            let list = Expr { id: 0, ty: of.clone(), line, kind: ExprKind::Local(name.clone()) };
            let kind = ExprKind::Op("call".into(), vec![Expr { kind, ..f }, list]);
            (
                name,
                vec![Stmt { line, kind: StmtKind::Return(Some(Expr { id: 0, ty: to.clone(), line, kind })) }],
            )
        }
    };
    m.body = Some(body);
    m.params.push(Param { name, ty: of });
    m.ret = to;
}

/// `sorted(order)`, which is a function: called at once, or one to keep.
fn called(e: &mut Expr, giving: &Giving, names: &mut usize) {
    let line = e.line;
    if let ExprKind::Call { class, method, .. } = &e.kind
        && giving.contains(&(class.clone(), method.clone()))
    {
        let Type::Fn(of, to) = &e.ty else { return };
        let (of, to) = (of[0].clone(), (**to).clone());
        *names += 1;
        let name = format!("elements{names}");
        let given = Expr { id: 0, ty: of.clone(), line, kind: ExprKind::Local(name.clone()) };
        let mut call = std::mem::replace(e, Expr { ty: e.ty.clone(), ..given.clone() });
        call.ty = to;
        if let ExprKind::Call { args, .. } = &mut call.kind {
            args.push(given);
        }
        let body = vec![Stmt { line, kind: StmtKind::Return(Some(call)) }];
        e.kind = ExprKind::Lambda { params: vec![Param { name, ty: of }], body, method: None };
        return;
    }
    // The function was made one just now: what is called is its body.
    let ExprKind::Op(op, args) = &mut e.kind else { return };
    if op != "call" || args.len() != 2 {
        return;
    }
    let ExprKind::Lambda { params, body, .. } = &mut args[0].kind else { return };
    if let ([q], [Stmt { kind: StmtKind::Return(Some(call)), .. }]) = (&params[..], &mut body[..])
        && let ExprKind::Call { class, method, args: given, .. } = &mut call.kind
        && giving.contains(&(class.clone(), method.clone()))
        && matches!(given.last(), Some(Expr { kind: ExprKind::Local(n), .. }) if *n == q.name)
    {
        given.pop();
        let mut call = std::mem::replace(call, Expr { id: 0, ty: Type::Null, line, kind: ExprKind::Null });
        let list = args.pop().expect("two");
        if let ExprKind::Call { args, .. } = &mut call.kind {
            args.push(list);
        }
        *e = call;
    }
}

fn statements(body: &mut Vec<Stmt>, names: &mut usize) {
    for s in body {
        own_exprs(s, &mut |e| value(e, names));
        inner_bodies(s, &mut |b| statements(b, names));
        own_bodies(s, &mut |b| statements(b, names));
    }
}

fn function(t: &Type) -> Type {
    match t {
        Type::Collector(of, to) => Type::Fn(vec![Type::List(Box::new(function(of)))], Box::new(function(to))),
        t => t.map(&mut function),
    }
}

/// What says how to collect stays a collector.
fn still(e: &mut Expr) {
    if is_written(e)
        && let Type::Fn(of, to) = &e.ty
        && let [Type::List(of)] = &of[..]
    {
        e.ty = Type::Collector(of.clone(), to.clone());
    }
}

/// Whether the expression says how to collect, and does not name something that does.
fn is_written(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(op, _) if op.starts_with("into."))
}

/// The collectors directly in the expression: those that are not an operation's own are functions,
/// and an operation takes a function for what it makes of a list.
fn parts(e: &mut Expr, names: &mut usize) {
    let line = e.line;
    let ExprKind::Op(op, args) = &mut e.kind else {
        children_mut(e, &mut |x| value(x, names), &mut |_| ());
        return;
    };
    let whole = op == "stream.collect" && args.len() == 2;
    for a in args.iter_mut().filter(|a| matches!(a.ty, Type::Collector(..))) {
        while let ExprKind::Cast(inner) = &mut a.kind {
            *a = std::mem::replace(&mut **inner, Expr { id: 0, ty: Type::Null, line, kind: ExprKind::Null });
        }
        if !whole && !op.starts_with("into.") {
            value(a, names);
        } else if !whole && !is_written(a) {
            let Type::Collector(of, _) = &a.ty else { continue };
            let ty = Type::Collector(of.clone(), Box::new(Type::List(of.clone())));
            let list = Expr { id: 0, ty, line, kind: ExprKind::Op("into.list".into(), Vec::new()) };
            let ty = a.ty.clone();
            let then = std::mem::replace(a, Expr { id: 0, ty, line, kind: ExprKind::Null });
            a.kind = ExprKind::Op("into.then".into(), vec![list, then]);
        }
    }
    if whole
        && !is_written(&args[1])
        && let Type::Collector(of, _) = &args[1].ty
    {
        // `x.collect(c)` is `c` of the list of `x`.
        let ty = Type::Collector(of.clone(), Box::new(Type::List(of.clone())));
        let into = Expr { id: 0, ty, line, kind: ExprKind::Op("into.list".into(), Vec::new()) };
        let ty = Type::List(of.clone());
        let collector = std::mem::replace(&mut args[1], into);
        let list = std::mem::replace(&mut e.kind, ExprKind::Null);
        let list = Expr { id: 0, ty, line, kind: list };
        e.kind = ExprKind::Op("call".into(), vec![collector, list]);
    }
}

/// Makes a collector that is written down a function.
fn value(e: &mut Expr, names: &mut usize) {
    let Type::Collector(of, to) = &e.ty else { return };
    let ExprKind::Op(op, args) = &mut e.kind else { return };
    if !op.starts_with("into.") {
        return;
    }
    let line = e.line;
    if op == "into.then" && matches!(&args[0].kind, ExprKind::Op(op, _) if op == "into.list") {
        let then = args.pop().expect("a function");
        *e = then;
        return;
    }
    let new = |ty: Type, kind| Expr { id: 0, ty, line, kind };
    *names += 1;
    let name = if *names == 1 { "elements".to_string() } else { format!("elements{names}") };
    let (list, to) = (Type::List(of.clone()), (**to).clone());
    let local = new(list.clone(), ExprKind::Local(name.clone()));
    let elements = new(Type::Stream(of.clone()), ExprKind::Op("stream".into(), vec![local]));
    let ty = Type::Fn(vec![list.clone()], Box::new(to.clone()));
    let collector = std::mem::replace(e, new(ty, ExprKind::Null));
    let made = new(to, ExprKind::Op("stream.collect".into(), vec![elements, collector]));
    let body = vec![Stmt { line, kind: StmtKind::Return(Some(made)) }];
    e.kind = ExprKind::Lambda { params: vec![Param { name, ty: list }], body, method: None };
}
