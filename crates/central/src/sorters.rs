//! Orders that a program keeps in a constant, `static final Comparator<City> BY_NAME = ..`: a function
//! compares two cities, `fn by_name(a: &City, b: &City) -> Ordering`, and what is short stands where
//! it is used. An order that a sorted map or set of the program's own objects is made with is theirs.

use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, rename};
use std::collections::{BTreeMap, HashMap};

type Constant = (String, String);

pub fn sorters(p: &mut Closed) {
    let mut found: BTreeMap<Constant, Expr> = BTreeMap::new();
    for s in &p.statics {
        if s.is_final
            && let Some(init) = &s.init
            && is_order(init)
            && (init_only(p, s) || p.given.contains(&(s.class.clone(), s.name.clone())))
        {
            found.insert((s.class.clone(), s.name.clone()), init.clone());
        }
    }
    let mut numbers = Numbers::take(p);
    if !found.is_empty() {
        constants(p, found, &mut numbers);
    }
    own_orders(p, &mut numbers);
    numbers.give_back(p);
    p.settle();
}

/// Whether nothing but its first value is ever given to the static.
fn init_only(p: &Closed, s: &crate::specialize::Static) -> bool {
    let mut only = true;
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } = &e.kind {
                    only &= !matches!(&target.kind, ExprKind::Static { class, name } if *class == s.class && *name == s.name);
                }
            },
            &mut |_| {},
        );
    }
    only
}

/// Whether the expression makes a function that compares two values, from nothing around it.
pub fn is_order(e: &Expr) -> bool {
    let Type::Fn(params, ret) = &e.ty else { return false };
    if params.len() != 2 || params[0] != params[1] || **ret != Type::I32 {
        return false;
    }
    fn alone(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Lambda { params, body, method: None } => !crate::pointers::captures(params, body),
            ExprKind::Op(name, args) => name.starts_with("cmp.") && args.iter().all(alone),
            _ => false,
        }
    }
    alone(e)
}

/// How many values an order compares by, at the most.
fn steps(e: &Expr) -> usize {
    match &e.kind {
        ExprKind::Op(_, args) => args.iter().map(steps).sum::<usize>().max(1),
        ExprKind::Lambda { body, .. } if body.len() == 1 => 1,
        ExprKind::Lambda { .. } => 2,
        _ => 0,
    }
}

fn constants(p: &mut Closed, found: BTreeMap<Constant, Expr>, numbers: &mut Numbers) {
    let mut uses: HashMap<Constant, usize> = HashMap::new();
    let mut count = |e: &Expr| {
        if let ExprKind::Static { class, name } = &e.kind {
            *uses.entry((class.clone(), name.clone())).or_default() += 1;
        }
    };
    p.methods.values().for_each(|m| walk(m.body.as_deref().unwrap_or_default(), &mut count, &mut |_| {}));
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut count, &mut |_| {}));
    let mut functions: BTreeMap<Constant, MethodKey> = BTreeMap::new();
    for (constant, order) in &found {
        if uses.get(constant).is_none_or(|n| *n < 2) || steps(order) < 2 {
            continue;
        }
        let Type::Fn(params, _) = &order.ty else { continue };
        let key = (constant.0.clone(), format!("{}/2", constant.1));
        if p.methods.contains_key(&key) {
            continue;
        }
        let names = [numbers.name("a"), numbers.name("b")];
        let params: Vec<Param> =
            names.iter().zip(params).map(|(n, ty)| Param { name: n.clone(), ty: ty.clone() }).collect();
        let line = order.line;
        let compared = compare(order.clone(), params.iter().map(|p| local(p, line)).collect(), numbers);
        let method = Method {
            name: key.1.clone(),
            short: constant.1.clone(),
            kind: MethodKind::Static,
            params,
            ret: Type::I32,
            body: Some(compared),
            tparams: Vec::new(),
            tests: Vec::new(),
            line,
        };
        p.methods.insert(key.clone(), method);
        functions.insert(constant.clone(), key);
    }
    let mut put = |e: &mut Expr| {
        // `BY_NAME.compare(a, b)`
        if let ExprKind::Op(name, args) = &mut e.kind
            && name == "call"
            && args.len() == 3
            && let Some(key) = constant_of(&args[0]).and_then(|c| functions.get(&c))
        {
            let args = args.split_off(1);
            e.kind = call(key, args);
            return;
        }
        let Some(constant) = constant_of(e) else { return };
        if let Some(key) = functions.get(&constant) {
            let Type::Fn(params, _) = &e.ty else { return };
            let params: Vec<Param> = ["a", "b"]
                .iter()
                .zip(params)
                .map(|(n, ty)| Param { name: numbers.name(n), ty: ty.clone() })
                .collect();
            let args = params.iter().map(|p| Expr { id: numbers.id(), ..local(p, e.line) }).collect();
            let value = Expr { id: numbers.id(), ty: Type::I32, line: e.line, kind: call(key, args) };
            let body = vec![Stmt { line: e.line, kind: StmtKind::Return(Some(value)) }];
            e.kind = ExprKind::Lambda { params, body, method: None };
        } else if let Some(order) = found.get(&constant) {
            let mut order = order.clone();
            fresh(&mut order, numbers);
            e.kind = order.kind;
        }
    };
    for m in p.methods.values_mut() {
        m.body.iter_mut().flatten().for_each(|s| rewrite_stmt(s, &mut put));
    }
    for s in &mut p.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut put));
    }
    p.statics.retain(|s| !found.contains_key(&(s.class.clone(), s.name.clone())));
}

