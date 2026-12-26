//! A function that a static holds for good is one of the class's own:
//! `static final IntPredicate LARGE = n -> n > 9;`, and `LARGE.test(size)`, become a function `large` and
//! a call of it. Where the function is handed on, it is named.

use crate::ir::*;
use hashbrown::{HashMap, HashSet};

type Name = (String, String);

/// The method that a static's function has become.
struct Function {
    class: String,
    method: String,
    params: Vec<Type>,
    ret: Type,
}

pub fn improve(p: &mut Program) {
    let mut found: HashMap<Name, Function> = HashMap::new();
    let compared = compared(p);
    for c in &mut p.classes {
        let taken: HashSet<String> = c.methods.iter().map(|m| m.name.clone()).collect();
        let mut made = Vec::new();
        c.fields.retain_mut(|f| {
            let name = (c.name.clone(), f.name.clone());
            let Some(Expr {
                ty: Type::Fn(types, ret),
                kind: ExprKind::Lambda { params, body, method: None },
                line,
                ..
            }) = f.init.as_mut().filter(|_| f.is_static && f.is_final && !compared.contains(&name))
            else {
                return true;
            };
            if types.len() != params.len() || types.iter().chain([&**ret]).any(open) {
                return true;
            }
            let mut function = Function {
                class: c.name.clone(),
                method: format!("{}/{}", f.name, params.len()),
                params: params.iter().map(|q| q.ty.clone()).collect(),
                ret: (**ret).clone(),
            };
            if let Some((class, method)) = another(params, body, ret) {
                (function.class, function.method) = (class, method);
            } else if taken.contains(&function.method) {
                return true;
            } else {
                made.push(Method {
                    name: function.method.clone(),
                    short: lower(&f.name),
                    kind: MethodKind::Static,
                    params: std::mem::take(params),
                    ret: function.ret.clone(),
                    body: Some(std::mem::take(body)),
                    tparams: Vec::new(),
                    tests: Vec::new(),
                    line: *line,
                });
            }
            found.insert(name, function);
            false
        });
        c.methods.extend(made);
    }
    if found.is_empty() {
        return;
    }
    let mut change = |e: &mut Expr| {
        if let ExprKind::Static { class, name } = &e.kind
            && let Some(f) = found.get(&(class.clone(), name.clone()))
        {
            *e = named(f, e);
        } else if let ExprKind::Op(op, args) = &mut e.kind
            && op == "call"
            && let ExprKind::Lambda { body, .. } = &mut inside(&mut args[0]).kind
            && let [Stmt { kind: StmtKind::Return(Some(call)) | StmtKind::Expr(call), .. }] = &mut body[..]
            && let ExprKind::Call { class, method, args: given, .. } = &mut call.kind
            && found.values().any(|f| f.class == *class && f.method == *method)
            && given.iter().all(|a| matches!(&a.kind, ExprKind::Local(n) if n.starts_with(HELD)))
        {
            let mut call = call.clone();
            if let ExprKind::Call { args: given, .. } = &mut call.kind {
                *given = args.drain(1..).collect();
            }
            *e = call;
        }
    };
    each(p, &mut change);
}

/// What the names of a function's parameters start with that only hands them on.
const HELD: &str = "held#";

/// The value, without the test that it is there.
fn inside(e: &mut Expr) -> &mut Expr {
    if !matches!(&e.kind, ExprKind::Op(name, _) if name == "needed") {
        return e;
    }
    let ExprKind::Op(_, args) = &mut e.kind else { unreachable!("an operation") };
    inside(&mut args[0])
}

/// The function as a value: `|x| large(x)`.
fn named(f: &Function, at: &Expr) -> Expr {
    let make = |ty: Type, kind| Expr { id: 0, ty, line: at.line, kind };
    let name = |i: usize| format!("{HELD}{i}");
    let args = f.params.iter().enumerate().map(|(i, t)| make(t.clone(), ExprKind::Local(name(i)))).collect();
    let call = ExprKind::Call {
        class: f.class.clone(),
        on: None,
        method: f.method.clone(),
        recv: None,
        args,
        direct: false,
        targs: Vec::new(),
    };
    let call = make(f.ret.clone(), call);
    let kind = if f.ret == Type::Void { StmtKind::Expr(call) } else { StmtKind::Return(Some(call)) };
    let params = f.params.iter().enumerate().map(|(i, t)| Param { name: name(i), ty: t.clone() }).collect();
    let kind = ExprKind::Lambda { params, body: vec![Stmt { line: at.line, kind }], method: None };
    make(at.ty.clone(), kind)
}

/// The method that the function only calls with what it is given: `Rule::next`.
fn another(params: &[Param], body: &[Stmt], ret: &Type) -> Option<(String, String)> {
    let [Stmt { kind: StmtKind::Return(Some(e)) | StmtKind::Expr(e), .. }] = body else { return None };
    let ExprKind::Call { class, method, recv: None, args, targs, .. } = &e.kind else { return None };
    let same = args.len() == params.len()
        && args.iter().zip(params).all(|(a, q)| matches!(&a.kind, ExprKind::Local(n) if *n == q.name));
    (same && targs.is_empty() && e.ty == *ret).then(|| (class.clone(), method.clone()))
}

/// `IS_LARGE`: `isLarge`.
fn lower(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        return name.to_string();
    }
    let mut out = String::new();
    for (i, word) in name.split('_').filter(|w| !w.is_empty()).enumerate() {
        let word = word.to_lowercase();
        let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
        out += &if i == 0 { first.to_string() } else { first.to_uppercase() };
        out += rest;
    }
    out
}

/// Whether the type has a variable in it.
fn open(t: &Type) -> bool {
    matches!(t, Type::Var(_)) || t.parts().iter().any(open)
}

/// The statics that are compared with something.
fn compared(p: &mut Program) -> HashSet<Name> {
    let mut found = HashSet::new();
    each(p, &mut |e| {
        if let ExprKind::Binary { l, r, .. } = &e.kind {
            for side in [l, r] {
                if let ExprKind::Static { class, name } = &side.kind {
                    found.insert((class.clone(), name.clone()));
                }
            }
        }
    });
    found
}

fn each(p: &mut Program, f: &mut dyn FnMut(&mut Expr)) {
    for c in &mut p.classes {
        c.fields.iter_mut().filter_map(|x| x.init.as_mut()).for_each(|e| rewrite(e, f));
        c.constants.iter_mut().flat_map(|k| &mut k.args).for_each(|e| rewrite(e, f));
        c.methods.iter_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, f));
    }
}
