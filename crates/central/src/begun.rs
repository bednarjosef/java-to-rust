//! What a program calls on each new object right away becomes a part of making it.
//!
//! ```text
//! Server server = new Server();        let mut server = Server::new();
//! server.start();
//! ```
//!
//! Where every `new` of a class is followed by the same call, and nothing else calls that method, no
//! object is ever seen in between. The constructor calls the method then, and the fields that the
//! method gives their first values have them from the start: none of them can be missing.

use crate::dissolve::{Numbers, Targets, is_fixed};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// The calls that follow the making of an object.
#[derive(Default)]
struct Begun {
    /// By class: the method, the constructors before it, and how many calls there are.
    calls: BTreeMap<String, Vec<(MethodKey, String)>>,
}

pub fn begin(p: &mut Closed) {
    let targets = Targets::new(p);
    let mut begun = Begun::default();
    let mut made: HashMap<String, usize> = HashMap::new();
    let mut called: HashMap<MethodKey, usize> = HashMap::new();
    let mut constructed: HashSet<MethodKey> = HashSet::new();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        lists(body, false, &mut |list, tries| {
            for pair in list.windows(2) {
                if let Some((class, method, ctor)) = follows(p, &targets, pair, tries) {
                    begun.calls.entry(class).or_default().push((method, ctor));
                }
            }
        });
        walk(body, &mut |e| counted(&targets, e, &mut made, &mut called), &mut |s| {
            if let StmtKind::Construct { on: Type::Class(c, _), ctor, .. } = &s.kind {
                constructed.insert((c.clone(), ctor.clone()));
            }
        });
    }
    let elsewhere = p.statics.iter().filter_map(|s| s.init.as_ref());
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args);
    elsewhere
        .chain(constants)
        .for_each(|e| walk_expr(e, &mut |e| counted(&targets, e, &mut made, &mut called), &mut |_| {}));
    begun.calls.retain(|class, calls| {
        let (method, _) = &calls[0];
        made.get(class) == Some(&calls.len())
            && calls.iter().all(|(k, _)| k == method)
            && p.classes[class].kind == ClassKind::Class
            && !is_fixed(p, method)
            && !crate::waits::asks_monitor(p.methods[method].body.as_deref().unwrap_or_default())
            && calls.iter().all(|(_, ctor)| {
                let key = (class.clone(), ctor.clone());
                !constructed.contains(&key)
                    && p.methods.get(&key).is_some_and(|m| !leaves(m.body.as_deref().unwrap_or_default()))
            })
    });
    // Nothing else may call the method.
    let mut first: HashMap<MethodKey, usize> = HashMap::new();
    for calls in begun.calls.values() {
        *first.entry(calls[0].0.clone()).or_default() += calls.len();
    }
    begun.calls.retain(|_, calls| called.get(&calls[0].0) == first.get(&calls[0].0));
    if begun.calls.is_empty() {
        return;
    }
    let mut numbers = Numbers::take(p);
    let mut methods = std::mem::take(&mut p.methods);
    for (class, calls) in &begun.calls {
        let mut done = HashSet::new();
        for (method, ctor) in calls {
            if !done.insert(ctor) {
                continue;
            }
            let params: Vec<Param> = methods[method]
                .params
                .iter()
                .map(|q| Param { name: numbers.name(&q.name), ty: q.ty.clone() })
                .collect();
            let maker = methods.get_mut(&(class.clone(), ctor.clone())).expect("a constructor");
            let mut make = |ty: &Type, kind| Expr { id: numbers.id(), ty: ty.clone(), line: 0, kind };
            let args = params.iter().map(|q| make(&q.ty, ExprKind::Local(q.name.clone()))).collect();
            let on = Type::Class(class.clone(), Vec::new());
            let this = make(&on, ExprKind::This);
            let call = ExprKind::Call {
                class: method.0.clone(),
                on: Some(on),
                method: method.1.clone(),
                recv: Some(Box::new(this)),
                args,
                direct: true,
                targs: Vec::new(),
            };
            let call = make(&Type::Void, call);
            maker.params.extend(params);
            maker.body.get_or_insert_default().push(Stmt { line: 0, kind: StmtKind::Expr(call) });
        }
    }
    for m in methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        crate::dissolve::each_list(body, &mut |list| {
            let mut i = 0;
            while i + 1 < list.len() {
                let class = maker_of(&list[i]).and_then(|e| class_of(&e.ty)).cloned();
                if class.is_some_and(|c| begun.calls.contains_key(&c)) {
                    let StmtKind::Expr(Expr { kind: ExprKind::Call { args, .. }, .. }) =
                        list.remove(i + 1).kind
                    else {
                        unreachable!("it is followed by the call");
                    };
                    give(&mut list[i], args);
                }
                i += 1;
            }
        });
    }
    p.methods = methods;
    numbers.give_back(p);
}

