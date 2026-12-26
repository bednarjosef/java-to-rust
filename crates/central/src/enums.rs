//! Enums whose constants are more than their names and a few values: where a constructor runs code of
//! its own, or a field changes later, what the constants have is in a table of the program with an
//! object for each, `shapes[shape as usize].corners`. The fields that one constant has for itself
//! are shared values of the program: there is one object with them.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

pub fn improve(p: &mut Program) {
    let names: Vec<String> =
        p.classes.iter().filter(|c| !c.constants.is_empty()).map(|c| c.name.clone()).collect();
    if names.is_empty() {
        return;
    }
    for name in &names {
        own_fields(p, name);
        let fillers = fillers(p, name);
        itself(p, name, &fillers);
        if needs_table(p, name) {
            table(p, name, &fillers);
        }
    }
}

fn class<'a>(p: &'a Program, name: &str) -> &'a Class {
    p.classes.iter().find(|c| c.name == name).expect("a class of the program")
}

fn class_mut<'a>(p: &'a mut Program, name: &str) -> &'a mut Class {
    p.classes.iter_mut().find(|c| c.name == name).expect("a class of the program")
}

fn has_fields(c: &Class) -> bool {
    c.fields.iter().any(|f| !f.is_static)
}

/// Changes each expression of the program, from the inside out.
fn everywhere(p: &mut Program, f: &mut dyn FnMut(&mut Expr)) {
    for c in &mut p.classes {
        c.fields.iter_mut().filter_map(|x| x.init.as_mut()).for_each(|e| rewrite(e, f));
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, f));
        c.methods.iter_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, f));
    }
}

/// What a constant's own body has in fields becomes the program's.
fn own_fields(p: &mut Program, name: &str) {
    let ty = Type::Class(name.to_string(), Vec::new());
    for k in class(p, name).constants.clone() {
        let Some(body) = &k.class else { continue };
        let own = class(p, body);
        if !has_fields(own) || own.methods.iter().any(|m| m.name == "<fields>") {
            continue;
        }
        let this = ExprKind::Enum { class: name.to_string(), name: k.name.clone() };
        for f in class_mut(p, body).fields.iter_mut().filter(|f| !f.is_static) {
            f.is_static = true;
            f.init.iter_mut().for_each(|e| {
                rewrite(e, &mut |e| {
                    if matches!(e.kind, ExprKind::This) {
                        (e.kind, e.ty) = (this.clone(), ty.clone());
                    }
                });
            });
        }
        everywhere(p, &mut |e| {
            if let ExprKind::Field { class, name, .. } = &mut e.kind
                && class == body
            {
                e.kind = ExprKind::Static { class: std::mem::take(class), name: std::mem::take(name) };
            }
        });
    }
}

/// Whether the method is part of making a constant.
fn makes(m: &Method) -> bool {
    m.kind == MethodKind::Ctor || m.name == "<fields>"
}

/// A function that gets the constant from its constructor, `load(this, file)`, and only asks for its
/// fields or gives them their values: which one it is, and the parameter for the constant.
type Fillers = HashMap<(String, String), (usize, String)>;

/// Whether it is the local, which may have to be there.
fn is_local(e: &Expr, name: &str) -> bool {
    match &e.kind {
        ExprKind::Local(n) => n == name,
        ExprKind::Op(op, args) => op == "needed" && is_local(&args[0], name),
        _ => false,
    }
}

/// Such functions that nothing but the constructors of the enum calls.
fn fillers(p: &Program, name: &str) -> Fillers {
    let mut out = Fillers::new();
    let mut other: HashSet<(String, String)> = HashSet::new();
    let mut calls = |e: &Expr, own: bool| {
        let ExprKind::Call { class, method, args, recv, .. } = &e.kind else { return };
        let key = (class.clone(), method.clone());
        let mut places = args.iter().enumerate().filter(|(_, a)| matches!(a.kind, ExprKind::This));
        match (own && recv.is_none(), places.next(), places.next()) {
            (true, Some((i, _)), None) if out.get(&key).is_none_or(|(at, _)| *at == i) => {
                out.insert(key, (i, String::new()));
            }
            _ => _ = other.insert(key),
        }
    };
    for c in &p.classes {
        for m in &c.methods {
            let own = c.name == name && m.kind == MethodKind::Ctor;
            walk(m.body.as_deref().unwrap_or_default(), &mut |e| calls(e, own), &mut |_| {});
        }
        let values = c.fields.iter().filter_map(|f| f.init.as_ref());
        for e in values.chain(c.constants.iter().flat_map(|k| &k.args)) {
            walk_expr(e, &mut |e| calls(e, false), &mut |_| {});
        }
    }
    out.retain(|key, (i, param)| {
        let of = p.classes.iter().find(|c| c.name == key.0);
        let Some(m) = of.and_then(|c| c.methods.iter().find(|m| m.name == key.1)) else { return false };
        let (true, Some(q), Some(body)) = (m.kind == MethodKind::Static, m.params.get(*i), &m.body) else {
            return false;
        };
        param.clone_from(&q.name);
        let (mut uses, mut fields) = (0, 0);
        let mut look = |e: &Expr| match &e.kind {
            ExprKind::Local(n) => uses += usize::from(*n == q.name),
            ExprKind::Field { obj, class, .. } => {
                fields += usize::from(class == name && is_local(obj, &q.name));
            }
            _ => {}
        };
        walk(body, &mut look, &mut |_| {});
        !other.contains(key) && uses == fields
    });
    out
}