fn constant_of(e: &Expr) -> Option<Constant> {
    match &e.kind {
        ExprKind::Static { class, name } => Some((class.clone(), name.clone())),
        _ => None,
    }
}

fn local(p: &Param, line: u32) -> Expr {
    Expr { id: 0, ty: p.ty.clone(), line, kind: ExprKind::Local(p.name.clone()) }
}

fn call(key: &MethodKey, args: Vec<Expr>) -> ExprKind {
    ExprKind::Call {
        class: key.0.clone(),
        on: None,
        method: key.1.clone(),
        recv: None,
        args,
        direct: true,
        targs: Vec::new(),
    }
}

/// Gives the expression numbers of its own, and its locals names of their own.
fn fresh(e: &mut Expr, numbers: &mut Numbers) {
    numbers.renew(e);
    let mut names: Vec<String> = Vec::new();
    walk_expr(
        e,
        &mut |e| {
            if let ExprKind::Lambda { params, body, .. } = &e.kind {
                names.extend(crate::handed::names(params, body));
            }
        },
        &mut |_| {},
    );
    let names = names.into_iter().map(|n| (n.clone(), ExprKind::Local(numbers.name(&n)))).collect();
    let mut body = vec![Stmt {
        line: e.line,
        kind: StmtKind::Expr(std::mem::replace(
            e,
            Expr { id: 0, ty: Type::Void, line: 0, kind: ExprKind::Null },
        )),
    }];
    rename(&mut body, &names);
    if let Some(Stmt { kind: StmtKind::Expr(renamed), .. }) = body.pop() {
        *e = renamed;
    }
}

/// The body of a function that compares the two values by the order.
pub fn compare(mut order: Expr, values: Vec<Expr>, numbers: &mut Numbers) -> Vec<Stmt> {
    let line = order.line;
    fresh(&mut order, numbers);
    let mut values: Vec<Expr> = values.into_iter().map(|e| Expr { id: numbers.id(), ..e }).collect();
    if let ExprKind::Lambda { params, mut body, method: None } = order.kind {
        let names = params.into_iter().map(|p| p.name).zip(values.into_iter().map(|v| v.kind)).collect();
        rename(&mut body, &names);
        return body;
    }
    values.insert(0, order);
    let value = Expr { id: numbers.id(), ty: Type::I32, line, kind: ExprKind::Op("call".into(), values) };
    vec![Stmt { line, kind: StmtKind::Return(Some(value)) }]
}

