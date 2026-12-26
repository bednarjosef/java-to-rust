//! Objects that only stand for something, `static final Object GONE = new Object();`: each is one of
//! the constants of an enum. So are the objects of a class of the program that are all made for a
//! `static final` and told apart by which one it is: `static final Level HIGH = new Level("high")`.

use crate::dissolve::each_expr;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

const OBJECT: &str = "java.lang.Object";
const MARKER: &str = "java.lang.Object.Marker";

/// Makes constants of such objects; says whether there were any.
pub fn named(p: &mut Closed) -> bool {
    let place = |e: &Expr| match &e.kind {
        ExprKind::Static { class, name } => Some((class.clone(), name.clone())),
        _ => None,
    };
    let made = p.statics.iter().filter(|s| s.init.as_ref().is_some_and(is_made));
    let mut found: Vec<MethodKey> = made.map(|s| (s.class.clone(), s.name.clone())).collect();
    if found.is_empty() || p.classes.contains_key(MARKER) {
        return false;
    }
    let mut other: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| match &e.kind {
        ExprKind::Assign { target, .. } => other.extend(place(target)),
        ExprKind::Op(name, args) if name == "lock" => other.extend(place(&args[0])),
        _ => {}
    });
    found.retain(|k| !other.contains(k));
    if found.is_empty() {
        return false;
    }
    let mut constants: HashMap<MethodKey, String> = HashMap::new();
    for k in &found {
        let many = found.iter().filter(|(_, other)| *other == k.1).count() > 1;
        let short = p.classes.get(&k.0).map_or("", |c| &c.short).to_uppercase();
        let name = if many { format!("{short}_{}", k.1) } else { k.1.clone() };
        if constants.values().any(|n| *n == name) {
            return false;
        }
        constants.insert(k.clone(), name);
    }
    declare(p, found.iter().map(|k| constants[k].clone()).collect());
    let mut named = |e: &mut Expr| {
        if let Some(name) = place(e).and_then(|k| constants.get(&k)) {
            e.kind = ExprKind::Enum { class: MARKER.into(), name: name.clone() };
            e.ty = Type::Class(MARKER.into(), Vec::new());
        }
    };
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut named);
    }
    p.statics.retain(|s| !constants.contains_key(&(s.class.clone(), s.name.clone())));
    for init in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut named);
    }
    for constant in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        constant.args.iter_mut().for_each(|e| rewrite(e, &mut named));
    }
    true
}