/// A constructor that asks for more of the constant than its fields gets the constant itself.
fn itself(p: &mut Program, name: &str, fillers: &Fillers) {
    let own = Type::Class(name.to_string(), Vec::new());
    let c = class_mut(p, name);
    let me = format!("{}#of", c.short[..1].to_lowercase() + &c.short[1..]);
    let mut asks = false;
    let mut look = |e: &mut Expr| match &mut e.kind {
        ExprKind::This => e.kind = ExprKind::Local(me.clone()),
        ExprKind::Field { obj, .. } if matches!(&obj.kind, ExprKind::Local(n) if *n == me) => {
            obj.kind = ExprKind::This;
        }
        ExprKind::Call { class, method, args, .. } => {
            if let Some((i, _)) = fillers.get(&(class.clone(), method.clone())) {
                args[*i].kind = ExprKind::This;
            }
        }
        _ => {}
    };
    let (mut fields, mut methods) = (c.fields.clone(), c.methods.clone());
    for f in fields.iter_mut().filter(|f| !f.is_static) {
        f.init.iter_mut().for_each(|e| rewrite(e, &mut look));
    }
    for body in methods.iter_mut().filter(|m| makes(m)).filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut look);
    }
    let mut find = |e: &Expr| asks |= matches!(&e.kind, ExprKind::Local(n) if *n == me);
    for e in fields.iter().filter_map(|f| f.init.as_ref()) {
        walk_expr(e, &mut find, &mut |_| {});
    }
    for m in methods.iter().filter(|m| makes(m)) {
        walk(m.body.as_deref().unwrap_or_default(), &mut find, &mut |_| {});
    }
    if !asks {
        return;
    }
    for m in methods.iter_mut().filter(|m| m.kind == MethodKind::Ctor) {
        m.params.insert(0, Param { name: me.clone(), ty: own.clone() });
        for s in m.body.iter_mut().flatten() {
            if let StmtKind::Construct { on, args, .. } = &mut s.kind
                && *on == own
            {
                let kind = ExprKind::Local(me.clone());
                args.insert(0, Expr { id: 0, ty: own.clone(), line: s.line, kind });
            }
        }
    }
    (c.fields, c.methods) = (fields, methods);
    for k in &mut c.constants {
        let kind = ExprKind::Enum { class: name.to_string(), name: k.name.clone() };
        let line = k.args.first().map_or(0, |a| a.line);
        k.args.insert(0, Expr { id: 0, ty: own.clone(), line, kind });
    }
}

fn needs_table(p: &Program, name: &str) -> bool {
    let c = class(p, name);
    if !has_fields(c) {
        return false;
    }
    let plain = |s: &Stmt| match &s.kind {
        StmtKind::Fields | StmtKind::Construct { .. } => true,
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) => {
            matches!(&target.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This))
        }
        _ => false,
    };
    let code = c.methods.iter().any(|m| {
        m.name == "<fields>"
            || m.kind == MethodKind::Ctor && !m.body.as_deref().unwrap_or_default().iter().all(plain)
    });
    code || changes(p, name)
}

/// Whether the program changes a field of the constants once they are there.
fn changes(p: &Program, name: &str) -> bool {
    let mut found = false;
    let mut look = |e: &Expr| {
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
            found |= matches!(&target.kind, ExprKind::Field { class, .. } if class == name);
        }
    };
    for c in &p.classes {
        for m in c.methods.iter().filter(|m| m.kind != MethodKind::Ctor || c.name != name) {
            walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
        }
    }
    found
}

