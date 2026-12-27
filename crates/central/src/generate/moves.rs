//! Moving a value out of the place that holds it. Rust proves a move out of a local by itself; one
//! out of a field or an element leaves something behind (`take`), which means the same only where
//! the place is given its next value before anything looks at it. That is found here.

use super::expr::tight;
use super::*;

/// What of an expression matters to a place that is about to be emptied.
#[derive(Default)]
struct Seen {
    /// How often it reads the place itself.
    reads: usize,
    /// It reads what may be the same place under another name, or runs code that can.
    other: bool,
}

/// What statements do with a text that they are lent, and that something else has by now.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Back {
    /// They look at it, or end without it.
    Lost,
    /// They do nothing about it.
    Open,
    /// They give it back.
    Given,
    /// They give it back, and what comes after them does not run.
    Left,
}

fn uses(e: &Expr, name: &str) -> usize {
    let mut n = 0;
    walk_expr(e, &mut |e| n += usize::from(matches!(&e.kind, ExprKind::Local(x) if x == name)), &mut |_| {});
    n
}

impl Gen<'_> {
    /// The places that `s` can empty, since one of the statements after it fills them again before
    /// anything reads them.
    pub fn refilled(&self, s: &Stmt, rest: &[Stmt]) -> Vec<Expr> {
        let (value, name) = match &s.kind {
            StmtKind::Let { init: Some(e), name, .. } => (e, Some(name)),
            StmtKind::Expr(Expr { kind: ExprKind::Assign { value, .. }, .. }) => (&**value, None),
            StmtKind::Expr(e @ Expr { kind: ExprKind::Call { .. }, .. }) => (e, None),
            _ => return Vec::new(),
        };
        let mut places: Vec<&Expr> = Vec::new();
        let mut lent: Vec<&Expr> = Vec::new();
        walk_expr(
            value,
            &mut |e| {
                if let ExprKind::Local(n) = &e.kind
                    && self.locals.get(n).is_some_and(|l| l.param.is_some() && !l.owned && self.is_text(l.ty))
                {
                    lent.push(e);
                }
                if matches!(e.kind, ExprKind::Field { .. } | ExprKind::Index { .. } | ExprKind::Static { .. })
                {
                    places.push(e);
                }
            },
            &mut |_| {},
        );
        places.retain(|p| self.emptied_place(p) && self.filled_later(p, value, name, rest));
        // The assignment's own target is worked out after its value.
        if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, .. }, .. }) = &s.kind {
            places.retain(|p| !self.sees(target, p).other && self.sees(target, p).reads == 0);
        }
        lent.retain(|e| {
            let ExprKind::Local(n) = &e.kind else { return false };
            uses(value, n) == 1 && !self.can_stop(value) && self.given_back(n, rest) >= Back::Given
        });
        places.into_iter().chain(lent).cloned().collect()
    }

    /// Whether the statements give the local, which lends a text of the caller, that text back before
    /// they look at it, wherever they end.
    fn given_back(&self, n: &str, body: &[Stmt]) -> Back {
        for (i, s) in body.iter().enumerate() {
            match &s.kind {
                StmtKind::Expr(Expr { kind: ExprKind::Op(op, args), .. })
                    if op == crate::lent_texts::BACK
                        && matches!(&args[0].kind, ExprKind::Local(x) if x == n) =>
                {
                    return if body::diverges(&body[i..]) { Back::Left } else { Back::Given };
                }
                StmtKind::If { c, t, e } if uses(c, n) == 0 && !self.can_stop(c) => {
                    match (self.given_back(n, t), self.given_back(n, e)) {
                        (Back::Open, Back::Open | Back::Left) | (Back::Left, Back::Open) => {}
                        (Back::Lost, _) | (_, Back::Lost) | (Back::Open, _) | (_, Back::Open) => {
                            return Back::Lost;
                        }
                        (one, other) => return one.min(other),
                    }
                }
                _ => {
                    let mut quiet = true;
                    let mut leaves = false;
                    walk_stmt(
                        s,
                        &mut |e| {
                            quiet &= !matches!(&e.kind, ExprKind::Local(x) if x == n) && !self.stops(e);
                        },
                        &mut |s| {
                            leaves |= matches!(
                                s.kind,
                                StmtKind::Return(_)
                                    | StmtKind::Break(Some(_))
                                    | StmtKind::Continue(Some(_))
                                    | StmtKind::Throw(_)
                                    | StmtKind::Yield(_)
                            )
                        },
                    );
                    if !quiet || leaves || matches!(s.kind, StmtKind::Break(_) | StmtKind::Continue(_)) {
                        return Back::Lost;
                    }
                }
            }
        }
        Back::Open
    }

    /// The array that `s` copies into another one, if it gets another value before anything looks at
    /// it again: `System.arraycopy(rows, 0, more, 0, size); rows = more;`.
    pub fn copied_and_left(&self, s: &Stmt, rest: &[Stmt]) -> Option<Expr> {
        let StmtKind::Expr(Expr { kind: ExprKind::Op(name, args), .. }) = &s.kind else { return None };
        (name == "array.copy" && steady_path(&args[0]) && self.filled_after(&args[0], None, rest))
            .then(|| args[0].clone())
    }

    /// Two places have the same elements from here on, which is one thing where they can change. An
    /// array without elements cannot.
    pub fn held_twice(&mut self, from: &Expr, elem: Ty) {
        if self.is_value(elem)
            || crate::sentinels::stands_alone(from)
            || self.emptied.iter().chain(&self.given_up).any(|p| same_spot(p, from))
        {
            return;
        }
        if let Some(r) = self.sharing(elem) {
            self.repair(r);
        }
    }

    fn filled_later(&self, place: &Expr, value: &Expr, name: Option<&String>, rest: &[Stmt]) -> bool {
        let seen = self.sees(value, place);
        seen.reads == 1
            && !seen.other
            && !self.can_stop(value)
            && self.filled_after(place, name.map(|n| (n, value)), rest)
    }

    /// `named`: what the statement before them gives a value, and that value.
    fn filled_after(&self, place: &Expr, named: Option<(&String, &Expr)>, rest: &[Stmt]) -> bool {
        for (i, s) in rest.iter().enumerate() {
            if let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &s.kind
                && same_spot(target, place)
            {
                let seen = self.sees(value, place);
                let mut moves = false;
                walk_expr(
                    value,
                    &mut |e| {
                        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                            moves |= reaches_through(place, target);
                        }
                    },
                    &mut |_| {},
                );
                return seen.reads == 0 && !seen.other && !moves && !self.can_stop(value);
            }
            // `if (x == null) return ..;` right after `x = place`: the place had nothing either.
            if i == 0
                && let (Some((n, value)), StmtKind::If { c, t, e }) = (named, &s.kind)
                && e.is_empty()
                && body::is_null_test(c, n)
                && body::diverges(t)
                && same_spot(value, place)
            {
                continue;
            }
            let (mut quiet, mut leaves) = (true, false);
            walk_stmt(
                s,
                &mut |e| {
                    let seen = self.sees_itself(e, place);
                    quiet &= seen.reads == 0 && !seen.other && !self.stops(e);
                    if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind {
                        quiet &= !reaches_through(place, target);
                    }
                },
                &mut |s| {
                    leaves |= matches!(
                        s.kind,
                        StmtKind::Return(_)
                            | StmtKind::Break(_)
                            | StmtKind::Continue(_)
                            | StmtKind::Throw(_)
                            | StmtKind::Yield(_)
                    )
                },
            );
            if !quiet || leaves {
                return false;
            }
        }
        false
    }

    /// Whether `target = value` can empty the target while it works the value out.
    pub fn refills(&self, target: &Expr, value: &Expr) -> bool {
        if matches!(target.kind, ExprKind::Local(_)) {
            return true;
        }
        if !self.emptied_place(target) {
            return false;
        }
        let seen = self.sees(value, target);
        seen.reads == 1 && !seen.other && !self.can_stop(value)
    }

    /// Whether the new value can be worked out before the old one leaves the place.
    pub fn replaceable(&self, place: &Expr, value: &Expr) -> bool {
        let seen = self.sees(value, place);
        let field = match &place.kind {
            ExprKind::Field { class, name, .. } => {
                !self.is_exception(class)
                    && matches!(self.family(class).form, Form::Struct | Form::Flat)
                    && !self.varied(class, name)
            }
            _ => true,
        };
        field && steady_path(place) && seen.reads == 0 && !seen.other
    }

    /// Whether what is in the place can leave it before `first` runs, with only its fields read from
    /// then on, one of which `last` gives the place as its next value.
    pub fn leaves_for_good(&self, place: &Expr, first: &[Stmt], last: &Stmt) -> bool {
        let StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. }) = &last.kind else {
            return false;
        };
        let next = matches!(&value.kind, ExprKind::Field { obj, .. } if same_spot(obj, place));
        if !next || !same_spot(target, place) || !self.emptied_place(place) {
            return false;
        }
        let quiet = |e: &Expr| {
            let (mut whole, mut fields, mut written) = (0, 0, false);
            walk_expr(
                e,
                &mut |x| {
                    whole += usize::from(same_spot(x, place));
                    match &x.kind {
                        ExprKind::Field { obj, .. } => fields += usize::from(same_spot(obj, place)),
                        ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                            written |= reaches_through(place, target) || goes_on_from(target, place);
                        }
                        _ => {}
                    }
                },
                &mut |_| {},
            );
            whole == fields && !written && !self.sees(e, place).other && !self.can_stop(e)
        };
        quiet(value)
            && first.iter().all(|s| match &s.kind {
                StmtKind::Let { init, .. } => init.as_ref().is_none_or(quiet),
                StmtKind::Expr(e) => quiet(e),
                _ => false,
            })
    }

    /// The place where the statements, which end where they end, give away what is in `place`, if it is
    /// the last thing that they ask it for: what is there can leave it before they run.
    pub fn given_away(&self, place: &Expr, first: &[Stmt]) -> Option<ExprId> {
        if !self.emptied_place(place) {
            return None;
        }
        let (mut quiet, mut goes_on, mut given, mut last) = (true, true, Vec::new(), 0);
        let is = |e: &Expr| same_spot(e, place);
        for s in first {
            walk_stmt(
                s,
                &mut |e| {
                    if is(e) {
                        last = e.id;
                        return;
                    }
                    quiet &= !self.sees_itself(e, place).other && !self.stops(e);
                    match &e.kind {
                        ExprKind::Assign { target, value } => {
                            quiet &= !reaches_through(place, target);
                            given.extend(is(value).then_some(value.id));
                        }
                        ExprKind::Update { target, .. } => quiet &= !reaches_through(place, target),
                        ExprKind::Call { args, .. } | ExprKind::New { args, .. } => {
                            given.extend(args.iter().filter(|a| is(a)).map(|a| a.id));
                        }
                        ExprKind::Op(op, args) if crate::touches::changes(op) && !op.starts_with("sb.") => {
                            given.extend(args.iter().skip(1).filter(|a| is(a)).map(|a| a.id));
                        }
                        _ => {}
                    }
                },
                &mut |s| {
                    goes_on &= !matches!(
                        s.kind,
                        StmtKind::Return(_)
                            | StmtKind::Break(_)
                            | StmtKind::Continue(_)
                            | StmtKind::Throw(_)
                            | StmtKind::Yield(_)
                            | StmtKind::Loop { .. }
                            | StmtKind::Each { .. }
                    )
                },
            );
        }
        (quiet && goes_on && given == [last]).then_some(last)
    }

    /// Whether the place has something to leave behind, and is found without running anything.
    fn emptied_place(&self, place: &Expr) -> bool {
        let Some(t) = self.f.exprs[place.id as usize] else { return false };
        if self.is_copy(t) || !steady_path(place) {
            return false;
        }
        let null = match &place.kind {
            ExprKind::Field { class, name, .. } => {
                let key = (class.clone(), name.clone());
                if self.is_exception(class)
                    || matches!(self.family(class).form, Form::Enum | Form::Constants)
                    || self.varied(class, name)
                {
                    return false;
                }
                self.f.null(self.f.fields[&key]) || self.plan.optional.contains(&key)
            }
            ExprKind::Static { class, name } => {
                if self.constant(class, name).is_some() {
                    return false;
                }
                self.f.null(self.f.statics[&(class.clone(), name.clone())])
            }
            ExprKind::Index { array, .. } => self.f.null(self.f.arg(self.f.of(array), 0)),
            _ => return false,
        };
        null || self.is_container(t) || self.is_text(t) && self.f.dynamic(t)
    }

    /// What `e` and all that is in it sees of the place.
    fn sees(&self, e: &Expr, place: &Expr) -> Seen {
        if same_spot(e, place) {
            return Seen { reads: 1, other: false };
        }
        let mut seen = Seen::default();
        // A path that goes on from the place is not another name for it.
        if !goes_on_from(e, place) {
            seen = self.sees_itself(e, place);
        }
        let mut parts = Vec::new();
        let mut stmts = false;
        children(e, &mut |x| parts.push(x), &mut |_| stmts = true);
        seen.other |= stmts;
        for x in parts {
            let more = self.sees(x, place);
            seen.reads += more.reads;
            seen.other |= more.other;
        }
        seen
    }

    /// The same for `e` alone, without what is in it.
    fn sees_itself(&self, e: &Expr, place: &Expr) -> Seen {
        if same_spot(e, place) {
            return Seen { reads: 1, other: false };
        }
        let field = match &place.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                Some((class.clone(), name.clone()))
            }
            _ => None,
        };
        let node = match &place.kind {
            ExprKind::Index { array, .. } => self.f.exprs[array.id as usize].map(|t| self.f.root(t.node)),
            _ => None,
        };
        let is_node =
            |x: &Expr| node.is_some() && self.f.exprs[x.id as usize].map(|t| self.f.root(t.node)) == node;
        let runs = |k: &MethodKey| {
            let does = self.plan.does.get(k);
            // Of the functions that a method is given or finds, those count that can be there.
            let asks = |f| self.plan.touches.of(k).is_none_or(|d| d.asks(f));
            does.is_some_and(|d| {
                d.opaque && field.as_ref().is_none_or(asks)
                    || field.as_ref().is_some_and(|f| d.reads.contains(f))
            }) || node.is_some_and(|n| self.plan.looks(k, n))
        };
        let other = match &e.kind {
            ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                field.as_ref().is_some_and(|(c, n)| c == class && n == name)
            }
            ExprKind::Index { array, .. } => is_node(array),
            ExprKind::Lambda { .. } => true,
            ExprKind::Op(name, args) => {
                crate::plan::opaque(self.p, self.f, name, args)
                    || !matches!(name.as_str(), "len" | "array.len" | "is_empty") && args.iter().any(is_node)
            }
            ExprKind::Concat(args) => crate::plan::opaque(self.p, self.f, "concat", args),
            ExprKind::Call { class, method, direct, .. } => {
                if *direct {
                    runs(&(class.clone(), method.clone()))
                } else {
                    self.p.targets(class, method).into_iter().any(|(_, o)| runs(&(o, method.clone())))
                }
            }
            ExprKind::New { ctor, .. } => match &e.ty {
                Type::Class(c, _) => !self.is_exception(c) && runs(&(c.clone(), ctor.clone())),
                _ => true,
            },
            _ => false,
        };
        Seen { reads: 0, other }
    }

    /// Whether working `e` out can end in a failure that something catches: what is caught could
    /// then find the place empty.
    fn can_stop(&self, e: &Expr) -> bool {
        let mut found = false;
        walk_expr(e, &mut |x| found |= self.stops(x), &mut |_| {});
        found
    }

    fn stops(&self, e: &Expr) -> bool {
        let caught = self.failures.observed.get(&self.failing()).is_some_and(|o| !o.is_empty())
            || self.around.iter().any(|a| matches!(a, Around::Closure { .. } | Around::Finally(_)));
        if !caught {
            return false;
        }
        match &e.kind {
            ExprKind::Null
            | ExprKind::Bool(_)
            | ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Char(_)
            | ExprKind::Str(_)
            | ExprKind::Local(_)
            | ExprKind::This
            | ExprKind::Static { .. }
            | ExprKind::Enum { .. }
            | ExprKind::Assign { .. } => false,
            ExprKind::Field { obj, .. } => !matches!(obj.kind, ExprKind::This),
            ExprKind::New { ctor, .. } => match &e.ty {
                Type::Class(c, _) => {
                    let key = self.group_of(&(c.clone(), ctor.clone()));
                    self.failures.fails.contains(&key)
                        || self.failures.tested.contains(&key)
                        || self.failures.panics.get(&key).is_some_and(|p| !p.is_empty())
                }
                _ => true,
            },
            _ => true,
        }
    }

    /// The value of `e` moved out of where it is, if that place is one that can be emptied now.
    pub fn moved_out(&mut self, e: &Expr) -> Option<Val> {
        if let ExprKind::Cast(inner) = &e.kind
            && matches!((&inner.ty, &e.ty), (Type::Class(..), Type::Class(..)))
        {
            return self.moved_out(inner);
        }
        if self.parting.contains(&e.id)
            && let Some(l) = self.alias(e).filter(|l| l.mode == Mode::Own && !l.null)
        {
            return Some(Val { mode: Mode::Own, ..self.local_val(&l) });
        }
        if self.emptied.iter().any(|p| same_spot(p, e)) {
            if let ExprKind::Local(n) = &e.kind {
                let l = self.locals.get(n)?;
                if l.param.is_some() && !l.owned && self.is_text(l.ty) {
                    let v = self.val(e, true);
                    let code = format!("std::mem::take({})", v.code);
                    return Some(Val { code, prec: ATOM, mode: Mode::Own, ..v });
                }
                return self.moved_local(n);
            }
            let v = self.val(e, true);
            if self.is_copy(v.ty) || !matches!(v.mode, Mode::Place) {
                return None;
            }
            let code = if v.null {
                format!("{}.take()", tight(&v.code, v.prec, ATOM))
            } else if self.is_container(v.ty) || self.is_text(v.ty) {
                format!("std::mem::take(&mut {})", tight(&v.code, v.prec, UNARY))
            } else {
                return None;
            };
            if v.null {
                self.took.push((e.clone(), code.clone()));
            }
            return Some(Val { code, prec: ATOM, mode: Mode::Own, ..v });
        }
        let ExprKind::Field { obj, class, name } = &e.kind else { return None };
        if self.is_exception(class)
            || !matches!(self.family(class).form, Form::Struct | Form::Flat)
            || self.pooled(class)
            || self.varied(class, name)
            || self.is_copy(self.f.of(e))
        {
            return None;
        }
        let from = match self.alias(obj) {
            Some(l) if l.mode == Mode::Own && self.parting.contains(&e.id) => self.local_val(&l),
            _ => self.moved_out(obj)?,
        };
        if from.boxed && self.pointer(class) == "Rc" || self.is_counted(from.ty) {
            return None;
        }
        let from = self.solid(from, false);
        let (ty, null) = self.repr_of_field(class, name);
        let boxed = self.field_boxed(class, name);
        let code = format!("{}.{}", tight(&from.code, from.prec, ATOM), self.field_name(class, name));
        Some(Val { code, prec: ATOM, mode: Mode::Own, ty, null, boxed })
    }

    /// The local's whole value, where the local owns it.
    fn moved_local(&mut self, n: &str) -> Option<Val> {
        let l = self.locals.get(n)?;
        if l.mode != Mode::Own || l.param.is_some() && !l.owned || self.is_copy(l.ty) {
            return None;
        }
        if self.narrow.get(n).is_some_and(|x| x.mode != Mode::Own) && !self.bind_by_move(n) {
            return None;
        }
        let l = self.narrow.get(n).unwrap_or(&self.locals[n]).clone();
        Some(Val { mode: Mode::Own, ..self.local_val(&l) })
    }

    /// Asks for the name that a test gives the local's value to hold the value itself. Says
    /// whether it can.
    pub fn bind_by_move(&mut self, n: &str) -> bool {
        let key = (self.method.clone(), format!("{n}?"));
        let owns = self.locals.get(n).is_some_and(|l| l.mode == Mode::Own && (l.param.is_none() || l.owned));
        if !owns || self.d.has(&Repair::Lend(key.0.clone(), key.1.clone())) {
            return false;
        }
        self.d.changed |= self.d.moved_names.insert(key);
        true
    }
}

