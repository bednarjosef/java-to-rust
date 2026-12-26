//! Sorted maps and sets with an order of their own, `new TreeSet<>(comparing(String::length))`: Rust's
//! ask what is in them for its order. So what is in one of these is a type of its own, which holds the
//! value and has the order, `struct ByLength { value: String }`.

use crate::dissolve::Numbers;
use crate::infer::{Facts, Made, Shape, Ty};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use crate::unions::mapped;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// The field with the value.
const VALUE: &str = "value";

/// How many names from an order are in the name of its type at most.
const NAMES: usize = 2;

/// The program with such types, or `None` where it has no such maps and sets.
pub fn improve(p: &Closed, f: &Facts) -> Option<Closed> {
    // The order of each, and what it is an order of.
    let mut found: BTreeMap<u32, Option<(Expr, Type)>> = BTreeMap::new();
    let mut others = HashSet::new();
    each(p, &mut |e| {
        let (ExprKind::Op(name, args), Type::Set(k) | Type::Map(k, _)) = (&e.kind, &e.ty) else { return };
        let Some(t) = f.exprs.get(e.id as usize).copied().flatten() else { return };
        let root = f.root(t.node);
        if matches!(name.as_str(), "map.new_tree_by" | "set.new_tree_by") {
            let known = found.entry(root).or_insert_with(|| Some((args[0].clone(), (**k).clone())));
            if known
                .as_ref()
                .is_some_and(|k| !crate::sorters::is_order(&args[0]) || !crate::sorters::same(&k.0, &args[0]))
            {
                *known = None;
            }
        } else if [".new_", ".copy_", ".of", ".all_of", ".enum_"].iter().any(|n| name.contains(n)) {
            others.insert(root);
        }
    });
    found.retain(|root, order| {
        let node = &f.nodes[*root as usize];
        order.is_some() && !others.contains(root) && node.made.len() == 1 && node.made.contains(&Made::Tree)
    });
    if found.is_empty() {
        return None;
    }
    // Two in the same order have the same type.
    let mut orders: Vec<(String, Expr, Type)> = Vec::new();
    let mut roots = HashMap::new();
    for (root, order) in found {
        let (order, key) = order.expect("looked for above");
        let known = orders.iter().find(|o| o.2 == key && crate::sorters::same(&o.1, &order));
        let class = known.map(|o| o.0.clone()).unwrap_or_else(|| {
            let name = named(p, &order, &orders);
            orders.push((name.clone(), order, key));
            name
        });
        roots.insert(root, class);
    }
    let mut ordered = Ordered { f, roots, method: MethodKey::default() };
    let unknown = ordered.unknown(p);
    ordered.roots.retain(|root, _| !unknown.contains(root));
    if ordered.roots.is_empty() {
        return None;
    }
    let mut out = p.clone();
    let mut numbers = Numbers::take(&mut out);
    for (k, m) in &mut out.methods {
        ordered.method = k.clone();
        for q in &mut m.params {
            q.ty = ordered.local(&q.name, &q.ty);
        }
        if let Some(t) = f.returns.get(k) {
            m.ret = ordered.ty(&m.ret, *t);
        }
        ordered.list(m.body.as_mut().unwrap_or(&mut Vec::new()), &mut numbers);
    }
    for (class, c) in &mut out.classes {
        for x in &mut c.fields {
            if let Some(t) = f.fields.get(&(class.clone(), x.name.clone())) {
                x.ty = ordered.ty(&x.ty, *t);
            }
        }
    }
    for s in &mut out.statics {
        if let Some(t) = f.statics.get(&(s.class.clone(), s.name.clone())) {
            s.ty = ordered.ty(&s.ty, *t);
        }
        s.init.iter_mut().for_each(|e| ordered.expr(e, &mut numbers));
    }
    let used: HashSet<&String> = ordered.roots.values().collect();
    for (name, order, key) in orders.into_iter().filter(|o| used.contains(&o.0)) {
        declare(&mut out, &name, order, key, &mut numbers);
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

/// `ByLength`, for an order that asks for lengths.
fn named(p: &Closed, order: &Expr, others: &[(String, Expr, Type)]) -> String {
    let mut words: Vec<String> = Vec::new();
    walk_expr(
        order,
        &mut |e| {
            let word = match &e.kind {
                ExprKind::Call { method, .. } => method.split('/').next().unwrap_or_default(),
                ExprKind::Field { name, .. } => name,
                ExprKind::Op(name, _) => match name.as_str() {
                    "str.compare_ignore_case" => "letters",
                    "str.len" => "length",
                    "math.abs" => "size",
                    _ => return,
                },
                _ => return,
            };
            let word = word.strip_prefix("get").filter(|w| w.starts_with(char::is_uppercase)).unwrap_or(word);
            let mut letters = word.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            let word = format!("{first}{}", letters.as_str());
            if !word.starts_with("Compare")
                && !words.contains(&word)
                && word.chars().all(char::is_alphanumeric)
            {
                words.push(word);
            }
        },
        &mut |_| {},
    );
    let base = match &words[..] {
        [] => "Sorted".to_string(),
        words => format!("By{}", words[..words.len().min(NAMES)].join("And")),
    };
    let taken = |name: &str| {
        p.classes.values().any(|c| c.name == name || c.short == name) || others.iter().any(|o| o.0 == name)
    };
    let mut name = base.clone();
    let mut n = 2;
    while taken(&name) {
        name = format!("{base}{n}");
        n += 1;
    }
    name
}

/// The type that holds the value and has the order.
fn declare(p: &mut Closed, name: &str, order: Expr, key: Type, numbers: &mut Numbers) {
    let line = order.line;
    let own = Type::Class(name.to_string(), Vec::new());
    let of = |object: Expr, numbers: &mut Numbers| Expr {
        id: numbers.id(),
        ty: key.clone(),
        line,
        kind: ExprKind::Field { obj: object.into(), class: name.to_string(), name: VALUE.into() },
    };
    let this = |numbers: &mut Numbers| Expr { id: numbers.id(), ty: own.clone(), line, kind: ExprKind::This };
    let mut near = p.classes.values().filter(|c| !c.absent);
    let place = near.next().map(|c| (c.file.clone(), c.source.clone(), c.place)).unwrap_or_default();
    let class = Class {
        name: name.to_string(),
        short: name.to_string(),
        kind: ClassKind::Record,
        params: Vec::new(),
        is_abstract: false,
        absent: false,
        supers: Vec::new(),
        fields: vec![Field {
            name: VALUE.into(),
            ty: key.clone(),
            is_static: false,
            is_final: true,
            at: 0,
            init: None,
        }],
        methods: Vec::new(),
        constants: Vec::new(),
        file: place.0,
        source: place.1,
        place: place.2,
    };
    p.classes.insert(name.to_string(), class);
    p.kinds.insert(name.to_string(), (name.to_string(), Vec::new()));
    p.created.insert(name.to_string());
    let mut add = |key: &str, kind, params, ret, body| {
        let short = key.split('/').next().unwrap_or(key).to_string();
        let tparams = Vec::new();
        let m = Method {
            name: key.into(),
            short,
            kind,
            params,
            ret,
            body: Some(body),
            tparams,
            tests: Vec::new(),
            line,
        };
        p.methods.insert((name.to_string(), key.to_string()), m);
        p.declared.insert((name.to_string(), key.to_string()));
    };
    let target = of(this(numbers), numbers);
    let value = Expr { id: numbers.id(), ty: key.clone(), line, kind: ExprKind::Local(VALUE.into()) };
    let assign = ExprKind::Assign { target: target.into(), value: value.into() };
    let assign = Expr { id: numbers.id(), ty: key.clone(), line, kind: assign };
    let params = vec![Param { name: VALUE.into(), ty: key.clone() }];
    let body = vec![Stmt { line, kind: StmtKind::Expr(assign) }];
    add("<init>/1", MethodKind::Ctor, params, own.clone(), body);
    let shown = ExprKind::Op("text".into(), vec![of(this(numbers), numbers)]);
    let shown = Expr { id: numbers.id(), ty: Type::Str, line, kind: shown };
    let body = vec![Stmt { line, kind: StmtKind::Return(Some(shown)) }];
    add("toString/0", MethodKind::Instance, Vec::new(), Type::Str, body);
    let other = Param { name: numbers.name("other"), ty: own.clone() };
    let given = Expr { id: numbers.id(), ty: own.clone(), line, kind: ExprKind::Local(other.name.clone()) };
    let values = vec![of(this(numbers), numbers), of(given, numbers)];
    let body = crate::sorters::compare(order, values, numbers);
    add("compareTo/1", MethodKind::Instance, vec![other], Type::I32, body);
}

/// What an operation makes of what it is given.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// It makes no difference what is in the map or the set.
    Same,
    /// The operand after it is a key.
    Key,
    /// The function at that place gets a key as its first parameter.
    Function(usize),
    /// Both.
    KeyAndFunction,
    /// It gives a key.
    Gives,
    /// It gives a key, or nothing.
    May,
    /// It gives the next one to a key, or nothing.
    KeyMay,
    /// It goes over the keys.
    Walks,
    Unknown,
}

fn role(name: &str, at: usize) -> Role {
    if at > 0 {
        return if matches!((name, at), ("sb.push", 1) | ("out.printf" | "str.format", _)) {
            Role::Same
        } else {
            Role::Unknown
        };
    }
    match name {
        "len" | "is_empty" | "clear" | "map.has_value" | "map.values" | "text" | "out.print"
        | "out.println" | "err.println" => Role::Same,
        "set.add" | "set.remove" | "has" | "map.has" | "map.put" | "map.get" | "map.get_or"
        | "map.remove" | "map.merge" | "map.put_if_absent" => Role::Key,
        "map.compute" | "map.compute_if_absent" | "map.compute_if_present" => Role::KeyAndFunction,
        "for_each" | "remove_if" | "map.for_each" | "map.replace_all" => Role::Function(1),
        "set.first" | "set.last" | "map.first_key" | "map.last_key" => Role::Gives,
        "set.poll_first" | "set.poll_last" => Role::May,
        "set.floor" | "set.ceiling" | "set.higher" | "set.lower" | "map.floor_key" | "map.ceiling_key"
        | "map.higher_key" | "map.lower_key" => Role::KeyMay,
        "stream" => Role::Walks,
        _ => Role::Unknown,
    }
}

struct Ordered<'a> {
    f: &'a Facts,
    /// The maps and sets, by their nodes, with the type that what is in each has.
    roots: HashMap<u32, String>,
    method: MethodKey,
}