/// Every class with all that it extends and implements.
fn above(p: &Program) -> HashMap<&str, HashSet<&str>> {
    let supers: HashMap<&str, Vec<&str>> = p
        .classes
        .iter()
        .map(|c| {
            let named = c.supers.iter().filter_map(|t| match t {
                Type::Class(n, _) => Some(n.as_str()),
                _ => None,
            });
            (c.name.as_str(), named.collect())
        })
        .collect();
    let all = |c: &'_ str| {
        let mut out = HashSet::new();
        let mut work = supers[c].clone();
        while let Some(s) = work.pop() {
            if out.insert(s) {
                work.extend(supers.get(s).into_iter().flatten());
            }
        }
        out
    };
    supers.keys().map(|c| (*c, all(c))).collect()
}

/// All methods that making the constants can run, those that make them first.
fn run<'a>(p: &'a Program, c: &'a Class) -> Vec<&'a Method> {
    let mut named: HashMap<&str, Vec<(&str, &Method)>> = HashMap::new();
    for (c, m) in p.classes.iter().flat_map(|c| c.methods.iter().map(move |m| (c, m))) {
        if m.kind != MethodKind::Ctor {
            named.entry(&m.name).or_default().push((&c.name, m));
        }
    }
    let above = above(p);
    let akin = |a: &str, b: &str| a == b || above.get(a).is_some_and(|s| s.contains(b));
    let of = |class: &str, ctor: &str| {
        let of = p.classes.iter().find(|c| c.name == class);
        of.and_then(|c| c.methods.iter().find(|m| m.name == ctor))
    };
    let mut seen: HashSet<*const Method> = HashSet::new();
    let mut work: Vec<&Method> = c.methods.iter().filter(|m| makes(m)).collect();
    let mut out = Vec::new();
    while let Some(m) = work.pop() {
        if !seen.insert(std::ptr::from_ref(m)) {
            continue;
        }
        let body = m.body.as_deref().unwrap_or_default();
        out.push(m);
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Call { class, method, .. } => {
                    let all = named.get(method.as_str()).into_iter().flatten();
                    work.extend(all.filter(|(c, _)| akin(c, class) || akin(class, c)).map(|(_, m)| *m));
                }
                ExprKind::New { ctor, .. } => {
                    if let Type::Class(class, _) = &e.ty {
                        work.extend(of(class, ctor));
                    }
                }
                _ => {}
            },
            &mut |_| {},
        );
    }
    out
}

/// What a class fails with as it starts, and all that this is.
pub const STARTING: [&str; 5] = [
    "java.lang.Throwable",
    "java.lang.Error",
    "java.lang.LinkageError",
    "java.lang.ExceptionInInitializerError",
    "java.lang.NoClassDefFoundError",
];

/// Whether something in these takes what a class fails with as it starts.
pub fn starts_watched<'a>(mut methods: impl Iterator<Item = &'a Method>) -> bool {
    methods.any(|m| {
        let mut caught = false;
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches, .. } = &s.kind {
                caught |= catches.iter().flat_map(|c| &c.classes).any(|c| STARTING.contains(&c.as_str()));
            }
        });
        caught
    })
}

