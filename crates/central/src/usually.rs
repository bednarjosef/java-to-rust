//! What a method is given most of the time is not said each time: where two of three calls are
//! `plan(step, NOW, false, owner, null)`, there is a `plan(step, owner)` that says the rest.

use crate::infer::Facts;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey, Static};
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeMap;

/// How many calls have to say the same things, and how many of them, for there to be a method.
const CALLS: usize = 6;
const THINGS: usize = 2;

/// How many calls there have to be if it is only one thing.
const MANY: usize = 20;

/// How many parameters a method has at least that is too long to call.
const PARAMS: usize = 4;

/// The places of arguments, each with the constant that it is.
type Same = Vec<(usize, String)>;

/// A shorter method for calls of the method.
struct Short {
    /// What it is given anyway, by its place.
    rest: BTreeMap<usize, Expr>,
    name: String,
}

/// The program with such methods, or `None` where it has none.
pub fn improve(p: &Closed, _: &Facts) -> Option<Closed> {
    let bodies = only_bodies(p);
    let to = |class: &str, method: &str| {
        let k = (p.implementation(class, method)?, method.to_string());
        bodies.contains(&k).then_some(k)
    };
    let constants = Constants::of(p);
    let mut calls: BTreeMap<MethodKey, Vec<&[Expr]>> = BTreeMap::new();
    for m in p.methods.values() {
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Call { class, method, args, .. } = &e.kind
                    && args.len() >= PARAMS
                    && let Some(k) = to(class, method)
                {
                    calls.entry(k).or_default().push(args);
                }
            },
            &mut |_| {},
        );
    }
    let mut short: BTreeMap<MethodKey, Short> = BTreeMap::new();
    for (k, calls) in calls {
        let said: Vec<Same> = calls.iter().map(|args| constants.all(args)).collect();
        let Some(same) = most(&said) else { continue };
        let of = said.iter().position(|s| has(s, &same)).expect("one of the calls says it");
        let rest = same.iter().map(|(at, _)| (*at, calls[of][*at].clone())).collect();
        let Some(name) = free(p, &k, calls[0].len() - same.len()) else { continue };
        short.insert(k, Short { rest, name });
    }
    if short.is_empty() {
        return None;
    }
    let mut out = p.clone();
    for m in out.methods.values_mut() {
        rewrite_stmts(m.body.get_or_insert_default(), &mut |e| {
            let ExprKind::Call { class, method, args, .. } = &mut e.kind else { return };
            let Some(s) = to(class, method).and_then(|k| short.get(&k)) else { return };
            let fits = |(at, rest): (&usize, &Expr)| {
                let same = constants.key(rest);
                args.get(*at).and_then(|a| constants.key(a)) == same
            };
            if s.rest.iter().all(fits) {
                let mut at = 0..;
                args.retain(|_| !s.rest.contains_key(&at.next().expect("there is always one more")));
                method.clone_from(&s.name);
            }
        });
    }
    for (k, s) in short {
        let method = s.method(&k, &out.methods[&k]);
        let key = (k.0.clone(), s.name.clone());
        if let Some(from) = out.moved.get(&k).cloned() {
            out.moved.insert(key.clone(), from);
        }
        out.declared.insert(key.clone());
        out.methods.insert(key, method);
    }
    crate::simplify::simplify(&mut out);
    Some(out)
}

impl Short {
    /// The method that hands on what it is given, with the rest.
    fn method(&self, long: &MethodKey, m: &Method) -> Method {
        let expr = |ty: Type, kind| Expr { id: 0, ty, line: m.line, kind };
        let arg = |(at, q): (usize, &Param)| {
            let rest = self.rest.get(&at).map(|e| Expr { id: 0, line: m.line, ..e.clone() });
            rest.unwrap_or_else(|| expr(q.ty.clone(), ExprKind::Local(q.name.clone())))
        };
        let of = Type::Class(long.0.clone(), Vec::new());
        let call = ExprKind::Call {
            class: long.0.clone(),
            on: Some(of.clone()),
            method: long.1.clone(),
            recv: (m.kind == MethodKind::Instance).then(|| Box::new(expr(of, ExprKind::This))),
            args: m.params.iter().enumerate().map(arg).collect(),
            direct: m.kind != MethodKind::Instance,
            targs: Vec::new(),
        };
        let call = expr(m.ret.clone(), call);
        let kind = if m.ret == Type::Void { StmtKind::Expr(call) } else { StmtKind::Return(Some(call)) };
        let given = m.params.iter().enumerate().filter(|(at, _)| !self.rest.contains_key(at));
        Method {
            name: self.name.clone(),
            params: given.map(|(_, q)| q.clone()).collect(),
            body: Some(vec![Stmt { line: m.line, kind }]),
            tests: Vec::new(),
            ..m.clone()
        }
    }
}

