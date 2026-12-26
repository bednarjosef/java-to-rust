//! A map that is written out and only looked into is a function from its keys to its values.

use super::{Known, Name, listed};
use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::{Closed, Static};
use crate::unions::singular;
use hashbrown::HashMap;

/// How many keys such a function has at most.
const MANY: usize = 200;

/// Whether the code only reads the table, once a block has put its values there: of what is under a
/// key, or also of all that it has, where that comes in no order.
pub fn only_read(p: &Closed, table: &Static, all: bool) -> bool {
    let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Static { class, name } if *class == table.class && *name == table.name);
    let (mut met, mut good) = (0, 0);
    let mut see = |e: &Expr| {
        met += usize::from(is_it(e));
        if let ExprKind::Op(op, args) = &e.kind {
            let looks = match op.as_str() {
                "map.get" | "map.get_or" | "map.has" => true,
                "len" | "is_empty" | "map.keys" | "map.values" | "map.entries" => all,
                _ => false,
            };
            good += usize::from(looks && args.first().is_some_and(is_it));
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(init, &mut see, &mut |_| {});
    }
    met == good
}

/// What is known of a table while the program is read.
#[derive(Default)]
struct Table {
    met: usize,
    good: usize,
    /// Whether something asks for a value that may be missing, or whether there is one.
    open: bool,
    /// What the code wants in place of a value that is missing.
    other: Vec<Expr>,
    /// The names of what it is asked for.
    asked: Vec<String>,
}

pub fn improve(p: &mut Closed, known: &Known) {
    let mut tables: HashMap<Name, Table> = HashMap::new();
    for s in p.statics.iter().filter(|s| s.is_final) {
        if let (Type::Map(key, _), Some(Expr { kind: ExprKind::Op(op, items), .. })) = (&s.ty, &s.init)
            && op == "map.of"
            && let items = listed(items)
            && (2..=2 * MANY).contains(&items.len())
            && items.iter().step_by(2).all(|k| known.has(k))
            && items.iter().skip(1).step_by(2).all(|v| known.has(v) || is_list(v, known))
            && is_key(p, key)
            && items.iter().step_by(2).all(|k| as_key(k).is_some())
        {
            tables.insert((s.class.clone(), s.name.clone()), Table::default());
        }
    }
    if tables.is_empty() {
        return;
    }
    let mut see = |e: &Expr| match &e.kind {
        ExprKind::Static { class, name } => {
            if let Some(t) = tables.get_mut(&(class.clone(), name.clone())) {
                t.met += 1;
            }
        }
        ExprKind::Op(op, args) if matches!(op.as_str(), "map.get" | "map.get_or" | "map.has") => {
            let ExprKind::Static { class, name } = &args[0].kind else { return };
            let Some(t) = tables.get_mut(&(class.clone(), name.clone())) else { return };
            let Type::Map(of, _) = &args[0].ty else { return };
            t.good += usize::from(is_asked(&args[1], of));
            match args.get(2) {
                Some(other) if known.has(other) || is_list(other, known) => t.other.push(other.clone()),
                _ => t.open = true,
            }
            if let ExprKind::Local(n) | ExprKind::Field { name: n, .. } = &bare(&args[1]).kind {
                t.asked.push(n.split('#').next().unwrap_or(n).to_string());
            }
        }
        _ => {}
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    for init in p.statics.iter().filter_map(|s| s.init.as_ref()) {
        walk_expr(init, &mut see, &mut |_| {});
    }
    tables.retain(|_, t| t.met == t.good && t.met > 0);
    if tables.is_empty() {
        return;
    }
    let mut numbers = Numbers::take(p);
    let mut made: HashMap<Name, (String, bool)> = HashMap::new();
    for s in std::mem::take(&mut p.statics) {
        let name = (s.class.clone(), s.name.clone());
        let Some(t) = tables.remove(&name) else {
            p.statics.push(s);
            continue;
        };
        let same = |a: &Expr, b: &Expr| format!("{:?}", bare(a).kind) == format!("{:?}", bare(b).kind);
        let other = t.other.first().filter(|o| !t.open && t.other.iter().all(|e| same(e, o)));
        let method = function(p, &s, other, &t.asked, &mut numbers);
        let key = (s.class.clone(), method.name.clone());
        p.declared.insert(key.clone());
        p.methods.insert(key, method.clone());
        made.insert(name, (method.name, other.is_some()));
    }
    let mut change = |e: &mut Expr| {
        let ExprKind::Op(op, args) = &e.kind else { return };
        if !matches!(op.as_str(), "map.get" | "map.get_or" | "map.has") {
            return;
        }
        let ExprKind::Static { class, name } = &args[0].kind else { return };
        let Some((method, sure)) = made.get(&(class.clone(), name.clone())) else { return };
        let Type::Map(_, value) = &args[0].ty else { return };
        let mut make = |ty: Type, kind: ExprKind| Expr { id: numbers.id(), ty, line: e.line, kind };
        let call = ExprKind::Call {
            class: class.clone(),
            on: None,
            method: method.clone(),
            recv: None,
            args: vec![bare(&args[1]).clone()],
            direct: true,
            targs: Vec::new(),
        };
        let call = make((**value).clone(), call);
        e.kind = match (op.as_str(), args.get(2)) {
            ("map.has", _) => {
                let none = make(Type::Null, ExprKind::Null);
                ExprKind::Binary { op: BinOp::Ne, l: Box::new(call), r: Box::new(none) }
            }
            (_, Some(other)) if !sure => {
                let found =
                    make(Type::Opt(value.clone()), ExprKind::Op("opt.of_nullable".into(), vec![call]));
                ExprKind::Op("opt.or_else".into(), vec![found, other.clone()])
            }
            _ => call.kind,
        };
    };
    for m in p.methods.values_mut() {
        if let Some(body) = &mut m.body {
            rewrite_stmts(body, &mut change);
        }
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut change));
    numbers.give_back(p);
}

