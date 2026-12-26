//! A number that nobody uses but as one of a wider type is of that type from the start:
//!
//! ```text
//! int part = dot(a, b);                  let part = dot(a, b) as i64;
//! long x = (long) part * dx / whole;     let x = part * dx / whole;
//! long y = (long) part * dy / whole;     let y = part * dy / whole;
//! ```
//!
//! So is a constant: `const BASE: i64 = 1000;` where the program always says `(long) BASE`.

use crate::dissolve::each_expr;
use crate::infer::Facts;
use crate::ir::*;
use crate::once::lists;
use crate::specialize::{Closed, MethodKey};
use hashbrown::HashMap;

/// What the program does with a number.
#[derive(Default)]
struct Uses {
    all: u32,
    /// How often it is made wider, and to what.
    wider: u32,
    to: Option<Type>,
    /// To several types.
    mixed: bool,
    /// How often it is only written: that is the same for whole numbers of any type.
    written: u32,
    lets: u32,
}

impl Uses {
    fn cast(&mut self, from: &Type, to: &Type) {
        let wider = match from {
            Type::I32 => matches!(to, Type::I64 | Type::F64),
            Type::I64 | Type::F32 => *to == Type::F64,
            _ => false,
        };
        if wider {
            self.wider += 1;
            self.mixed |= self.to.as_ref().is_some_and(|t| t != to);
            self.to = Some(to.clone());
        }
    }

    /// The type that all its uses have, if there are some.
    fn one(&self, least: u32) -> Option<&Type> {
        let to = self.to.as_ref().filter(|_| !self.mixed && self.wider >= least)?;
        let written = if *to == Type::I64 { self.written } else { 0 };
        (self.wider + written == self.all).then_some(to)
    }
}

pub fn improve(p: &Closed, _: &Facts) -> Option<Closed> {
    let mut statics: HashMap<(&str, &str), Uses> = HashMap::new();
    each_expr(p, &mut |e| {
        note(e, &mut |x, what| {
            if let ExprKind::Static { class, name } = &x.kind {
                what.add(statics.entry((class.as_str(), name.as_str())).or_default(), x);
            }
        });
    });
    let literal = |e: &Option<Expr>| {
        e.as_ref()
            .is_some_and(|e| matches!(e.kind, ExprKind::Int(_)) && matches!(e.ty, Type::I32 | Type::I64))
    };
    let constants: HashMap<(String, String), Type> = p
        .statics
        .iter()
        .filter(|s| literal(&s.init))
        .filter_map(|s| {
            let to = statics.get(&(&*s.class, &*s.name))?.one(1).filter(|to| **to == Type::I64)?;
            Some(((s.class.clone(), s.name.clone()), to.clone()))
        })
        .collect();
    let mut locals: HashMap<MethodKey, HashMap<String, Type>> = HashMap::new();
    for (k, m) in &p.methods {
        let body = m.body.as_deref().unwrap_or_default();
        let uses = std::cell::RefCell::new(HashMap::<&str, Uses>::new());
        walk(
            body,
            &mut |e| {
                note(e, &mut |x, what| {
                    if let ExprKind::Local(n) = &x.kind {
                        what.add(uses.borrow_mut().entry(n).or_default(), x);
                    }
                });
            },
            &mut |s| {
                if let StmtKind::Let { name, ty: Type::I32 | Type::I64 | Type::F32, init: Some(_) } = &s.kind
                {
                    uses.borrow_mut().entry(name).or_default().lets += 1;
                }
            },
        );
        let uses = uses.into_inner().into_iter().filter(|(_, u)| u.lets == 1);
        let found: HashMap<_, _> =
            uses.filter_map(|(n, u)| Some((n.to_string(), u.one(2)?.clone()))).collect();
        if !found.is_empty() {
            locals.insert(k.clone(), found);
        }
    }
    if constants.is_empty() && locals.is_empty() {
        return None;
    }
    let mut out = p.clone();
    for (k, m) in &mut out.methods {
        let Some(body) = &mut m.body else { continue };
        let here = locals.get(k);
        let of = |e: &Expr| match &e.kind {
            ExprKind::Local(n) => here?.get(n.as_str()),
            _ => None,
        };
        rewrite_stmts(body, &mut |e| retype(e, &|e| of(e).or_else(|| constant(&constants, e))));
        let mut change = |s: &mut Stmt| {
            if let StmtKind::Let { name, ty, init: Some(e) } = &mut s.kind
                && let Some(to) = here.and_then(|l| l.get(name.as_str()))
            {
                out.exprs += 1;
                let whole = Expr { id: out.exprs, ty: to.clone(), line: e.line, kind: ExprKind::Null };
                let inner = std::mem::replace(e, whole);
                e.kind = ExprKind::Cast(Box::new(inner));
                *ty = to.clone();
            }
        };
        lists(body, &mut 0, &mut |_, list| list.iter_mut().for_each(&mut change), &mut |_, _| {});
    }
    let fixed = |e: &mut Expr| retype(e, &|e| constant(&constants, e));
    for s in &mut out.statics {
        if let Some(e) = &mut s.init {
            rewrite(e, &mut |e| fixed(e));
            if let Some(to) = constants.get(&(s.class.clone(), s.name.clone())) {
                (e.ty, s.ty) = (to.clone(), to.clone());
            }
        }
    }
    for k in out.classes.values_mut().flat_map(|c| &mut c.constants) {
        k.args.iter_mut().for_each(|e| rewrite(e, &mut |e| fixed(e)));
    }
    Some(out)
}

fn constant<'t>(constants: &'t HashMap<(String, String), Type>, e: &Expr) -> Option<&'t Type> {
    match &e.kind {
        ExprKind::Static { class, name } => constants.get(&(class.clone(), name.clone())),
        _ => None,
    }
}

/// Drops the cast around what has the type now, and gives what is left that type.
fn retype<'t>(e: &mut Expr, of: &dyn Fn(&Expr) -> Option<&'t Type>) {
    if let ExprKind::Cast(inner) = &mut e.kind
        && of(inner).is_some_and(|to| *to == inner.ty && *to == e.ty)
    {
        let inner = std::mem::replace(&mut inner.kind, ExprKind::Null);
        e.kind = inner;
    } else if let Some(to) = of(e) {
        e.ty = to.clone();
    }
}

#[derive(Clone, Copy)]
enum What<'t> {
    There,
    Written,
    Cast(&'t Type),
}

impl What<'_> {
    fn add(self, to: &mut Uses, e: &Expr) {
        match self {
            What::There => to.all += 1,
            What::Written => to.written += 1,
            What::Cast(ty) => to.cast(&e.ty, ty),
        }
    }
}

/// Calls `f` for `e`, and for its parts of which only `e` can say what becomes of them.
fn note<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr, What)) {
    f(e, What::There);
    match &e.kind {
        ExprKind::Cast(inner) => f(inner, What::Cast(&e.ty)),
        ExprKind::Concat(parts) => parts.iter().for_each(|x| f(x, What::Written)),
        ExprKind::Op(name, args) if name.starts_with("out.print") => {
            args.iter().for_each(|x| f(x, What::Written));
        }
        _ => {}
    }
}
