//! What the constants of an enum are made with to run it later: `PLUS("+", (a, b) -> a + b)`. In Rust
//! the function that asks for it says what each constant does:
//! `match self { Op::Plus => a + b, Op::Minus => a - b }`.

use crate::dissolve::Numbers;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns, declared, rename};
use hashbrown::HashMap;
use std::collections::BTreeMap;

type Field = (String, String);

/// What each constant, by its name, has in a field.
type Functions = Vec<(String, Expr)>;

/// The places that read a field.
#[derive(Default)]
struct Uses {
    reads: usize,
    /// Those that call what is there, by the method that they are in.
    calls: Vec<MethodKey>,
}

/// Writes the functions that all constants of an enum have in a field where they are asked for, and
/// says whether there were any.
pub fn choose(p: &mut Closed) -> bool {
    let of = |c: &Class| -> Vec<Field> {
        let functions = c.fields.iter().filter(|f| matches!(f.ty, Type::Fn(..)));
        functions.map(|f| (c.name.clone(), f.name.clone())).collect()
    };
    let enums = p.classes.values().filter(|c| !c.constants.is_empty());
    let mut uses: BTreeMap<Field, Uses> = enums.flat_map(of).map(|f| (f, Uses::default())).collect();
    if uses.is_empty() {
        return false;
    }
    let mut written: HashMap<Field, usize> = HashMap::new();
    for (k, m) in &p.methods {
        let see = &mut |e: &Expr| match &e.kind {
            ExprKind::Field { class, name, .. } => {
                if let Some(u) = uses.get_mut(&(class.clone(), name.clone())) {
                    u.reads += 1;
                }
            }
            ExprKind::Op(op, args) if op == "call" => {
                if let ExprKind::Field { class, name, .. } = &without_casts(&args[0]).kind
                    && let Some(u) = uses.get_mut(&(class.clone(), name.clone()))
                {
                    u.calls.push(k.clone());
                }
            }
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                if let ExprKind::Field { class, name, .. } = &target.kind {
                    *written.entry((class.clone(), name.clone())).or_default() += 1;
                }
            }
            _ => {}
        };
        walk(m.body.as_deref().unwrap_or_default(), see, &mut |_| {});
    }
    for s in &p.statics {
        let see = &mut |e: &Expr| {
            if let ExprKind::Field { class, name, .. } = &e.kind
                && let Some(u) = uses.get_mut(&(class.clone(), name.clone()))
            {
                u.reads += 1;
            }
        };
        s.init.iter().for_each(|e| walk_expr(e, see, &mut |_| {}));
    }
    // The constructor writes it, once, and all others call it.
    uses.retain(|f, u| written.get(f) == Some(&1) && u.reads == u.calls.len() + 1 && !u.calls.is_empty());
    let found: Vec<(Field, Vec<MethodKey>, Functions)> =
        uses.into_iter().filter_map(|(f, u)| functions(p, &f).map(|all| (f, u.calls, all))).collect();
    if found.is_empty() {
        return false;
    }
    let mut numbers = Numbers::take(p);
    let mut names: HashMap<Field, MethodKey> = HashMap::new();
    for (f, calls, all) in found {
        if let [only] = &calls[..]
            && let Some(body) = in_place(p, &f, only, &all, &mut numbers)
        {
            p.methods.get_mut(only).expect("a method that calls it").body = Some(body);
            continue;
        }
        let Type::Fn(params, ret) = field_type(p, &f) else { continue };
        let mut name = f.1.clone();
        while p.declared.contains(&(f.0.clone(), format!("{name}/{}", params.len())))
            || p.methods.contains_key(&(f.0.clone(), format!("{name}/{}", params.len())))
        {
            name.push_str("Of");
        }
        let ExprKind::Lambda { params, .. } = &all[0].1.kind else { continue };
        let params: Vec<Param> =
            params.iter().map(|q| Param { name: numbers.name(&q.name), ty: q.ty.clone() }).collect();
        let args: Vec<ExprKind> = params.iter().map(|q| ExprKind::Local(q.name.clone())).collect();
        let key = (f.0.clone(), format!("{name}/{}", params.len()));
        let line = all[0].1.line;
        let body = vec![each(&f, &all, &args, &[], line, &mut numbers)];
        let method = Method {
            name: key.1.clone(),
            short: name,
            kind: MethodKind::Instance,
            params,
            ret: *ret,
            body: Some(body),
            tparams: Vec::new(),
            tests: Vec::new(),
            line,
        };
        p.declared.insert(key.clone());
        p.methods.insert(key.clone(), method);
        names.insert(f, key);
    }
    for m in p.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            let ExprKind::Op(op, args) = &mut e.kind else { return };
            if op != "call" {
                return;
            }
            let ExprKind::Field { obj, class, name } = &without_casts(&args[0]).kind else { return };
            let Some(key) = names.get(&(class.clone(), name.clone())) else { return };
            let recv = Some(obj.clone());
            args.remove(0);
            e.kind = ExprKind::Call {
                class: key.0.clone(),
                on: None,
                method: key.1.clone(),
                recv,
                args: std::mem::take(args),
                direct: false,
                targs: Vec::new(),
            };
        });
    }
    numbers.give_back(p);
    p.settle();
    true
}

fn field_type(p: &Closed, f: &Field) -> Type {
    let field = p.classes[&f.0].fields.iter().find(|x| x.name == f.1);
    field.map_or(Type::Null, |x| x.ty.clone())
}