/// Whether the constants can be made as the program starts: nobody sees when that is, and none of
/// them asks for what is in the table before it is there.
fn made_early(p: &Program, c: &Class, fillers: &Fillers) -> bool {
    let own = c.methods.iter().filter(|m| makes(m)).count();
    run(p, c).into_iter().enumerate().all(|(i, m)| {
        let mut shows = false;
        let filled = fillers.iter().find(|(k, _)| k.1 == m.name).map(|(_, (_, param))| param);
        let given = |e: &Expr| filled.is_some_and(|param| is_local(e, param));
        let mut look = |e: &Expr| match &e.kind {
            ExprKind::Op(op, _) => {
                shows |= ["out.", "err.", "input."].iter().any(|k| op.starts_with(k)) || op == "sys.exit";
            }
            ExprKind::Field { obj, class, .. } => shows |= i >= own && *class == c.name && !given(obj),
            _ => {}
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
        !shows
    })
}

/// The name of several of what the class is called, for a place that has them all.
fn several(short: &str) -> String {
    let one = short[..1].to_lowercase() + &short[1..];
    match &one {
        n if n.ends_with('s') && !["ss", "us", "is"].iter().any(|end| n.ends_with(end)) => one,
        n if n.ends_with('y') && !n.ends_with("ay") && !n.ends_with("ey") => {
            format!("{}ies", &n[..n.len() - 1])
        }
        n if ["s", "x", "ch", "sh"].iter().any(|end| n.ends_with(end)) => format!("{n}es"),
        n => format!("{n}s"),
    }
}

fn table(p: &mut Program, name: &str, fillers: &Fillers) {
    let c = class(p, name).clone();
    if !made_early(p, &c, fillers) {
        return;
    }
    let free = |end: &&str| !p.classes.iter().any(|x| x.short == format!("{}{end}", c.short));
    let Some(end) = ["Info", "Data", "Fields", "Values"].into_iter().find(free) else { return };
    let (held, short) = (format!("{name}${end}"), format!("{}{end}", c.short));
    let taken = |n: &String| c.fields.iter().any(|f| f.is_static && f.name == *n);
    let Some(all) = [several(&c.short), several(&short)].into_iter().find(|n| !taken(n)) else { return };
    let row = Type::Class(held.clone(), Vec::new());
    let own = Type::Class(name.to_string(), Vec::new());

    let mut moved = |e: &mut Expr| {
        if let ExprKind::Field { obj, class, .. } = &mut e.kind
            && matches!(obj.kind, ExprKind::This)
            && class == name
        {
            (*class, obj.ty) = (held.clone(), row.clone());
        }
        if let ExprKind::Call { class, method, args, .. } = &mut e.kind
            && let Some((i, _)) = fillers.get(&(class.clone(), method.clone()))
        {
            args[*i].ty = row.clone();
        }
    };
    let mut fields: Vec<Field> = c.fields.iter().filter(|f| !f.is_static).cloned().collect();
    fields.iter_mut().filter_map(|f| f.init.as_mut()).for_each(|e| rewrite(e, &mut moved));
    let mut methods: Vec<Method> = c.methods.iter().filter(|m| makes(m)).cloned().collect();
    for body in methods.iter_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut moved);
        for s in body {
            if let StmtKind::Construct { on, .. } = &mut s.kind
                && *on == own
            {
                *on = row.clone();
            }
        }
    }

    let line = |k: &Constant| k.args.first().map_or(0, |a| a.line);
    let rows = c.constants.iter().map(|k| {
        let kind = ExprKind::New { ctor: k.ctor.clone(), args: k.args.clone() };
        Expr { id: 0, ty: row.clone(), line: line(k), kind }
    });
    let ty = Type::Array(Box::new(row.clone()));
    let first = c.constants.first().map_or(0, line);
    let init = Expr { id: 0, ty: ty.clone(), line: first, kind: ExprKind::Items(rows.collect()) };
    let shared =
        Field { name: all.clone(), ty: ty.clone(), is_static: true, is_final: true, init: Some(init), at: 0 };
    let e = class_mut(p, name);
    e.fields.retain(|f| f.is_static);
    e.fields.insert(0, shared);
    e.methods.retain(|m| !makes(m));
    for k in &mut e.constants {
        k.args.clear();
        k.ctor = String::new();
    }
    let at = p.classes.iter().position(|c| c.name == name).expect("it is there");
    let made = Class {
        name: held.clone(),
        short,
        kind: ClassKind::Class,
        params: Vec::new(),
        is_abstract: false,
        supers: Vec::new(),
        fields,
        methods,
        constants: Vec::new(),
        file: c.file.clone(),
        source: None,
        absent: false,
        place: c.place,
    };
    let places: HashMap<String, i64> =
        c.constants.iter().enumerate().map(|(i, k)| (k.name.clone(), i as i64)).collect();
    for ((class, method), (i, param)) in fillers {
        let m = class_mut(p, class).methods.iter_mut().find(|m| m.name == *method).expect("it is there");
        m.params[*i].ty = row.clone();
        rewrite_stmts(m.body.as_mut().expect("it has code"), &mut |e| {
            if let ExprKind::Field { obj, class, .. } = &mut e.kind
                && class == name
                && is_local(obj, param)
            {
                *class = held.clone();
                rewrite(obj, &mut |e| e.ty = row.clone());
            }
        });
    }
    everywhere(p, &mut |e| {
        let ExprKind::Field { obj, class, .. } = &mut e.kind else { return };
        if class != name {
            return;
        }
        *class = held.clone();
        let line = e.line;
        let new = |ty: Type, kind: ExprKind| Expr { id: 0, ty, line, kind };
        let index = match &obj.kind {
            ExprKind::Enum { name, .. } => ExprKind::Int(places[name]),
            _ => ExprKind::Op("enum.ordinal".into(), vec![(**obj).clone()]),
        };
        let array = new(ty.clone(), ExprKind::Static { class: name.to_string(), name: all.clone() });
        let index = Box::new(new(Type::I32, index));
        **obj = new(Type::Class(held.clone(), Vec::new()), ExprKind::Index { array: Box::new(array), index });
    });
    p.classes.insert(at + 1, made);
}
