//! Arrays in an array, each with a count of its own in a second array: `next[a][degree[a]++] = b`.
//! Each becomes a list. The second array goes, and the first begins with lists that have nothing in
//! them.

use super::{Grow, blocks, inside, stepped};
use crate::infer::pure;
use crate::ir::*;
use crate::specialize::Static;
use hashbrown::HashSet;

/// The count and the name for `n = i + 1;`.
pub fn one_more(s: &Stmt) -> Option<(&Expr, &str)> {
    let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind else { return None };
    match &value.kind {
        ExprKind::Binary { op: BinOp::Add, l, r } if matches!(r.kind, ExprKind::Int(1)) => match &l.kind {
            ExprKind::Local(name) => Some((target, name)),
            _ => None,
        },
        _ => None,
    }
}

/// How many arrays there are, and how long they are if it says so, where a new array is made.
pub fn sizes(e: &Expr) -> Option<&[Expr]> {
    match &e.kind {
        ExprKind::NewArray(dims) if dims.iter().all(pure) => Some(dims),
        _ => None,
    }
}

/// The new array with lists that have nothing in them.
pub fn empty_rows(e: &Expr) -> Option<Expr> {
    let sizes = sizes(e).filter(|s| matches!(s.len(), 1 | 2))?;
    let none = Expr { id: 0, ty: Type::I32, line: e.line, kind: ExprKind::Int(0) };
    Some(Expr { kind: ExprKind::NewArray(vec![sizes[0].clone(), none]), ..e.clone() })
}

/// Gives a list its type, and the array that it is in that of an array of such lists.
pub fn set_type(list: &mut Expr, ty: &Type) {
    if let ExprKind::Index { array, .. } = &mut list.kind {
        array.ty = Type::Array(Box::new(ty.clone()));
    }
    list.ty = ty.clone();
}

fn assigned(s: &Stmt) -> Option<(&Expr, &Expr)> {
    match &s.kind {
        StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => Some((target, value)),
        _ => None,
    }
}

