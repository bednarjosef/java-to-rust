//! Objects that only stand for something, `static final Object GONE = new Object();`: each is one of
//! the constants of an enum.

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
