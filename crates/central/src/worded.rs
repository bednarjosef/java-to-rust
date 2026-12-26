//! What an exception says of itself. A class with a `getMessage` of its own words its message each
//! time that somebody asks for it, from its fields. A failure in Rust has its message from the
//! start: the constructor words it, and the fields that were only for that go.
//!
//! In a constructor, a field that has its value already goes by a name of its own, since a failure
//! gets all of its fields at once.

use crate::ir::*;
use crate::specialize::{Closed, MethodKey, assigns};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

pub const SAYS: &str = "getMessage/0";

pub fn word(p: &mut Closed) {
    let exception = |c: &str| p.classes.get(c).is_some_and(|c| c.kind == ClassKind::Exception);
    let made: Vec<(MethodKey, Named)> = p
        .methods
        .iter()
        .filter(|(k, m)| m.kind == MethodKind::Ctor && exception(&k.0))
        .filter_map(|(k, m)| {
            Some((k.clone(), named(m.body.as_ref()?, p.implementation(&k.0, SAYS).as_ref(), p)))
        })
        .collect();
    if made.is_empty() {
        return;
    }
    // Those that extend one another do so together.
    let mut families: BTreeMap<String, Vec<(MethodKey, Named)>> = BTreeMap::new();
    for (k, named) in made {
        let mut top = &k.0;
        while let Some(Type::Class(above, _)) =
            p.classes[top].supers.iter().find(|t| matches!(t, Type::Class(c, _) if exception(c)))
        {
            top = above;
        }
        families.entry(top.clone()).or_default().push((k, named));
    }
    for (top, made) in families {
        let mut whole = p.clone();
        if says(&mut whole, &made, &|c| p.extends(c, &top)).is_some() {
            *p = whole;
            continue;
        }
        for (k, named) in made {
            p.methods.get_mut(&k).expect("it was found there").body = Some(named.body);
        }
    }
    // Only this pass has a use for the methods that nothing calls.
    let mut called = false;
    crate::dissolve::each_expr(p, &mut |e| {
        called |= matches!(&e.kind, ExprKind::Call { method, .. } if method == SAYS);
    });
    if !called {
        p.methods
            .retain(|k, _| k.1 != SAYS || p.classes.get(&k.0).is_none_or(|c| c.kind != ClassKind::Exception));
    }
}

/// The code of a constructor in which fields that have a value go by a name.
struct Named {
    body: Vec<Stmt>,
    /// What the fields have in the end.
    fields: HashMap<String, Expr>,
}

fn own_field(e: &Expr) -> Option<&String> {
    match &e.kind {
        ExprKind::Field { obj, name, .. } if matches!(obj.kind, ExprKind::This) => Some(name),
        _ => None,
    }
}

/// The fields of the object that the code reads.
fn read(body: &[Stmt]) -> HashSet<String> {
    let mut all: HashMap<String, usize> = HashMap::new();
    let mut given: HashMap<String, usize> = HashMap::new();
    walk(
        body,
        &mut |e| {
            if let Some(name) = own_field(e) {
                *all.entry(name.clone()).or_default() += 1;
            }
            if let ExprKind::Assign { target, .. } = &e.kind
                && let Some(name) = own_field(target)
            {
                *given.entry(name.clone()).or_default() += 1;
            }
        },
        &mut |_| {},
    );
    all.retain(|name, count| *count > given.get(name).copied().unwrap_or_default());
    all.into_keys().collect()
}