impl Ordered<'_> {
    fn class(&self, t: Ty) -> Option<&String> {
        self.roots.get(&self.f.root(t.node)).filter(|_| matches!(self.f.shape(t), Shape::Map | Shape::Set))
    }

    /// The type of what is in it, where the expression is one of them.
    fn of(&self, e: &Expr) -> Option<&String> {
        self.class(self.f.exprs.get(e.id as usize).copied().flatten()?)
    }

    fn root(&self, e: &Expr) -> Option<u32> {
        self.of(e)?;
        self.f.exprs[e.id as usize].map(|t| self.f.root(t.node))
    }

    /// The map in `map.keys()` and `map.entries()`.
    fn viewed<'e>(&self, e: &'e Expr) -> Option<(&'e Expr, bool)> {
        let ExprKind::Op(name, args) = &e.kind else { return None };
        let entries = name == "map.entries";
        (entries || name == "map.keys")
            .then(|| args.first().map(|m| (m, entries)))
            .flatten()
            .filter(|m| self.of(m.0).is_some())
    }

    /// Those that something asks in a way that is not known here.
    fn unknown(&self, p: &Closed) -> HashSet<u32> {
        let mut unknown = HashSet::new();
        // What goes over the keys or the entries, by the expression's number.
        let mut walked: HashSet<ExprId> = HashSet::new();
        for m in p.methods.values() {
            walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| match &s.kind {
                StmtKind::Each { name, over, body, .. } => {
                    if let Some((_, entries)) = self.viewed(over)
                        && (!entries || only_parts(body, name))
                    {
                        walked.insert(over.id);
                    }
                }
                StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) if name == "add_all" => {
                    walked.extend(args.first().map(|a| a.id));
                }
                _ => {}
            });
        }
        each(p, &mut |e| match &e.kind {
            ExprKind::Op(name, args) => {
                if let Some((_, entries)) = args.first().and_then(|a| self.viewed(a))
                    && (matches!(name.as_str(), "len" | "is_empty")
                        || !entries && matches!(name.as_str(), "has" | "stream" | "for_each"))
                {
                    walked.insert(args[0].id);
                }
                for (i, a) in args.iter().enumerate() {
                    let Some(root) = self.root(a) else { continue };
                    let role = role(name, i);
                    let function = match role {
                        Role::Function(at) => Some(&args[at]),
                        Role::KeyAndFunction => Some(&args[2]),
                        _ => None,
                    };
                    let known = function.is_none_or(|f| matches!(f.kind, ExprKind::Lambda { .. }));
                    let view = matches!(name.as_str(), "map.keys" | "map.entries")
                        || name == "add_all" && walked.contains(&a.id);
                    if !known || role == Role::Unknown && !view {
                        unknown.insert(root);
                    }
                }
            }
            ExprKind::Cast(inner) | ExprKind::Is { e: inner, .. } => unknown.extend(self.root(inner)),
            _ => {}
        });
        each(p, &mut |e| {
            if let Some((map, _)) = self.viewed(e)
                && !walked.contains(&e.id)
            {
                unknown.extend(self.root(map));
            }
        });
        unknown
    }

    fn ty(&self, ty: &Type, t: Ty) -> Type {
        let args = self.f.args_as(t, ty);
        let class = self.class(t);
        match ty {
            Type::Fn(params, ret) if args.len() > params.len() => {
                let ps = params.iter().zip(&args).map(|(q, t)| self.ty(q, *t)).collect();
                Type::Fn(ps, self.ty(ret, args[params.len()]).into())
            }
            Type::Boxed(_) | Type::Class(..) | Type::Fn(..) => ty.clone(),
            _ => {
                let mut args = args.into_iter();
                let mut ty = ty.map(&mut |ty| args.next().map_or_else(|| ty.clone(), |t| self.ty(ty, t)));
                if let (Some(class), Type::Set(k) | Type::Map(k, _)) = (class, &mut ty) {
                    **k = Type::Class(class.clone(), Vec::new());
                }
                ty
            }
        }
    }

    fn local(&self, name: &str, ty: &Type) -> Type {
        let known = self.f.locals.get(&(self.method.clone(), name.to_string()));
        known.map_or_else(|| ty.clone(), |t| self.ty(ty, *t))
    }

    fn list(&self, body: &mut Vec<Stmt>, numbers: &mut Numbers) {
        for s in body {
            self.stmt(s, numbers);
        }
    }

    fn stmt(&self, s: &mut Stmt, numbers: &mut Numbers) {
        // `things.addAll(others)`: each of them gets the order.
        if let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), line, .. }) = &mut s.kind
            && name == "add_all"
            && let Some(class) = self.of(&args[0]).cloned()
            && let Type::List(k) | Type::Set(k) = args[1].ty.clone()
        {
            let line = *line;
            let mut over = args.pop().expect("two operands");
            let mut to = args.pop().expect("two operands");
            self.expr(&mut over, numbers);
            self.expr(&mut to, numbers);
            let name = numbers.name("item");
            let item = Expr { id: numbers.id(), ty: (*k).clone(), line, kind: ExprKind::Local(name.clone()) };
            let add = ExprKind::Op("set.add".into(), vec![to, wrapped(item, &class, numbers)]);
            let add = Expr { id: numbers.id(), ty: Type::Bool, line, kind: add };
            let body = vec![Stmt { line, kind: StmtKind::Expr(add) }];
            s.kind = StmtKind::Each { label: None, name, ty: *k, over, body };
            return;
        }
        // `things.pollFirst();`: nobody asks for what it gives.
        if let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), ty, .. }) = &mut s.kind
            && role(name, 0) == Role::May
            && let Some(class) = self.of(&args[0]).cloned()
        {
            self.expr(&mut args[0], numbers);
            *ty = Type::Class(class, Vec::new());
            return;
        }
        match &mut s.kind {
            StmtKind::Let { name, ty, .. } => *ty = self.local(name, ty),
            StmtKind::Each { name, ty, over, body, .. } => {
                let view = self.viewed(over);
                let entries = view.is_some_and(|v| v.1);
                let class = self.of(over).or_else(|| view.and_then(|v| self.of(v.0))).cloned();
                match (class, entries) {
                    (Some(class), false) => {
                        inside(body, name, &class, numbers);
                        *ty = Type::Class(class, Vec::new());
                    }
                    (Some(class), true) => {
                        parts(body, name, &class, numbers);
                        if let Type::Entry(k, _) = ty {
                            **k = Type::Class(class, Vec::new());
                        }
                    }
                    (None, _) => *ty = self.local(name, ty),
                }
            }
            StmtKind::Try { resources, catches, .. } => {
                resources.iter_mut().for_each(|r| r.ty = self.local(&r.name, &r.ty));
                catches.iter_mut().for_each(|c| c.ty = self.local(&c.name, &c.ty));
            }
            _ => {}
        }
        own_exprs(s, &mut |e| self.expr(e, numbers));
        own_bodies(s, &mut |body| self.list(body, numbers));
    }

    fn expr(&self, e: &mut Expr, numbers: &mut Numbers) {
        let own = self.f.exprs.get(e.id as usize).copied().flatten();
        let view = self.viewed(e).and_then(|(m, entries)| self.of(m).cloned().map(|c| (c, entries)));
        let first = match &e.kind {
            ExprKind::Op(name, args) => args.first().and_then(|a| {
                let of = self.of(a).or_else(|| self.viewed(a).and_then(|v| self.of(v.0)));
                of.cloned().map(|class| (class, role(name, 0)))
            }),
            _ => None,
        };
        if let ExprKind::Lambda { params, .. } = &mut e.kind {
            params.iter_mut().for_each(|q| q.ty = self.local(&q.name, &q.ty));
        }
        children_mut(e, &mut |e| self.expr(e, numbers), &mut |_| {});
        children_mut(e, &mut |_| {}, &mut |body| self.list(body, numbers));
        if let Some(t) = own {
            e.ty = self.ty(&e.ty, t);
        }
        if let (Some((class, entries)), Type::Set(k) | Type::List(k)) = (view, &mut e.ty) {
            let class = Type::Class(class, Vec::new());
            match &mut **k {
                Type::Entry(key, _) if entries => **key = class,
                k => *k = class,
            }
        }
        // What is in it knows its order now.
        if let ExprKind::Op(name, args) = &mut e.kind
            && let Some(plain) = name.strip_suffix("_by").filter(|n| n.ends_with(".new_tree"))
            && own.is_some_and(|t| self.class(t).is_some())
        {
            (*name, *args) = (plain.to_string(), Vec::new());
        }
        let Some((class, role)) = first else { return };
        let key = |args: &mut Vec<Expr>, numbers: &mut Numbers| {
            let given = args.remove(1);
            args.insert(1, wrapped(given, &class, numbers));
        };
        let line = e.line;
        let ExprKind::Op(_, args) = &mut e.kind else { return };
        match role {
            Role::Key => key(args, numbers),
            Role::Function(at) => function(&mut args[at], &class, numbers),
            Role::KeyAndFunction => {
                key(args, numbers);
                function(&mut args[2], &class, numbers);
            }
            Role::Gives => {
                let ty = std::mem::replace(&mut e.ty, Type::Class(class.clone(), Vec::new()));
                let new = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Null };
                let given = std::mem::replace(e, new);
                *e = value(given, &class, ty, numbers);
            }
            Role::May | Role::KeyMay => {
                if role == Role::KeyMay {
                    key(args, numbers);
                }
                let ty = std::mem::replace(&mut e.ty, Type::Class(class.clone(), Vec::new()));
                let new = Expr { id: numbers.id(), ty: ty.clone(), line, kind: ExprKind::Null };
                let given = std::mem::replace(e, new);
                *e = mapped(given, ty.clone(), |given| value(given, &class, ty, numbers));
                renumber(e, numbers);
            }
            Role::Walks => {
                let Type::Stream(k) = e.ty.clone() else { return };
                let held = Type::Class(class.clone(), Vec::new());
                e.ty = Type::Stream(held.clone().into());
                let name = numbers.name("held");
                let of =
                    Expr { id: numbers.id(), ty: held.clone(), line, kind: ExprKind::Local(name.clone()) };
                let gives = value(of, &class, (*k).clone(), numbers);
                let kind = ExprKind::Lambda {
                    params: vec![Param { name, ty: held.clone() }],
                    body: vec![Stmt { line, kind: StmtKind::Return(Some(gives)) }],
                    method: None,
                };
                let ty = Type::Fn(vec![held], k.clone());
                let function = Expr { id: numbers.id(), ty, line, kind };
                let new = Expr { id: numbers.id(), ty: Type::Stream(k), line, kind: ExprKind::Null };
                let old = std::mem::replace(e, new);
                e.kind = ExprKind::Op("stream.map".into(), vec![old, function]);
            }
            Role::Same | Role::Unknown => {}
        }
    }
}