/// Counts the objects that an expression makes, and the methods that it calls.
fn counted(
    targets: &Targets,
    e: &Expr,
    made: &mut HashMap<String, usize>,
    called: &mut HashMap<MethodKey, usize>,
) {
    match &e.kind {
        ExprKind::New { .. } => {
            if let Some(c) = class_of(&e.ty) {
                *made.entry(c.clone()).or_default() += 1;
            }
        }
        ExprKind::Call { .. } => targets.of(e).into_iter().for_each(|k| *called.entry(k).or_default() += 1),
        _ => {}
    }
}

fn class_of(t: &Type) -> Option<&String> {
    match t {
        Type::Class(c, _) => Some(c),
        _ => None,
    }
}

/// The new object that a statement gives a local.
fn maker_of(s: &Stmt) -> Option<&Expr> {
    let value = match &s.kind {
        StmtKind::Let { init: Some(e), .. } => e,
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if matches!(target.kind, ExprKind::Local(_)) =>
        {
            value
        }
        _ => return None,
    };
    matches!(value.kind, ExprKind::New { .. }).then_some(value)
}

/// The class, the method that is called on the new object, and the constructor before it.
fn follows(p: &Closed, targets: &Targets, pair: &[Stmt], tries: bool) -> Option<(String, MethodKey, String)> {
    let made = maker_of(&pair[0])?;
    let name = match &pair[0].kind {
        StmtKind::Let { name, .. } => name,
        // What the local held before is seen again where the call fails.
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) if !tries => match &target.kind {
            ExprKind::Local(n) => n,
            _ => return None,
        },
        _ => return None,
    };
    let StmtKind::Expr(call) = &pair[1].kind else { return None };
    let ExprKind::Call { recv: Some(on), args, method, .. } = &call.kind else { return None };
    let on = match &on.kind {
        ExprKind::Op(op, inner) if op == "needed" => &inner[0],
        _ => on,
    };
    let simple = |e: &Expr| {
        matches!(&e.kind, ExprKind::Local(n) if n != name)
            || matches!(e.kind, ExprKind::Int(_) | ExprKind::Str(_) | ExprKind::Bool(_) | ExprKind::Char(_))
    };
    if !matches!(&on.kind, ExprKind::Local(n) if n == name) || !args.iter().all(simple) {
        return None;
    }
    let class = class_of(&made.ty)?;
    let to = targets.of(call);
    let owner = p.implementation(class, method)?;
    let ExprKind::New { ctor, .. } = &made.kind else { return None };
    (to.len() == 1 && to[0].0 == owner).then(|| (class.clone(), to[0].clone(), ctor.clone()))
}

/// Gives the constructor that a statement runs more arguments.
fn give(s: &mut Stmt, more: Vec<Expr>) {
    let value = match &mut s.kind {
        StmtKind::Let { init: Some(e), .. } => e,
        StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => &mut **value,
        _ => unreachable!("it makes an object"),
    };
    if let ExprKind::New { args, .. } = &mut value.kind {
        args.extend(more);
    }
}

/// Whether the statements can end the method before their last one.
fn leaves(body: &[Stmt]) -> bool {
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| found |= matches!(s.kind, StmtKind::Return(_)));
    found
}

/// Every list of statements that is not in a function in the method, and whether a failure in it is
/// caught in the method.
fn lists(body: &[Stmt], tries: bool, f: &mut dyn FnMut(&[Stmt], bool)) {
    for s in body {
        match &s.kind {
            StmtKind::If { t, e, .. } => {
                lists(t, tries, f);
                lists(e, tries, f);
            }
            StmtKind::Loop { body, .. }
            | StmtKind::Each { body, .. }
            | StmtKind::Block(body)
            | StmtKind::Labeled { body, .. } => lists(body, tries, f),
            StmtKind::Try { body, catches, last, .. } => {
                lists(body, true, f);
                catches.iter().for_each(|c| lists(&c.body, tries || !last.is_empty(), f));
                lists(last, tries, f);
            }
            _ => {}
        }
    }
    f(body, tries);
}
