//! What the comparison of two texts gives: how far apart the first characters are that differ. Of nearly
//! all comparisons only the sign is asked, and that is all that an `Ordering` says. Where a program shows
//! the number, or counts with it, it is the number that has to be there.

use crate::generate::THEN;
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// Where the value of an expression goes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum To<'a> {
    /// It is compared with 0, or orders things.
    Sign,
    /// Its size can be told.
    Number,
    Local(&'a MethodKey, &'a str),
    /// What a method gives.
    Result(MethodKey),
    /// What a function gives that is a value itself.
    Function,
}

/// Turns the comparisons whose number is told into what gives that number.
pub fn improve(p: &mut Closed) {
    let told = told(p);
    if told.is_empty() {
        return;
    }
    let mut next = p.exprs;
    let mut change = |e: &mut Expr| {
        if !told.contains(&e.id) {
            return;
        }
        let ExprKind::Op(name, args) = &mut e.kind else { return };
        if name == "str.compare_ignore_case" {
            *name = "str.distance_ignore_case".into();
        } else if args[0].ty == Type::Str {
            *name = "str.distance".into();
        } else {
            let mut wide = |e: Expr| {
                next += 1;
                Box::new(Expr { id: next, ty: Type::I32, line: e.line, kind: ExprKind::Cast(Box::new(e)) })
            };
            let r = wide(args.pop().expect("a comparison has two sides"));
            let l = wide(args.pop().expect("a comparison has two sides"));
            e.kind = ExprKind::Binary { op: BinOp::Sub, l, r };
        }
    };
    for m in p.methods.values_mut() {
        m.body.iter_mut().for_each(|b| rewrite_stmts(b, &mut change));
    }
    p.statics.iter_mut().filter_map(|s| s.init.as_mut()).for_each(|e| rewrite(e, &mut change));
    p.exprs = next;
}

/// The comparisons that give a distance of which more than the sign can be told.
fn told(p: &Closed) -> HashSet<ExprId> {
    let mut flow = Flow { p, of: &p.entry, ways: HashMap::new(), found: Vec::new() };
    for (k, m) in &p.methods {
        flow.of = k;
        flow.all(m.body.as_deref().unwrap_or_default(), &To::Result(k.clone()), &To::Number);
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| flow.value(e, &To::Number));
    if flow.found.is_empty() {
        return HashSet::new();
    }
    // Back from where a number is told to where it comes from.
    let mut known: HashSet<To> = HashSet::from_iter([To::Number]);
    let mut work = vec![To::Number];
    while let Some(to) = work.pop() {
        for from in flow.ways.get(&to).into_iter().flatten() {
            if known.insert(from.clone()) {
                work.push(from.clone());
            }
        }
    }
    flow.found.into_iter().filter(|(_, to)| known.contains(to)).map(|(id, _)| id).collect()
}

struct Flow<'a> {
    p: &'a Closed,
    of: &'a MethodKey,
    /// What goes to each place.
    ways: HashMap<To<'a>, Vec<To<'a>>>,
    /// The comparisons that give a distance, with where that goes.
    found: Vec<(ExprId, To<'a>)>,
}

impl<'a> Flow<'a> {
    fn way(&mut self, from: To<'a>, to: &To<'a>) {
        if *to != To::Sign && from != *to {
            self.ways.entry(to.clone()).or_default().push(from);
        }
    }

    /// `back`: where what is returned goes; `out`: where what a block gives goes.
    fn all(&mut self, body: &'a [Stmt], back: &To<'a>, out: &To<'a>) {
        body.iter().for_each(|s| self.stmt(s, back, out));
    }

    fn stmt(&mut self, s: &'a Stmt, back: &To<'a>, out: &To<'a>) {
        match &s.kind {
            StmtKind::Let { name, init: Some(e), .. } => self.value(e, &To::Local(self.of, name)),
            StmtKind::Return(Some(e)) => self.value(e, back),
            StmtKind::Yield(e) => self.value(e, out),
            StmtKind::Expr(e) => self.value(e, &To::Sign),
            _ => stmt_parts(s, &mut |part| match part {
                Part::Expr(e) => self.value(e, &To::Number),
                Part::Stmt(s) => self.stmt(s, back, out),
            }),
        }
    }

    fn value(&mut self, e: &'a Expr, to: &To<'a>) {
        let zero = |e: &Expr| matches!(e.kind, ExprKind::Int(0));
        match &e.kind {
            ExprKind::Local(n) if e.ty == Type::I32 => self.way(To::Local(self.of, n), to),
            ExprKind::Assign { target, value } => {
                self.value(target, to);
                match &target.kind {
                    ExprKind::Local(n) => self.value(value, &To::Local(self.of, n)),
                    _ => self.value(value, &To::Number),
                }
            }
            ExprKind::Binary { op, l, r } if op.turned().is_some() && zero(r) => self.value(l, &To::Sign),
            ExprKind::Binary { op, l, r } if op.turned().is_some() && zero(l) => self.value(r, &To::Sign),
            ExprKind::Unary { op: UnOp::Neg, e } => self.value(e, to),
            ExprKind::Cond { c, t, e } => {
                self.value(c, &To::Number);
                self.value(t, to);
                self.value(e, to);
            }
            ExprKind::Match { subject, arms } => {
                self.value(subject, &To::Number);
                for arm in arms {
                    arm.guard.iter().for_each(|g| self.value(g, &To::Number));
                    // A function's `return` cannot be in an arm of a value.
                    self.all(&arm.body, &To::Number, to);
                }
            }
            ExprKind::Lambda { body, .. } => self.all(body, &To::Function, &To::Number),
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                let owners: Vec<String> = if *direct {
                    self.p.implementation(class, method).into_iter().collect()
                } else {
                    self.p.owners(class, method).into_iter().map(str::to_string).collect()
                };
                for owner in owners {
                    let k = (owner, method.clone());
                    if let Some((k, m)) = self.p.methods.get_key_value(&k) {
                        for (q, a) in m.params.iter().zip(args).filter(|(_, a)| a.ty == Type::I32) {
                            self.value(a, &To::Local(k, &q.name));
                        }
                    }
                    self.way(To::Result(k), to);
                }
                recv.iter().for_each(|r| self.value(r, &To::Number));
                args.iter().filter(|a| a.ty != Type::I32).for_each(|a| self.value(a, &To::Number));
            }
            ExprKind::Op(name, args) => {
                let to = match name.as_str() {
                    "int.signum" => &To::Sign,
                    THEN => to,
                    "compare" | "str.compare_ignore_case" => {
                        self.compared(e, args, to);
                        &To::Number
                    }
                    "call" => {
                        self.way(To::Function, to);
                        &To::Number
                    }
                    _ => &To::Number,
                };
                args.iter().for_each(|a| self.value(a, to));
            }
            _ => parts(e, &mut |part| match part {
                Part::Expr(e) => self.value(e, &To::Number),
                Part::Stmt(s) => self.stmt(s, &To::Number, &To::Number),
            }),
        }
    }

    fn compared(&mut self, e: &'a Expr, args: &'a [Expr], to: &To<'a>) {
        match &args[0].ty {
            Type::Str | Type::Char | Type::I8 | Type::I16 => self.found.push((e.id, to.clone())),
            Type::Class(c, _) => {
                let method = "compareTo/1".to_string();
                for owner in self.p.owners(c, &method) {
                    self.way(To::Result((owner.to_string(), method.clone())), to);
                }
            }
            _ => {}
        }
    }
}