/// The orders that sorted maps and sets are made with: where the objects in them have none, and
/// there is one alone, it becomes theirs.
fn own_orders(p: &mut Closed, numbers: &mut Numbers) {
    fn made_by(e: &Expr) -> Option<(&str, &Expr)> {
        let ExprKind::Op(name, args) = &e.kind else { return None };
        if !matches!(name.as_str(), "map.new_tree_by" | "set.new_tree_by") {
            return None;
        }
        match &e.ty {
            Type::Map(k, _) | Type::Set(k) => match &**k {
                Type::Class(c, _) => Some((c, &args[0])),
                _ => None,
            },
            _ => None,
        }
    }
    let mut orders: BTreeMap<String, Option<Expr>> = BTreeMap::new();
    let mut look = |e: &Expr| {
        if let Some((class, by)) = made_by(e) {
            let known = orders.entry(class.to_string()).or_insert_with(|| Some(by.clone()));
            if known.as_ref().is_some_and(|k| !is_order(by) || !same(k, by)) {
                *known = None;
            }
        }
    };
    p.methods.values().for_each(|m| walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {}));
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    let related = |p: &Closed, a: &str, b: &str| p.extends(a, b) || p.extends(b, a);
    let mut given = Vec::new();
    for (class, order) in orders {
        let Some(order) = order else { continue };
        let has = p.classes.keys().any(|c| {
            related(p, c, &class)
                && (p.methods.contains_key(&(c.clone(), "compareTo/1".into()))
                    || given.iter().any(|g| g == c))
        });
        if has || !p.classes.contains_key(&class) {
            continue;
        }
        let ty = Type::Class(class.clone(), Vec::new());
        let other = Param { name: numbers.name("other"), ty: ty.clone() };
        let line = order.line;
        let this = Expr { id: 0, ty, line, kind: ExprKind::This };
        let body = compare(order, vec![this, local(&other, line)], numbers);
        let method = Method {
            name: "compareTo/1".into(),
            short: "compareTo".into(),
            kind: MethodKind::Instance,
            params: vec![other],
            ret: Type::I32,
            body: Some(body),
            tparams: Vec::new(),
            tests: Vec::new(),
            line,
        };
        p.methods.insert((class.clone(), "compareTo/1".into()), method);
        p.declared.insert((class.clone(), "compareTo/1".into()));
        given.push(class);
    }
    if given.is_empty() {
        return;
    }
    let mut natural = |e: &mut Expr| {
        if made_by(e).is_some_and(|(c, _)| given.iter().any(|g| g == c))
            && let ExprKind::Op(name, args) = &mut e.kind
        {
            args.clear();
            *name = name.trim_end_matches("_by").to_string();
        }
    };
    for m in p.methods.values_mut() {
        m.body.iter_mut().flatten().for_each(|s| rewrite_stmt(s, &mut natural));
    }
    for s in &mut p.statics {
        s.init.iter_mut().for_each(|e| rewrite(e, &mut natural));
    }
}

/// Whether two orders are the same, whatever their locals are called.
pub fn same(a: &Expr, b: &Expr) -> bool {
    let shown = |e: &Expr| {
        let mut numbers = 0;
        let mut names: HashMap<String, usize> = HashMap::new();
        let out = std::cell::RefCell::new(String::new());
        walk_expr(
            e,
            &mut |e| {
                let kind = match &e.kind {
                    ExprKind::Local(n) => {
                        let at = *names.entry(n.clone()).or_insert_with(|| {
                            numbers += 1;
                            numbers
                        });
                        format!("local {at}")
                    }
                    ExprKind::Field { class, name, .. } => format!("{class}.{name}"),
                    ExprKind::Static { class, name } | ExprKind::Enum { class, name } => {
                        format!("{class}::{name}")
                    }
                    ExprKind::Op(name, args) => format!("{name}/{}", args.len()),
                    ExprKind::Call { class, method, args, .. } => {
                        format!("{class}.{method}/{}", args.len())
                    }
                    ExprKind::Lambda { params, .. } => {
                        for p in params {
                            numbers += 1;
                            names.insert(p.name.clone(), numbers);
                        }
                        format!("fn/{}", params.len())
                    }
                    ExprKind::Binary { op, .. } => format!("{op:?}"),
                    ExprKind::Unary { op, .. } => format!("{op:?}"),
                    ExprKind::Cond { .. } => "if".into(),
                    ExprKind::Logic { and, .. } => format!("and {and}"),
                    ExprKind::This => "this".into(),
                    ExprKind::Null => "null".into(),
                    ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Char(_) | ExprKind::Bool(_) => {
                        format!("{:?}", e.kind)
                    }
                    ExprKind::Cast(_) => "cast".into(),
                    // Each is another.
                    _ => format!("{:p}", e),
                };
                out.borrow_mut().push_str(&format!("{kind}:{:?};", e.ty));
            },
            &mut |s| {
                out.borrow_mut().push_str(&match &s.kind {
                    StmtKind::Return(_) => "return;".into(),
                    StmtKind::If { t, .. } => format!("test {};", t.len()),
                    StmtKind::Let { .. } => "let;".into(),
                    _ => format!("{:p};", s),
                });
            },
        );
        out.into_inner()
    };
    shown(a) == shown(b)
}