impl Grow<'_> {
    /// Uses the array and the count by their places, where a local stands for one of them: `int[] row =
    /// rows[i];` and `int n = counts[i];`.
    pub fn by_place(&self, body: &mut Vec<Stmt>) {
        let mut i = 0;
        while i < body.len() {
            if self.stands_for(body, i) {
                body.remove(i);
            } else {
                i += 1;
            }
        }
        for s in body {
            inside(s, &mut |b| self.by_place(b));
            inner_bodies(s, &mut |b| self.by_place(b));
        }
    }

    /// Puts the place where the local of the statement at `at` is used, if it is the same all along.
    fn stands_for(&self, body: &mut [Stmt], at: usize) -> bool {
        let (first, rest) = body[at..].split_first_mut().expect("it is there");
        let StmtKind::Let { name, init: Some(place), .. } = &first.kind else { return false };
        let (array, count) = (self.pair.array.is(place), self.pair.count.is(place));
        // An array that has no other around it is what has the count, and not a name for it.
        if !(array && matches!(place.kind, ExprKind::Index { .. }) || count) || !steady(place) {
            return false;
        }
        let used = |s: &Stmt| {
            let mut found = false;
            walk_stmt(s, &mut |e| found |= matches!(&e.kind, ExprKind::Local(n) if n == name), &mut |_| {});
            found
        };
        // Until where the local is the same as the place.
        let mut names = HashSet::from([name.as_str()]);
        walk_expr(
            place,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind {
                    _ = names.insert(n)
                }
            },
            &mut |_| {},
        );
        let ends = rest.iter().position(|s| self.changes(s, &names));
        let ends = match ends {
            None if count => return false,
            None => rest.len(),
            // `counts[i] = n + 1;` is the last to use it.
            Some(end) => {
                let last = count
                    && matches!(one_more(&rest[end]), Some((c, n)) if n == name && crate::fill::same(c, place));
                if rest[end + usize::from(last)..].iter().any(used) {
                    return false;
                }
                end + usize::from(last)
            }
        };
        let (name, place) = (name.clone(), place.clone());
        for s in &mut rest[..ends] {
            rewrite_stmt(s, &mut |e| {
                if matches!(&e.kind, ExprKind::Local(n) if *n == name) {
                    *e = Expr { id: e.id, line: e.line, ..place.clone() };
                }
            });
        }
        true
    }

    /// Whether the statement can change one of the locals, the count, or which array is where, other
    /// than to make room.
    fn changes(&self, s: &Stmt, names: &HashSet<&str>) -> bool {
        let (array, count) = (self.pair.array.holder(), self.pair.count.holder());
        let mut found = false;
        let mut target = |e: &Expr| {
            found |= match &e.kind {
                ExprKind::Local(n) => names.contains(n.as_str()),
                _ => false,
            } || count.is(e)
                || array.is(e)
                || self.pair.count.is(e)
        };
        walk_stmt(
            s,
            &mut |e| match &e.kind {
                ExprKind::Assign { target: to, .. } | ExprKind::Update { target: to, .. } => target(to),
                _ => {}
            },
            &mut |_| {},
        );
        let mut calls = false;
        walk_stmt(
            s,
            &mut |e| {
                calls |= match &e.kind {
                    ExprKind::Call { method, .. } => self.reach.contains(method),
                    ExprKind::New { ctor, .. } => self.reach.contains(ctor),
                    ExprKind::Op(name, args) => {
                        !self.reach.is_empty() && name.starts_with("fn.")
                            || args.iter().any(|a| count.is(a)) && name.starts_with("array.fill")
                    }
                    _ => false,
                }
            },
            &mut |_| {},
        );
        found || calls
    }

    /// Lets the array begin with empty lists, and leaves out the array of the counts.
    pub fn rows(&mut self, statics: &[Static], body: &mut Vec<Stmt>) {
        let (array, count) = (self.pair.array.holder().clone(), self.pair.count.holder().clone());
        let nothing = |e: &Expr| match &e.kind {
            ExprKind::Static { class, name } => {
                let init = statics.iter().find(|s| s.class == *class && s.name == *name);
                init.and_then(|s| s.init.as_ref()).is_some_and(has_nothing)
            }
            _ => has_nothing(e),
        };
        self.begin(body, &nothing);
        // What is left of either has to be something that the lists do as well.
        let (mut named, mut known) = (0, 0);
        let mut look = |e: &Expr| {
            named += usize::from(array.is(e) || count.is(e));
            known += match &e.kind {
                ExprKind::Index { array: of, .. } => usize::from(array.is(of) || count.is(of)),
                ExprKind::Op(name, args) if name == "array.len" => {
                    usize::from(array.is(&args[0]) || count.is(&args[0]))
                }
                ExprKind::Assign { target, value } if array.is(target) => usize::from(
                    matches!(sizes(value), Some([_, none]) if matches!(none.kind, ExprKind::Int(0))),
                ),
                _ => 0,
            };
        };
        walk(body, &mut look, &mut |_| {});
        let mut lets = true;
        walk(body, &mut |_| {}, &mut |s| match &s.kind {
            StmtKind::Let { name, init, .. } if array.is_local(name) => {
                lets &= init.as_ref().is_some_and(|e| matches!(sizes(e), Some([_, _])));
            }
            StmtKind::Let { name, .. } => lets &= !count.is_local(name),
            StmtKind::Each { over, .. } => known += usize::from(array.is(over)),
            _ => {}
        });
        self.fits &= lets && named == known;
        let grow = &*self;
        rewrite_stmts(body, &mut |e| {
            if let ExprKind::Op(name, args) = &mut e.kind
                && name == "array.len"
                && count.is(&args[0])
            {
                args[0] = grow.beside(&array, &args[0]);
            }
        });
    }

    fn begin(&self, body: &mut Vec<Stmt>, nothing: &dyn Fn(&Expr) -> bool) {
        let (array, count) = (self.pair.array.holder(), self.pair.count.holder());
        let mut made = false;
        let mut i = 0;
        while i < body.len() {
            let s = &mut body[i];
            let line = s.line;
            let gone = match &mut s.kind {
                StmtKind::Let { name, init: Some(e), .. } if count.is_local(name) => sizes(e).is_some(),
                StmtKind::Let { name, init: Some(e), .. } if array.is_local(name) => {
                    if let Some(rows) = empty_rows(e) {
                        (*e, made) = (rows, true);
                    }
                    false
                }
                StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) => {
                    if array.is(target)
                        && let Some(rows) = empty_rows(value)
                    {
                        (**value, made) = (rows, true);
                    }
                    count.is(target) && sizes(value).is_some()
                }
                // The first arrays, all of them the same one without elements.
                StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. })
                    if made && name == "array.fill" && array.is(&args[0]) =>
                {
                    nothing(&args[1])
                }
                StmtKind::If { c, t, e } => e.is_empty() && self.first_made(c, t),
                _ => false,
            };
            if gone {
                body.remove(i);
                continue;
            }
            // `Arrays.fill(counts, 0);`
            if let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &s.kind
                && name == "array.fill"
                && count.is(&args[0])
                && matches!(args[1].kind, ExprKind::Int(0))
            {
                let over = self.beside(array, &args[0]);
                let name = format!("row#{line}");
                let row = Expr { id: 0, ty: self.type_of_array(), line, kind: ExprKind::Local(name.clone()) };
                let body = vec![Self::run("clear", vec![row], line)];
                s.kind = StmtKind::Each { label: None, name, ty: self.type_of_array(), over, body };
            }
            // `for (int n : counts)`
            if let StmtKind::Each { name, ty, over, body, .. } = &mut s.kind
                && count.is(over)
            {
                let mut kept = true;
                walk(
                    body,
                    &mut |e| {
                        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                            kept &= !matches!(&target.kind, ExprKind::Local(n) if n == name);
                        }
                    },
                    &mut |_| {},
                );
                if kept {
                    *over = self.beside(array, over);
                    *ty = self.type_of_array();
                    rewrite_stmts(body, &mut |e| {
                        if matches!(&e.kind, ExprKind::Local(n) if n == name) {
                            let row = Expr { ty: self.type_of_array(), ..e.clone() };
                            *e = Self::op("array.len", vec![row], Type::I32, e.line);
                        }
                    });
                }
            }
            // What gives a new array its own arrays, before anything is in one.
            if made {
                self.without_first(&mut body[i]);
                if blocks(&body[i]).iter().any(|b| b.is_empty())
                    && matches!(body[i].kind, StmtKind::Loop { .. })
                {
                    body.remove(i);
                    continue;
                }
                made = !self.puts(&body[i]);
            }
            i += 1;
        }
        for s in body {
            inside(s, &mut |b| self.begin(b, nothing));
            inner_bodies(s, &mut |b| self.begin(b, nothing));
        }
    }

    /// Whether `if (rows[i] == null) rows[i] = new int[4];` is what the statement does.
    fn first_made(&self, test: &Expr, then: &[Stmt]) -> bool {
        matches!(&test.kind, ExprKind::Binary { op: BinOp::Eq, l, r }
            if self.pair.array.is(l) && matches!(r.kind, ExprKind::Null)
                && matches!(then, [s] if matches!(assigned(s), Some((to, new)) if crate::fill::same(to, l) && sizes(new).is_some())))
    }

    /// Leaves out `rows[i] = new int[4];`, unless something is in one of them by then.
    fn without_first(&self, s: &mut Stmt) {
        if self.puts(s) {
            return;
        }
        inside(s, &mut |b| {
            b.retain(|s| {
                !matches!(assigned(s), Some((to, new)) if self.pair.array.is(to) && matches!(sizes(new), Some([_])))
            });
            b.iter_mut().for_each(|s| self.without_first(s));
        });
    }

    /// Whether the statement can put something into one of the lists.
    fn puts(&self, s: &Stmt) -> bool {
        let mut found = stepped(s).is_some_and(|(e, _)| self.pair.count.is(e));
        walk_stmt(
            s,
            &mut |e| {
                found |= match &e.kind {
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        self.pair.count.is(target)
                    }
                    ExprKind::Call { method, .. } => self.reach.contains(method),
                    ExprKind::New { ctor, .. } => self.reach.contains(ctor),
                    ExprKind::Op(name, _) => !self.reach.is_empty() && name.starts_with("fn."),
                    _ => false,
                }
            },
            &mut |_| {},
        );
        found
    }
}

/// Whether the place is made of locals and numbers alone, so that it stays where it is until one of
/// them changes.
fn steady(place: &Expr) -> bool {
    match &place.kind {
        ExprKind::Local(_)
        | ExprKind::This
        | ExprKind::Int(_)
        | ExprKind::Static { .. }
        | ExprKind::Str(_) => true,
        ExprKind::Field { obj, .. } => steady(obj),
        ExprKind::Index { array, index } => steady(array) && fixed(index),
        _ => fixed(place),
    }
}

/// Whether the number is made of locals and other numbers alone.
fn fixed(e: &Expr) -> bool {
    let mut fixed = pure(e);
    walk_expr(
        e,
        &mut |e| {
            fixed &= !matches!(
                e.kind,
                ExprKind::Field { .. }
                    | ExprKind::Static { .. }
                    | ExprKind::Index { .. }
                    | ExprKind::Call { .. }
            )
        },
        &mut |_| {},
    );
    fixed
}

fn has_nothing(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::NewArray(dims) => matches!(&dims[..], [none] if matches!(none.kind, ExprKind::Int(0))),
        ExprKind::Items(all) => all.is_empty(),
        _ => false,
    }
}