/// Makes enums of the classes whose objects are all constants; says whether there were any.
pub fn enums(p: &mut Closed) -> bool {
    let of = |e: &Expr| match &e.ty {
        Type::Class(c, _) => Some(c.clone()),
        _ => None,
    };
    let new = |e: &Expr| matches!(e.kind, ExprKind::New { .. });
    let mut found: HashMap<String, Vec<String>> = HashMap::new();
    for s in p.statics.iter().filter(|s| s.is_final) {
        if let Some(e) = s.init.as_ref().filter(|e| new(e) && e.ty == s.ty)
            && let Some(c) = of(e).filter(|c| *c == s.class)
        {
            found.entry(c).or_default().push(s.name.clone());
        }
    }
    found.retain(|c, _| constant(p, c));
    if found.is_empty() {
        return false;
    }
    // Every other place that makes one, changes one, or asks for more than which one it is.
    let mut compared: HashSet<String> = HashSet::new();
    let mut made: HashMap<String, usize> = HashMap::new();
    let mut other: HashSet<String> = HashSet::new();
    let mut seen: HashSet<MethodKey> = HashSet::new();
    each_expr(p, &mut |e| match &e.kind {
        ExprKind::New { args, .. } => {
            if let Some(c) = of(e) {
                *made.entry(c.clone()).or_default() += 1;
                other.extend((!args.iter().all(literal)).then_some(c));
            }
        }
        ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => match &target.kind {
            ExprKind::Static { class, .. } => other.extend(found.contains_key(class).then(|| class.clone())),
            // Its constructor gives each field its value once.
            ExprKind::Field { class, name, obj } if found.contains_key(class) => {
                let first = matches!(obj.kind, ExprKind::This) && seen.insert((class.clone(), name.clone()));
                other.extend((!first).then(|| class.clone()));
            }
            _ => {}
        },
        ExprKind::Op(name, args) if name == "lock" => other.extend(of(&args[0])),
        ExprKind::Op(_, args) => {
            for a in args {
                match &a.ty {
                    Type::Map(k, _) | Type::Set(k) => {
                        if let Type::Class(c, _) = &**k {
                            compared.insert(c.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } => {
            let null = |e: &Expr| matches!(e.kind, ExprKind::Null);
            if !null(l) && !null(r) {
                compared.extend(of(l).into_iter().chain(of(r)));
            }
        }
        _ => {}
    });
    found.retain(|c, names| compared.contains(c) && !other.contains(c) && made.get(c) == Some(&names.len()));
    if found.is_empty() {
        return false;
    }
    let mut constants: HashMap<String, Vec<Constant>> = HashMap::new();
    p.statics.retain(|s| {
        let Some(Expr { kind: ExprKind::New { ctor, args }, .. }) = &s.init else { return true };
        let taken = found.get(&s.class).is_some_and(|names| names.contains(&s.name));
        if taken {
            let one = Constant { name: s.name.clone(), class: None, ctor: ctor.clone(), args: args.clone() };
            constants.entry(s.class.clone()).or_default().push(one);
        }
        !taken
    });
    for (c, constants) in constants {
        let class = p.classes.get_mut(&c).expect("a class of the program");
        class.kind = ClassKind::Enum;
        class.constants = constants;
    }
    let mut named = |e: &mut Expr| {
        if let ExprKind::Static { class, name } = &e.kind
            && found.get(class).is_some_and(|names| names.contains(name))
        {
            e.kind = ExprKind::Enum { class: class.clone(), name: name.clone() };
        }
    };
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        rewrite_stmts(body, &mut named);
    }
    for init in p.statics.iter_mut().filter_map(|s| s.init.as_mut()) {
        rewrite(init, &mut named);
    }
    for constant in p.classes.values_mut().flat_map(|c| &mut c.constants) {
        constant.args.iter_mut().for_each(|e| rewrite(e, &mut named));
    }
    p.settle();
    true
}

/// Whether objects of the class can be constants: it stands alone, and they have plain values that
/// their constructors only put into the fields.
fn constant(p: &Closed, class: &str) -> bool {
    let Some(c) = p.classes.get(class) else { return false };
    let alone = p.classes.keys().all(|k| k == class || !p.extends(k, class) && !p.extends(class, k));
    let plain = |t: &Type| matches!(t, Type::Str | Type::Bool | Type::Char) || t.is_int() || t.is_float();
    let own = |m: &str| p.methods.contains_key(&(class.to_string(), m.to_string()));
    let mut ctors = p.methods.iter().filter(|(k, m)| k.0 == class && m.kind == MethodKind::Ctor);
    let sets = |s: &Stmt| match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
            matches!(target.kind, ExprKind::Field { .. })
                && (literal(value) || matches!(value.kind, ExprKind::Local(_)))
        }
        _ => false,
    };
    c.kind == ClassKind::Class
        && !c.absent
        && alone
        && c.fields.iter().all(|f| f.is_static || plain(&f.ty))
        && !["equals/1", "hashCode/0", "compareTo/1"].into_iter().any(own)
        && ctors.all(|(_, m)| m.body.iter().flatten().all(sets))
}

fn literal(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
    )
}

fn is_made(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cast(e) => is_made(e),
        ExprKind::New { args, .. } => args.is_empty() && matches!(&e.ty, Type::Class(c, _) if c == OBJECT),
        _ => false,
    }
}

fn declare(p: &mut Closed, names: Vec<String>) {
    let ctor = "<init>/0".to_string();
    let of = Type::Class(MARKER.into(), Vec::new());
    let constants =
        names.into_iter().map(|name| Constant { name, class: None, ctor: ctor.clone(), args: Vec::new() });
    let class = Class {
        absent: false,
        name: MARKER.into(),
        short: "Marker".into(),
        kind: ClassKind::Enum,
        params: Vec::new(),
        is_abstract: false,
        supers: Vec::new(),
        fields: Vec::new(),
        methods: Vec::new(),
        constants: constants.collect(),
        file: String::new(),
        source: None,
        place: p.classes.values().map(|c| c.place).max().unwrap_or(0) + 1,
    };
    p.classes.insert(MARKER.into(), class);
    p.kinds.insert(MARKER.into(), (MARKER.into(), Vec::new()));
    let new = Method {
        name: ctor.clone(),
        short: "<init>".into(),
        kind: MethodKind::Ctor,
        params: Vec::new(),
        ret: of,
        body: Some(Vec::new()),
        tparams: Vec::new(),
        tests: Vec::new(),
        line: 0,
    };
    p.methods.insert((MARKER.into(), ctor), new);
    p.created.insert(MARKER.into());
    p.settle();
}