/// Whether it is a list of what is written out, which nothing can change.
fn is_list(e: &Expr, known: &Known) -> bool {
    matches!(&e.kind, ExprKind::Op(op, items) if op == "list.of" && listed(items).iter().all(|i| known.has(i)))
}

/// Without what puts it into a box.
fn bare(e: &Expr) -> &Expr {
    match (&e.kind, &e.ty) {
        (ExprKind::Cast(inner), Type::Boxed(ty)) if **ty == inner.ty => bare(inner),
        _ => e,
    }
}

/// Whether a pattern can name the values of the type.
fn is_key(p: &Closed, ty: &Type) -> bool {
    match ty {
        Type::Str => true,
        Type::Boxed(ty) => ty.is_int() || **ty == Type::Char,
        Type::Class(c, _) => p.classes.get(c).is_some_and(|c| !c.constants.is_empty()),
        _ => false,
    }
}

/// The key as a pattern has it.
fn as_key(e: &Expr) -> Option<&Expr> {
    let e = bare(e);
    let written = |e: &Expr| {
        matches!(
            e.kind,
            ExprKind::Int(_)
                | ExprKind::Char(_)
                | ExprKind::Str(_)
                | ExprKind::Enum { .. }
                | ExprKind::Static { .. }
        )
    };
    (written(e) || matches!(&e.kind, ExprKind::Unary { op: UnOp::Neg, e } if written(e))).then_some(e)
}

/// Whether it is asked for one of its keys, and not for a value of another type.
fn is_asked(e: &Expr, key: &Type) -> bool {
    let e = bare(e);
    match key {
        Type::Boxed(key) => e.ty == **key,
        key => e.ty == *key,
    }
}

/// The function that gives the value under a key: `other` where there is none, or nothing.
fn function(p: &Closed, s: &Static, other: Option<&Expr>, asked: &[String], numbers: &mut Numbers) -> Method {
    let Some(Expr { kind: ExprKind::Op(_, items), ty: Type::Map(key, value), line, .. }) = &s.init else {
        unreachable!("it is a map that is written out")
    };
    let (line, items) = (*line, listed(items));
    let key = match &**key {
        Type::Boxed(ty) => ty,
        _ => key,
    };
    let param = param(p, key, asked);
    let mut make = |ty: &Type, kind: ExprKind| Expr { id: numbers.id(), ty: ty.clone(), line, kind };
    let gives = |pat: Pat, e: Expr| {
        let body = vec![Stmt { line, kind: StmtKind::Yield(e) }];
        Arm { pats: vec![pat], guard: None, body }
    };
    let mut arms: Vec<Arm> = Vec::new();
    // Keys with the same value share an arm.
    let mut places: HashMap<String, usize> = HashMap::new();
    for pair in items.chunks(2) {
        let pat = Pat::Const(as_key(&pair[0]).expect("a key that a pattern can name").clone());
        let same = format!("{:?}", bare(&pair[1]).kind);
        match places.get(&same) {
            Some(i) => arms[*i].pats.push(pat),
            None => {
                places.insert(same, arms.len());
                arms.push(gives(pat, pair[1].clone()));
            }
        }
    }
    let all = matches!(&**key, Type::Class(c, _) if p.classes[c].constants.len() * 2 == items.len());
    if !all {
        let none = make(&Type::Null, ExprKind::Null);
        arms.push(gives(Pat::Default, other.cloned().unwrap_or(none)));
    }
    let subject = Box::new(make(key, ExprKind::Local(param.clone())));
    let body = make(value, ExprKind::Match { subject, arms });
    let short = name(p, &s.name);
    Method {
        name: format!("{short}/1"),
        short,
        kind: MethodKind::Static,
        params: vec![Param { name: param, ty: (**key).clone() }],
        ret: (**value).clone(),
        body: Some(vec![Stmt { line, kind: StmtKind::Return(Some(body)) }]),
        tparams: Vec::new(),
        tests: Vec::new(),
        line,
    }
}

/// `SIZES` is `size`, if no other function is.
fn name(p: &Closed, table: &str) -> String {
    let whole = table.to_lowercase();
    let taken = |name: &str| {
        p.methods
            .iter()
            .any(|((_, of), m)| crate::generate::snake(&m.short) == name || *of == format!("{name}/1"))
    };
    let one = singular(&whole);
    [one.clone(), whole.clone(), format!("{one}_of")].into_iter().find(|n| !taken(n)).unwrap_or_else(|| {
        (2..).map(|i| format!("{whole}{i}")).find(|n| !taken(n)).expect("some name is free")
    })
}

/// What the key is called: what those who ask have it under, if that is one name.
fn param(p: &Closed, key: &Type, asked: &[String]) -> String {
    if let Some(first) = asked.first()
        && asked.iter().all(|n| n == first)
    {
        return first.clone();
    }
    match key {
        Type::Class(c, _) => {
            let short = crate::generate::snake(&p.classes[c].short);
            short.rsplit('_').next().unwrap_or(&short).to_string()
        }
        Type::Str => "name".into(),
        Type::Char => "c".into(),
        _ => "n".into(),
    }
}