/// The methods whose code is the only one that a call of them can run.
pub fn only_bodies(p: &Closed) -> HashSet<MethodKey> {
    let mut of: HashMap<MethodKey, Vec<MethodKey>> = HashMap::new();
    for (k, group) in crate::passed::groups(p) {
        of.entry(group).or_default().push(k);
    }
    let has = |k: &&MethodKey| p.methods.get::<MethodKey>(k).is_some_and(|m| m.body.is_some());
    let alone = of.values().filter_map(|all| match &all.iter().filter(has).collect::<Vec<_>>()[..] {
        [k] => Some((*k).clone()),
        _ => None,
    });
    let own = |k: &MethodKey| {
        let m = &p.methods[k];
        m.kind != MethodKind::Ctor
            && m.tparams.is_empty()
            && !crate::passed::known_name(&k.1)
            && *k != p.entry
    };
    alone.filter(own).collect()
}

/// A name for the shorter method that nothing else has.
fn free(p: &Closed, (_, long): &MethodKey, params: usize) -> Option<String> {
    let name = format!("{}/{params}", long.split('/').next()?);
    (!p.methods.keys().any(|(_, m)| *m == name)).then_some(name)
}

fn has(said: &Same, same: &Same) -> bool {
    same.iter().all(|s| said.contains(s))
}

/// What the calls say again and again, if that is worth a method.
fn most(said: &[Same]) -> Option<Same> {
    let times = |same: &Same| said.iter().filter(|s| has(s, same)).count();
    let mut all: HashSet<Same> = HashSet::new();
    let different: HashSet<&Same> = said.iter().collect();
    for a in &different {
        for b in &different {
            all.insert(a.iter().filter(|s| b.contains(s)).cloned().collect());
        }
    }
    let worth = |same: &Same| {
        let times = times(same);
        let often = match same.len() {
            0 => false,
            things if things >= THINGS => times >= CALLS && 2 * times >= said.len(),
            _ => times >= MANY && 4 * times >= 3 * said.len(),
        };
        often.then_some(same.len() * times)
    };
    let mut all: Vec<(usize, Same)> = all.into_iter().filter_map(|s| Some((worth(&s)?, s))).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().next().map(|(_, same)| same)
}

/// What is the same whenever it is worked out.
struct Constants<'p> {
    statics: HashMap<(&'p str, &'p str), &'p Static>,
}

impl<'p> Constants<'p> {
    fn of(p: &'p Closed) -> Constants<'p> {
        let mut given: HashSet<(&str, &str)> = HashSet::new();
        for m in p.methods.values() {
            let body = m.body.as_deref().unwrap_or_default();
            walk(
                body,
                &mut |e| {
                    if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                        && let ExprKind::Static { class, name } = &target.kind
                    {
                        given.insert((class, name));
                    }
                },
                &mut |_| {},
            );
        }
        let still = p.statics.iter().filter(|s| s.init.as_ref().is_some_and(crate::dissolve::is_const));
        let statics = still.map(|s| ((s.class.as_str(), s.name.as_str()), s));
        Constants { statics: statics.filter(|(k, _)| !given.contains(k)).collect() }
    }

    /// The arguments that are constants.
    fn all(&self, args: &[Expr]) -> Same {
        args.iter().enumerate().filter_map(|(at, a)| Some((at, self.key(a)?))).collect()
    }

    /// The constant that it is, if it is one.
    fn key(&self, e: &Expr) -> Option<String> {
        Some(match &e.kind {
            ExprKind::Null => "null".to_string(),
            ExprKind::Static { class, name } => {
                self.statics.get(&(class.as_str(), name.as_str()))?;
                format!("{class}.{name}")
            }
            ExprKind::Cast(inner) => format!("({:?}){}", e.ty, self.key(inner)?),
            kind => crate::dissolve::is_const(e).then(|| format!("{kind:?}"))?,
        })
    }
}
