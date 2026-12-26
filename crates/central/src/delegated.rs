//! Constructors that hand everything on to a longer one: `Way(String text) { this(text, 0, true); }`.
//! In Rust, whoever makes the object calls the longer one with those values. Where they are worked out,
//! or more is done after it, the constructor becomes a function of the class that calls the longer one
//! and gives the object. A constructor of a few lines is written out where another one calls it.

use crate::generate::with;
use crate::ir::*;
use hashbrown::HashMap;

/// How many statements make a constructor a long one.
const LONG: usize = 8;

type Key = (String, String);

enum Way {
    /// The longer one, and what it gets, which only names parameters or is constant.
    Direct(String, Vec<Expr>),
    /// The name of the function.
    Function(String),
}

pub fn improve(p: &mut Program) {
    let mut ways: HashMap<Key, Way> = HashMap::new();
    let mut made: Vec<(usize, Method)> = Vec::new();
    for (i, c) in p.classes.iter().enumerate() {
        if !matches!(c.kind, ClassKind::Class | ClassKind::Record) || c.is_abstract {
            continue;
        }
        for m in c.methods.iter().filter(|m| m.kind == MethodKind::Ctor) {
            let Some((ctor, args, rest)) = hands_on(c, m) else { continue };
            let way = if rest.is_empty() && plain(m, args) {
                Way::Direct(ctor.clone(), args.to_vec())
            } else {
                let f = function(c, m, ctor, args, rest);
                let name = f.name.clone();
                made.push((i, f));
                Way::Function(name)
            };
            ways.insert((c.name.clone(), m.name.clone()), way);
        }
    }
    if ways.is_empty() {
        return;
    }
    for (i, f) in made {
        p.classes[i].methods.push(f);
    }
    let mut each = |e: &mut Expr| {
        // The longer one can hand on to one that is longer still.
        while let Some(kind) = instead(e, &ways) {
            e.kind = kind;
        }
    };
    for c in &mut p.classes {
        c.fields.iter_mut().filter_map(|f| f.init.as_mut()).for_each(|e| rewrite(e, &mut each));
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, &mut each));
        c.methods.iter_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, &mut each));
    }
}

/// The long constructor of the class that this one calls, what it gets, and what comes after that.
fn hands_on<'a>(c: &'a Class, m: &'a Method) -> Option<(&'a String, &'a [Expr], &'a [Stmt])> {
    let (first, rest) = m.body.as_deref()?.split_first()?;
    let StmtKind::Construct { on: Type::Class(on, _), ctor, args } = &first.kind else { return None };
    let longer = c.methods.iter().find(|m| m.kind == MethodKind::Ctor && m.name == *ctor)?;
    let mut all = 0;
    walk(longer.body.as_deref()?, &mut |_| {}, &mut |_| all += 1);
    let mut fine = *on == c.name && (all >= LONG || hands_on(c, longer).is_some());
    let mut look = |e: &Expr| fine &= !matches!(e.kind, ExprKind::Lambda { .. });
    walk(rest, &mut look, &mut |_| {});
    let mut ends = false;
    walk(rest, &mut |_| {}, &mut |s| ends |= matches!(s.kind, StmtKind::Return(_)));
    (fine && !ends).then_some((ctor, args, rest))
}

/// Whether the caller can work the values out as well: each parameter is there once, in its order,
/// among constants.
fn plain(m: &Method, args: &[Expr]) -> bool {
    let mut params = m.params.iter();
    let ordered = args.iter().all(|a| match &a.kind {
        ExprKind::Local(n) => params.next().is_some_and(|q| q.name == *n),
        ExprKind::Null | ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) => true,
        ExprKind::Char(_) | ExprKind::Str(_) | ExprKind::Enum { .. } | ExprKind::Static { .. } => true,
        // An empty container.
        ExprKind::Op(_, args) => args.is_empty(),
        _ => false,
    });
    ordered && params.next().is_none()
}

fn own_type(c: &Class) -> Type {
    Type::Class(c.name.clone(), c.params.iter().cloned().map(Type::Var).collect())
}

fn function(c: &Class, m: &Method, ctor: &str, args: &[Expr], rest: &[Stmt]) -> Method {
    let of = own_type(c);
    let expr = |kind| Expr { id: 0, ty: of.clone(), line: m.line, kind };
    let new = expr(ExprKind::New { ctor: ctor.to_string(), args: args.to_vec() });
    let stmt = |kind| Stmt { line: m.line, kind };
    let mut body = Vec::new();
    if rest.is_empty() {
        body.push(stmt(StmtKind::Return(Some(new))));
    } else {
        let name = "made#d".to_string();
        body.push(stmt(StmtKind::Let { name: name.clone(), ty: of.clone(), init: Some(new) }));
        let mut rest = rest.to_vec();
        rewrite_stmts(&mut rest, &mut |e| {
            if matches!(e.kind, ExprKind::This) {
                e.kind = ExprKind::Local(name.clone());
            }
        });
        body.append(&mut rest);
        body.push(stmt(StmtKind::Return(Some(expr(ExprKind::Local(name.clone()))))));
    }
    let short = if m.params.is_empty() { "usual".to_string() } else { with(&m.params) };
    Method {
        name: m.name.replace("<init>", &short),
        short,
        kind: MethodKind::Static,
        params: m.params.clone(),
        ret: of.clone(),
        body: Some(body),
        ..m.clone()
    }
}

fn instead(e: &Expr, ways: &HashMap<Key, Way>) -> Option<ExprKind> {
    let ExprKind::New { ctor, args: given } = &e.kind else { return None };
    let Type::Class(class, _) = &e.ty else { return None };
    Some(match ways.get(&(class.clone(), ctor.clone()))? {
        Way::Direct(longer, args) => {
            let mut given = given.iter();
            let args = args.iter().map(|a| match &a.kind {
                ExprKind::Local(_) => given.next().expect("one for each parameter").clone(),
                _ => Expr { line: e.line, ..a.clone() },
            });
            ExprKind::New { ctor: longer.clone(), args: args.collect() }
        }
        Way::Function(name) => ExprKind::Call {
            class: class.clone(),
            on: Some(e.ty.clone()),
            method: name.clone(),
            recv: None,
            args: given.clone(),
            direct: false,
            targs: Vec::new(),
        },
    })
}