fn without_casts(e: &Expr) -> &Expr {
    if let ExprKind::Cast(inner) = &e.kind { without_casts(inner) } else { e }
}

/// What each constant has in the field: functions that use nothing but what they are given.
fn functions(p: &Closed, f: &Field) -> Option<Functions> {
    let class = &p.classes[&f.0];
    let mut out = Vec::new();
    for k in &class.constants {
        let m = p.methods.get(&(f.0.clone(), k.ctor.clone()))?;
        let body = m.body.as_deref()?;
        let value = body.iter().find_map(|s| match &s.kind {
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => match &target.kind {
                ExprKind::Field { name, .. } if *name == f.1 => Some(without_casts(value)),
                _ => None,
            },
            _ => None,
        })?;
        let value = match &value.kind {
            ExprKind::Local(n) if !assigns(body, n) => {
                without_casts(k.args.get(m.params.iter().position(|q| q.name == *n)?)?)
            }
            _ => value,
        };
        let ExprKind::Lambda { params, body, .. } = &value.kind else { return None };
        if crate::pointers::captures(params, body) || params.iter().any(|q| assigns(body, &q.name)) {
            return None;
        }
        out.push((k.name.clone(), value.clone()));
    }
    Some(out)
}

/// The body of the only method that asks for the function, if it does nothing else.
fn in_place(
    p: &Closed,
    f: &Field,
    method: &MethodKey,
    all: &[(String, Expr)],
    numbers: &mut Numbers,
) -> Option<Vec<Stmt>> {
    let m = p.methods.get(method).filter(|_| method.0 == f.0)?;
    let (line, asked) = match m.body.as_deref()? {
        [Stmt { line, kind: StmtKind::Return(Some(e)) | StmtKind::Expr(e) }]
        | [Stmt { line, kind: StmtKind::Expr(e) }, Stmt { kind: StmtKind::Return(None), .. }] => (*line, e),
        _ => return None,
    };
    let (mut casts, mut call) = (Vec::new(), asked);
    while let ExprKind::Cast(inner) = &call.kind {
        casts.push(call);
        call = inner;
    }
    let ExprKind::Op(op, args) = &call.kind else { return None };
    let ExprKind::Field { obj, .. } = &without_casts(args.first()?).kind else { return None };
    let own = |a: &Expr| matches!(&without_casts(a).kind, ExprKind::Local(n) if m.params.iter().any(|q| q.name == *n));
    if op != "call" || !matches!(obj.kind, ExprKind::This) || !args[1..].iter().all(own) {
        return None;
    }
    if !casts.is_empty() && !all.iter().all(|(_, f)| returns_plainly(f)) {
        return None;
    }
    let args: Vec<ExprKind> = args[1..].iter().map(|a| a.kind.clone()).collect();
    Some(vec![each(f, all, &args, &casts, line, numbers)])
}

/// A `match` of the object that runs the function of its constant, with `args` for its parameters and
/// what it gives in `casts`.
fn each(
    f: &Field,
    all: &[(String, Expr)],
    args: &[ExprKind],
    casts: &[&Expr],
    line: u32,
    numbers: &mut Numbers,
) -> Stmt {
    let ty = Type::Class(f.0.clone(), Vec::new());
    let mut arms = Vec::new();
    for (constant, function) in all {
        let ExprKind::Lambda { params, body, .. } = &function.kind else { continue };
        let mut body = body.clone();
        let mut names: HashMap<String, ExprKind> =
            declared(&body).into_iter().map(|n| (n.clone(), ExprKind::Local(numbers.name(&n)))).collect();
        names.extend(params.iter().map(|q| q.name.clone()).zip(args.iter().cloned()));
        rename(&mut body, &names);
        returned(&mut body, casts);
        rewrite_stmts(&mut body, &mut |e| {
            let id = e.id;
            e.id = numbers.id();
            numbers.copy(id, e.id);
        });
        body.retain(|s| !matches!(s.kind, StmtKind::Return(None)));
        let kind = ExprKind::Enum { class: f.0.clone(), name: constant.clone() };
        let pats = vec![Pat::Const(Expr { id: numbers.id(), line, ty: ty.clone(), kind })];
        arms.push(Arm { pats, guard: None, body });
    }
    let subject = Box::new(Expr { id: numbers.id(), line, ty, kind: ExprKind::This });
    let kind = ExprKind::Match { subject, arms };
    Stmt { line, kind: StmtKind::Expr(Expr { id: numbers.id(), line, ty: Type::Void, kind }) }
}

/// Whether all that the function gives is given by its own statements, not by those of a `match`.
fn returns_plainly(f: &Expr) -> bool {
    let ExprKind::Lambda { body, .. } = &f.kind else { return false };
    let is_return = |s: &Stmt| usize::from(matches!(s.kind, StmtKind::Return(_)));
    let (mut all, mut own) = (0, 0);
    walk(body, &mut |_| {}, &mut |s| all += is_return(s));
    crate::dissolve::each_stmt(&mut body.clone(), &mut |s| own += is_return(s));
    all == own
}

/// Puts what the function gives into the casts.
fn returned(body: &mut [Stmt], casts: &[&Expr]) {
    if casts.is_empty() {
        return;
    }
    crate::dissolve::each_stmt(body, &mut |s| {
        if let StmtKind::Return(Some(e)) = &mut s.kind {
            for c in casts.iter().rev() {
                let inner = std::mem::replace(e, (*c).clone());
                e.kind = ExprKind::Cast(Box::new(inner));
            }
        }
    });
}