fn named(body: &[Stmt], says: Option<&String>, p: &Closed) -> Named {
    let mut asked = read(body);
    let wording = says.and_then(|c| p.methods.get(&(c.clone(), SAYS.to_string()))?.body.as_ref());
    asked.extend(wording.map(|b| read(b)).unwrap_or_default());
    let mut given: HashMap<&String, usize> = HashMap::new();
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && let Some(name) = own_field(target)
            {
                *given.entry(name).or_default() += 1;
            }
        },
        &mut |_| {},
    );
    let mut fields: HashMap<String, Expr> = HashMap::new();
    let mut out = Vec::new();
    for s in body {
        let mut s = s.clone();
        rewrite_stmt(&mut s, &mut |e| {
            if let Some(known) = own_field(e).and_then(|name| fields.get(name)) {
                e.kind = known.kind.clone();
            }
        });
        if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &mut s.kind
            && let Some(name) = own_field(target)
            && asked.contains(name)
            && given.get(name) == Some(&1)
        {
            let lasts = match &value.kind {
                ExprKind::Local(n) => !assigns(body, n),
                kind => matches!(
                    kind,
                    ExprKind::Null
                        | ExprKind::Bool(_)
                        | ExprKind::Int(_)
                        | ExprKind::Str(_)
                        | ExprKind::Char(_)
                        | ExprKind::Enum { .. }
                ),
            };
            if !lasts {
                let kind = ExprKind::Local(format!("{name}#w"));
                let short = Expr { id: 0, kind, ..(**value).clone() };
                let init = std::mem::replace(&mut **value, short);
                let ExprKind::Local(name) = &value.kind else { unreachable!("made above") };
                let kind = StmtKind::Let { name: name.clone(), ty: target.ty.clone(), init: Some(init) };
                out.push(Stmt { line: s.line, kind });
            }
            fields.insert(name.clone(), (**value).clone());
        }
        out.push(s);
    }
    Named { body: out, fields }
}

/// Has the constructors word the messages, where all classes with words of their own can: those that
/// `is_one` says extend the same one.
fn says(p: &mut Closed, made: &[(MethodKey, Named)], is_one: &dyn Fn(&str) -> bool) -> Option<()> {
    let owners: HashSet<String> = made.iter().filter_map(|(k, _)| p.implementation(&k.0, SAYS)).collect();
    if owners.is_empty() {
        return None;
    }
    let mut words = HashMap::new();
    for owner in owners {
        let key = (owner.clone(), SAYS.to_string());
        let words_it = Words::of(p, &key)?;
        words.insert(owner, words_it);
    }
    for (k, named) in made {
        let mut body = named.body.clone();
        if let Some(owner) = p.implementation(&k.0, SAYS) {
            words[&owner].put(&mut body, &named.fields)?;
        }
        p.methods.get_mut(k).expect("it was found there").body = Some(body);
    }
    for (owner, words) in words {
        p.methods.retain(|k, _| k.0 != owner || k.1 != SAYS);
        if let Some(apart) = words.apart {
            p.methods.insert((owner, apart.name.clone()), apart);
        }
    }
    let mut ask = |e: &mut Expr| {
        if let ExprKind::Call { method, recv: Some(recv), class, .. } = &e.kind
            && method == SAYS
            && is_one(class)
        {
            e.kind = ExprKind::Op("exc.message".into(), vec![(**recv).clone()]);
        }
    };
    p.methods.values_mut().filter_map(|m| m.body.as_mut()).for_each(|b| rewrite_stmts(b, &mut ask));
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut ask));
    // Each copy of an expression is one of its own.
    let mut next = p.exprs;
    for (k, _) in made {
        let body = p.methods.get_mut(k).and_then(|m| m.body.as_mut()).expect("it is a constructor");
        rewrite_stmts(body, &mut |e| {
            if e.id == 0 {
                next += 1;
                e.id = next;
            }
        });
    }
    p.exprs = next;
    Some(())
}

/// How a class words its messages.
struct Words {
    /// The message, of the fields and of what the exception was made with.
    text: Expr,
    /// Whether that has the message that the exception was made with in it.
    more: bool,
    /// What does so, where that takes more than an expression.
    apart: Option<Method>,
}

/// What an exception was made with, where its class asks for that.
fn is_given(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Op(name, args) if name == "exc.message" && matches!(args[..], [Expr { kind: ExprKind::This, .. }]))
}