/// Whether two expressions are the same place, as long as nothing they are made of changes.
pub fn same_spot(a: &Expr, b: &Expr) -> bool {
    let (a, b) = (crate::ends::there(a), crate::ends::there(b));
    if let (Some((x, first)), Some((y, front))) = (crate::ends::end_of(a), crate::ends::end_of(b)) {
        return first == front && same_spot(x, y);
    }
    match (&a.kind, &b.kind) {
        (ExprKind::Local(x), ExprKind::Local(y)) => x == y,
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Int(x), ExprKind::Int(y)) => x == y,
        (ExprKind::Field { obj: x, name: m, class: c }, ExprKind::Field { obj: y, name: n, class: d }) => {
            m == n && c == d && same_spot(x, y)
        }
        (ExprKind::Static { class: c, name: m }, ExprKind::Static { class: d, name: n }) => c == d && m == n,
        (ExprKind::Index { array: x, index: i }, ExprKind::Index { array: y, index: j }) => {
            same_spot(x, y) && same_spot(i, j)
        }
        (ExprKind::Str(x), ExprKind::Str(y)) => x == y,
        (ExprKind::Op(m, x), ExprKind::Op(n, y)) if (m == "list.get" || m == "map.known") && n == m => {
            same_spot(&x[0], &y[0]) && same_spot(&x[1], &y[1])
        }
        (ExprKind::Binary { op: o, l: x, r: i }, ExprKind::Binary { op: p, l: y, r: j }) => {
            o == p && same_spot(x, y) && same_spot(i, j)
        }
        _ => false,
    }
}

