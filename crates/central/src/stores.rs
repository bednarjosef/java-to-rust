//! A value that a local is given and that nothing reads before the local gets the next one is not
//! worked out: `int least = 0;` before an `if` that gives it another value in both of its branches,
//! or a last step after which the function returns.

use crate::dissolve::{Wanted, what_acts};
use crate::ir::*;
use crate::specialize::Closed;
use hashbrown::HashSet;

/// The locals whose values something still reads.
type Live = HashSet<String>;

/// Takes such values away, and says whether there were any.
pub fn stores(p: &mut Closed, wanted: &Wanted) -> bool {
    let mut any = false;
    for m in p.methods.values_mut() {
        let Some(body) = &mut m.body else { continue };
        let names = followed(body);
        if names.is_empty() {
            continue;
        }
        let mut flow = Flow { wanted, names, ways_out: Live::new(), looks: false, any: false };
        flow.body(body, Live::new());
        any |= flow.any;
    }
    any
}

/// The locals that are given values where the order of the statements says who reads them: no
/// function has them, and no failure that is caught leads past a value.
fn followed(body: &[Stmt]) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut others = HashSet::new();
    let mut inside = |e: &Expr| {
        if let ExprKind::Local(n) = &e.kind {
            others.insert(n.clone());
        }
    };
    walk(
        body,
        &mut |e| {
            if matches!(e.kind, ExprKind::Lambda { .. }) {
                walk_expr(e, &mut inside, &mut |_| {});
            }
        },
        &mut |s| {
            if let Some((target, ..)) = given(s) {
                names.insert(target.to_string());
            }
        },
    );
    walk(body, &mut |_| {}, &mut |s| {
        if matches!(s.kind, StmtKind::Try { .. }) {
            walk_stmt(s, &mut inside, &mut |_| {});
        }
    });
    names.retain(|n| !others.contains(n));
    names
}

/// The local that the statement gives a value, the value, and whether it reads the one before.
fn given(s: &Stmt) -> Option<(&str, &Expr, bool)> {
    let (target, value, reads) = match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => (target, value, false),
        StmtKind::Expr(Expr { kind: ExprKind::Update { target, value, .. }, .. }) => (target, value, true),
        _ => return None,
    };
    let ExprKind::Local(n) = &target.kind else { return None };
    Some((n, value, reads))
}

/// Goes through a function from its end to its start.
struct Flow<'a> {
    wanted: &'a Wanted,
    names: HashSet<String>,
    /// What can be read after a jump out of any of the loops and blocks around.
    ways_out: Live,
    /// It only finds out what is read.
    looks: bool,
    any: bool,
}

impl Flow<'_> {
    fn reads(&self, e: &Expr, live: &mut Live) {
        walk_expr(
            e,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind
                    && self.names.contains(n)
                {
                    live.insert(n.clone());
                }
            },
            &mut |_| {},
        );
    }

    /// Goes through the statements, after which those locals are read, and gives the ones that are
    /// read from the first statement on.
    fn body(&mut self, body: &mut Vec<Stmt>, mut live: Live) -> Live {
        for i in (0..body.len()).rev() {
            live = self.stmt(&mut body[i], live);
            if matches!(&body[i].kind, StmtKind::Block(b) if b.is_empty()) {
                body.remove(i);
            }
        }
        live
    }

    fn stmt(&mut self, s: &mut Stmt, mut live: Live) -> Live {
        if let Some((n, value, reads)) = given(s)
            && self.names.contains(n)
        {
            if live.contains(n) {
                if !reads {
                    live.remove(n);
                }
                self.reads(value, &mut live);
                return live;
            }
            let left = what_acts(value, self.wanted).cloned();
            if self.looks {
                left.iter().for_each(|e| self.reads(e, &mut live));
                return live;
            }
            self.any = true;
            s.kind = left.map_or(StmtKind::Block(Vec::new()), StmtKind::Expr);
        }
        match &mut s.kind {
            StmtKind::Let { name, init, .. } => {
                if let Some(e) = init {
                    if self.names.contains(name)
                        && !live.contains(name)
                        && what_acts(e, self.wanted).is_none()
                    {
                        if !self.looks {
                            *init = None;
                            self.any = true;
                        }
                    } else {
                        live.remove(name);
                        self.reads(e, &mut live);
                    }
                }
            }
            StmtKind::If { c, t, e } => {
                let mut either = self.body(t, live.clone());
                either.extend(self.body(e, live));
                live = either;
                self.reads(c, &mut live);
            }
            StmtKind::Loop { cond, update, body, .. } => {
                // Without a condition, only a jump leads out of it.
                let ends = !matches!(cond, None | Some(Expr { kind: ExprKind::Bool(true), .. }));
                let mut first = if ends { live.clone() } else { Live::new() };
                cond.iter().for_each(|c| self.reads(c, &mut first));
                live = self.round(live, first, |g, next| {
                    let next = g.body(update, next);
                    // `continue` leads to the end of the round.
                    g.within(&next.clone(), |g| g.body(body, next))
                });
            }
            StmtKind::Each { over, body, .. } => {
                live = self.round(live.clone(), live, |g, next| g.body(body, next));
                self.reads(over, &mut live);
            }
            StmtKind::Block(body) => live = self.body(body, live),
            StmtKind::Labeled { body, .. } => {
                let after = live.clone();
                live = self.within(&after, |g| g.body(body, live));
            }
            StmtKind::Expr(Expr { kind: ExprKind::Match { subject, arms }, .. }) => {
                let after = live;
                live = after.clone();
                for arm in arms {
                    live.extend(self.body(&mut arm.body, after.clone()));
                    arm.guard.iter().for_each(|e| self.reads(e, &mut live));
                }
                self.reads(subject, &mut live);
            }
            StmtKind::Return(e) => {
                live = Live::new();
                e.iter().for_each(|e| self.reads(e, &mut live));
            }
            StmtKind::Throw(e) => {
                live = Live::new();
                self.reads(e, &mut live);
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => live = self.ways_out.clone(),
            _ => {
                live.extend(self.ways_out.iter().cloned());
                let mut found = Vec::new();
                stmt_children(s, &mut |e| found.push(e), &mut |_| {});
                found.into_iter().for_each(|e| self.reads(e, &mut live));
            }
        }
        live
    }

    /// Goes through the round of a loop, before each of which `around` is read, or what the round
    /// itself reads.
    fn round(&mut self, after: Live, mut around: Live, mut f: impl FnMut(&mut Self, Live) -> Live) -> Live {
        let mut run = |g: &mut Self, around: &Live| {
            let out = after.union(around).cloned().collect();
            g.within(&out, |g| f(g, around.clone()))
        };
        let looks = std::mem::replace(&mut self.looks, true);
        loop {
            let mut next = run(self, &around);
            next.extend(around.iter().cloned());
            if next.len() == around.len() {
                break;
            }
            around = next;
        }
        self.looks = looks;
        if !looks {
            run(self, &around);
        }
        around
    }

    /// Goes through what a loop or a block with a name holds, from which a jump leads to `out`.
    fn within<T>(&mut self, out: &Live, f: impl FnOnce(&mut Self) -> T) -> T {
        let mut out = out.clone();
        out.extend(self.ways_out.iter().cloned());
        let before = std::mem::replace(&mut self.ways_out, out);
        let done = f(self);
        self.ways_out = before;
        done
    }
}