impl Words {
    fn of(p: &Closed, key: &MethodKey) -> Option<Words> {
        let m = &p.methods[key];
        let body = m.body.as_deref()?;
        if !crate::remembered::steady(p, body) {
            return None;
        }
        // Nothing else asks the whole object for something.
        let (mut objects, mut known, mut more) = (0, 0, false);
        walk(
            body,
            &mut |e| {
                objects += usize::from(matches!(e.kind, ExprKind::This));
                known += usize::from(own_field(e).is_some() || is_given(e));
                more |= is_given(e);
            },
            &mut |_| {},
        );
        if objects != known {
            return None;
        }
        if let [Stmt { kind: StmtKind::Return(Some(text)), .. }] = body {
            return Some(Words { text: text.clone(), more, apart: None });
        }
        // The fields are parameters of a function.
        let mut params: Vec<Param> = Vec::new();
        let mut args: Vec<Expr> = Vec::new();
        let mut code = body.to_vec();
        rewrite_stmts(&mut code, &mut |e| {
            let name =
                if is_given(e) { "message".to_string() } else { own_field(e).cloned().unwrap_or_default() };
            if name.is_empty() {
                return;
            }
            let name = format!("{name}#w");
            if !params.iter().any(|q| q.name == name) {
                params.push(Param { name: name.clone(), ty: e.ty.clone() });
                args.push(Expr { id: 0, ..e.clone() });
            }
            e.kind = ExprKind::Local(name);
        });
        let name = format!("message/{}", params.len());
        if p.methods.contains_key(&(key.0.clone(), name.clone())) {
            return None;
        }
        let kind = ExprKind::Call {
            class: key.0.clone(),
            on: None,
            method: name.clone(),
            recv: None,
            args,
            direct: true,
            targs: Vec::new(),
        };
        let text = Expr { id: 0, ty: m.ret.clone(), line: m.line, kind };
        // `Wrong` words its message in `wrong_message`.
        let of = &p.classes[&key.0].short;
        let of = ["Exception", "Error"].iter().find_map(|w| of.strip_suffix(w)).unwrap_or(of);
        let mut letters = of.chars();
        let first = letters.next().map(|c| c.to_ascii_lowercase());
        let short = first.into_iter().chain(letters).chain("Message".chars()).collect();
        let apart = Method { name, short, kind: MethodKind::Static, params, body: Some(code), ..m.clone() };
        Some(Words { text, more, apart: Some(apart) })
    }

    /// Gives the exception its message at the end of the constructor.
    fn put(&self, body: &mut Vec<Stmt>, fields: &HashMap<String, Expr>) -> Option<()> {
        let mut leaves = false;
        walk(body, &mut |_| {}, &mut |s| leaves |= matches!(s.kind, StmtKind::Return(_)));
        let at = body.iter().position(|s| matches!(s.kind, StmtKind::Construct { .. }))?;
        let Stmt { line, kind: StmtKind::Construct { on, ctor, args } } = body.remove(at) else {
            return None;
        };
        if leaves {
            return None;
        }
        let missing = Expr { id: 0, ty: Type::Str, line, kind: ExprKind::Null };
        let mut given = None;
        let mut rest = Vec::new();
        for a in args {
            let lasts = match &a.kind {
                ExprKind::Local(n) => !assigns(body, n),
                kind => matches!(kind, ExprKind::Null | ExprKind::Str(_)),
            };
            let text = a.ty == Type::Str || rest.is_empty() && given.is_none() && matches!(a.ty, Type::Null);
            if text && !self.more && crate::infer::pure(&a) {
                given = Some(missing.clone());
                continue;
            }
            let kept = if lasts {
                a
            } else {
                let name = format!("{}#g", if text { "message" } else { "cause" });
                let short = Expr { id: 0, kind: ExprKind::Local(name.clone()), ..a.clone() };
                let kind = StmtKind::Let { name, ty: a.ty.clone(), init: Some(a) };
                body.insert(at, Stmt { line, kind });
                short
            };
            if text { given = Some(kept) } else { rest.push(kept) }
        }
        // The message of the cause goes for one that is missing.
        if given.is_none() && !rest.is_empty() && self.more {
            return None;
        }
        let given = given.unwrap_or(missing);
        let mut text = self.text.clone();
        let mut whole = true;
        rewrite(&mut text, &mut |e| {
            e.id = 0;
            let new = if is_given(e) {
                Some(&given)
            } else {
                own_field(e).map(|name| {
                    let known = fields.get(name);
                    whole &= known.is_some();
                    known.unwrap_or(&given)
                })
            };
            if let Some(new) = new {
                e.kind = new.kind.clone();
            }
        });
        let args = std::iter::once(text).chain(rest).collect();
        body.push(Stmt { line, kind: StmtKind::Construct { on, ctor, args } });
        whole.then_some(())
    }
}