/// Whether finding the place runs nothing and cannot change it.
fn steady_path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) | ExprKind::This | ExprKind::Static { .. } | ExprKind::Int(_) => true,
        ExprKind::Field { obj, .. } => steady_path(obj),
        ExprKind::Index { array, index } => steady_path(array) && steady_path(index),
        ExprKind::Binary { op: BinOp::Add | BinOp::Sub | BinOp::Mul, l, r } => {
            steady_path(l) && steady_path(r)
        }
        _ => false,
    }
}

/// Whether `e` is a field or an element of something that `place` leads to.
pub fn goes_on_from(e: &Expr, place: &Expr) -> bool {
    match &e.kind {
        ExprKind::Field { obj: x, .. } | ExprKind::Index { array: x, .. } | ExprKind::Cast(x) => {
            same_spot(x, place) || goes_on_from(x, place)
        }
        _ => false,
    }
}

/// Whether the way to `place` leads over `target`, so that assigning the target moves the place.
fn reaches_through(place: &Expr, target: &Expr) -> bool {
    let mut found = false;
    walk_expr(place, &mut |x| found |= same_spot(x, target), &mut |_| {});
    // Another object's field of the same name can be the same one.
    if let ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } = &target.kind {
        walk_expr(
            place,
            &mut |x| found |= matches!(&x.kind, ExprKind::Field { class: c, name: n, .. } | ExprKind::Static { class: c, name: n } if c == class && n == name),
            &mut |_| {},
        );
    }
    found
}