/// `ByLength { value: key }`
fn wrapped(key: Expr, class: &str, numbers: &mut Numbers) -> Expr {
    let (line, ty) = (key.line, Type::Class(class.to_string(), Vec::new()));
    Expr { id: numbers.id(), ty, line, kind: ExprKind::New { ctor: "<init>/1".into(), args: vec![key] } }
}

/// `held.value`
fn value(held: Expr, class: &str, ty: Type, numbers: &mut Numbers) -> Expr {
    let line = held.line;
    let kind = ExprKind::Field { obj: held.into(), class: class.to_string(), name: VALUE.into() };
    Expr { id: numbers.id(), ty, line, kind }
}

fn renumber(e: &mut Expr, numbers: &mut Numbers) {
    rewrite(e, &mut |e| {
        if e.id == 0 {
            e.id = numbers.id();
        }
    });
}

/// The function gets what holds the key, and looks into it.
fn function(f: &mut Expr, class: &str, numbers: &mut Numbers) {
    let ExprKind::Lambda { params, body, .. } = &mut f.kind else { return };
    let Some(q) = params.first_mut() else { return };
    inside(body, &q.name, class, numbers);
    q.ty = Type::Class(class.to_string(), Vec::new());
    if let Type::Fn(from, _) = &mut f.ty
        && let Some(from) = from.first_mut()
    {
        *from = Type::Class(class.to_string(), Vec::new());
    }
}

/// What the statements say of the key is said of the value in what the local is now.
fn inside(body: &mut Vec<Stmt>, name: &str, class: &str, numbers: &mut Numbers) {
    let held = Type::Class(class.to_string(), Vec::new());
    rewrite_stmts(body, &mut |e| {
        if matches!(&e.kind, ExprKind::Local(n) if n == name) && e.ty != held {
            let ty = e.ty.clone();
            let of = Expr { id: numbers.id(), ty: held.clone(), line: e.line, kind: e.kind.clone() };
            *e = value(of, class, ty, numbers);
        }
    });
}

/// The same for the key of an entry.
fn parts(body: &mut Vec<Stmt>, name: &str, class: &str, numbers: &mut Numbers) {
    let held = Type::Class(class.to_string(), Vec::new());
    rewrite_stmts(body, &mut |e| {
        if let Type::Entry(k, _) = &mut e.ty
            && matches!(&e.kind, ExprKind::Local(n) if n == name)
        {
            **k = held.clone();
        }
        if let ExprKind::Op(op, args) = &e.kind
            && op == "entry.key"
            && matches!(&args[0].kind, ExprKind::Local(n) if n == name)
        {
            let ty = std::mem::replace(&mut e.ty, held.clone());
            let new = Expr { id: numbers.id(), ty: ty.clone(), line: e.line, kind: ExprKind::Null };
            let key = std::mem::replace(e, new);
            *e = value(key, class, ty, numbers);
        }
    });
}

/// Whether the statements ask the entry only for its key and its value.
fn only_parts(body: &[Stmt], name: &str) -> bool {
    let (mut all, mut known) = (0, 0);
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    walk(
        body,
        &mut |e| {
            all += usize::from(is(e));
            if let ExprKind::Op(op, args) = &e.kind {
                known += usize::from(matches!(op.as_str(), "entry.key" | "entry.value") && is(&args[0]));
            }
        },
        &mut |_| {},
    );
    all == known
}
