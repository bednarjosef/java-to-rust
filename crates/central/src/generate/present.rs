//! Tests for whether something is there, written together with what uses it once it is:
//! `x.is_none_or(|x| ..)`, and a name that a value gets only if there is one.

use super::body::{Known, Tail, Then};
use super::chains::{gives, leaves, marked, names, reaches};
use super::expr::{same_place, tight};
use super::*;

/// The place that the test finds missing, or there if `there`.
pub fn tested(e: &Expr, there: bool) -> Option<&Expr> {
    let ExprKind::Binary { op, l, r } = &e.kind else { return None };
    if *op != if there { BinOp::Ne } else { BinOp::Eq } {
        return None;
    }
    match (&l.kind, &r.kind) {
        (_, ExprKind::Null) => Some(l),
        (ExprKind::Null, _) => Some(r),
        _ => None,
    }
}

/// The name that a test alone gives to what it finds, and the `Option` it looks in.
pub fn found(test: &str) -> Option<(&str, String)> {
    let (name, place) = test.strip_prefix("let Some(")?.split_once(") = ")?;
    let plain = |c: char| c.is_alphanumeric() || "_.:&()[]".contains(c);
    (place.chars().all(plain) && !place.starts_with('&')).then(|| (name, place.to_string()))
}

pub fn reads(e: &Expr, place: &Expr) -> bool {
    let mut found = false;
    let part = super::body::is_part(place);
    let same = |x: &Expr| if part { moves::same_spot(x, place) } else { same_place(x, place) };
    walk_expr(e, &mut |x| found |= same(x), &mut |_| {});
    found
}

fn flatten<'a>(e: &'a Expr, all: bool, out: &mut Vec<&'a Expr>) {
    match &e.kind {
        ExprKind::Logic { and, l, r } if *and == all => {
            flatten(l, all, out);
            flatten(r, all, out);
        }
        _ => out.push(e),
    }
}

impl Gen<'_> {
    /// `x == null || f(x)` is `x.is_none_or(|x| f(x))`, `x != null && f(x)` is `x.is_some_and(..)`.
    pub fn with_there(&mut self, e: &Expr, ty: Ty) -> Option<Val> {
        let ExprKind::Logic { and, .. } = &e.kind else { return None };
        let mut tests = Vec::new();
        flatten(e, *and, &mut tests);
        let group = |i: usize| {
            let place = tested(tests[i], *and)?;
            let last = tests.iter().rposition(|t| reads(t, place)).filter(|last| *last > i)?;
            Some((place, last))
        };
        (0..tests.len()).find_map(group)?;
        let (level, sign) = if *and { (45, " && ") } else { (40, " || ") };
        let shown = self.there.len();
        let mut parts = Vec::new();
        let mut whole = ATOM;
        let mut named = false;
        let mut i = 0;
        while i < tests.len() {
            if let Some((place, last)) = group(i)
                && let Some(code) = self.when_there(place, &tests[i + 1..=last], *and)
            {
                named = true;
                parts.push(code);
                i = last + 1;
                continue;
            }
            let (code, prec) = self.prim(tests[i]);
            if code == "true" || code == "false" {
                self.there.truncate(shown);
                return None;
            }
            whole = prec;
            parts.push(tight(&code, prec, level + 1));
            self.shows_there(tests[i], *and);
            i += 1;
        }
        self.there.truncate(shown);
        if !named {
            return None;
        }
        let prec = if parts.len() == 1 { whole } else { level };
        Some(self.own_val(parts.join(sign), prec, ty))
    }

    fn when_there(&mut self, place: &Expr, then: &[&Expr], and: bool) -> Option<String> {
        let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
        let (pre, offered) = (self.pre.clone(), self.offered.clone());
        let (last, before) = then.split_last()?;
        let named = self.name_there(place, before, &Then::Expr(last));
        let code = named.as_deref().and_then(|code| {
            let (name, subject) = code.strip_prefix("let Some(")?.split_once(") = ")?;
            let (marks, subject) = marked(subject);
            let subject = match subject.strip_prefix('&') {
                Some(place) if !place.starts_with("mut ") => format!("{}.as_ref()", tight(place, ATOM, ATOM)),
                Some(_) => return None,
                // A method looks through a loan by itself.
                None => subject.strip_prefix('*').unwrap_or(subject).to_string(),
            };
            if name.contains(' ') || subject.ends_with("_mut()") {
                return None;
            }
            // The tests that are left are one test of their own.
            let mut whole = (*last).clone();
            for t in before.iter().rev() {
                let kind = ExprKind::Logic { and, l: Box::new((*t).clone()), r: Box::new(whole) };
                whole = Expr { id: last.id, ty: Type::Bool, line: last.line, kind };
            }
            let test = self.prim(&whole).0;
            let how = if and { "is_some_and" } else { "is_none_or" };
            (!leaves(&test) && self.pre == pre).then(|| format!("{marks}{subject}.{how}(|{name}| {test})"))
        });
        self.leave(known);
        self.pre = pre;
        if code.is_none() {
            self.offered = offered;
        }
        code
    }

    /// `T x = f(); if (x != null) { .. }` is `if let Some(x) = f() { .. }`, where nothing but what
    /// comes after the test reads `x`: the code, and how many of `rest` it takes in.
    pub fn named_at_once(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> Option<(String, usize)> {
        let StmtKind::Let { name, init: Some(init), .. } = &s.kind else { return None };
        let (next, after) = rest.split_first()?;
        // `T y; if (x != null) { y = x.a; } else { y = b; }`
        if let (StmtKind::Let { name: given, init: None, .. }, Some(value)) = (&next.kind, after.first())
            && self.begins(given, value)
            && !crate::still::mentions(&after[1..], name)
        {
            let kept = (self.locals.clone(), self.pre.clone(), self.errors.clone());
            let whole = self.begun(given, |g, tail| {
                let (code, _) = g.named_at_once(s, &after[..1], tail)?;
                Some(code)
            });
            if whole.is_none() {
                (self.locals, self.pre, self.errors) = kept;
            }
            return whole.map(|code| (code, 2));
        }
        let ty = self.f.locals[&(self.method.clone(), name.clone())];
        if self.assigned(name) || !self.f.null(ty) || matches!(init.kind, ExprKind::Null) {
            return None;
        }
        let is_it = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
        let count = |body: &[Stmt]| {
            let mut found = 0;
            walk(body, &mut |x| found += usize::from(is_it(x)), &mut |_| {});
            found
        };
        let inside = |tests: &[&Expr]| {
            let mut found = 0;
            for t in tests {
                walk_expr(t, &mut |x| found += usize::from(is_it(x)), &mut |_| {});
            }
            found
        };
        let split = |c| {
            let (mut both, mut either) = (Vec::new(), Vec::new());
            flatten(c, true, &mut both);
            flatten(c, false, &mut either);
            (both, either)
        };
        let begins = |tests: &[&Expr], there: bool| tested(tests[0], there).is_some_and(is_it);
        let value = match &next.kind {
            StmtKind::Return(Some(e)) | StmtKind::Let { init: Some(e), .. } => Some(e),
            StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
                if crate::infer::pure(target) =>
            {
                Some(&**value)
            }
            _ => None,
        };
        // How often the name is read once the value is known to be there, besides in the test.
        let used = match &next.kind {
            StmtKind::If { c, t, e } => {
                let (both, either) = split(c);
                if begins(&both, true) {
                    inside(&both[1..]) + count(t)
                } else if begins(&either, false) && either.len() == 1 && !e.is_empty() {
                    count(e)
                } else if begins(&either, false) && e.is_empty() && super::body::diverges(t) {
                    inside(&either[1..]) + count(after)
                } else if begins(&either, false) {
                    inside(&either[1..])
                } else {
                    return None;
                }
            }
            _ => match &value?.kind {
                ExprKind::Cond { c, t, .. } => {
                    let (both, _) = split(c);
                    if !begins(&both, true) {
                        return None;
                    }
                    inside(&both[1..]) + inside(&[t])
                }
                ExprKind::Logic { and, .. } => {
                    let (both, either) = split(value?);
                    let tests = if *and { both } else { either };
                    if !begins(&tests, *and) {
                        return None;
                    }
                    inside(&tests[1..])
                }
                _ => return None,
            },
        };
        if used == 0 || used + 1 != count(rest) {
            return None;
        }
        // A constructor can use it for a field, which is not among these statements.
        let all = self.p.methods.get(&self.method).and_then(|m| m.body.as_deref()).unwrap_or_default();
        if count(all) > used + 1 {
            return None;
        }
        let kept = (self.locals.clone(), self.pre.clone(), self.errors.clone());
        let write = [name.clone(), format!("{name}?")]
            .into_iter()
            .any(|n| self.d.exclusive_locals.contains(&(self.method.clone(), n)));
        let v = if self.is_size_type(ty) {
            let code = self.size_or_none(init).0;
            Val { null: !code.starts_with("Some("), ..self.own_val(code, ATOM, ty) }
        } else {
            self.val(init, write)
        };
        let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
        if v.null && !(v.mode == Mode::Mut && !write) && !marked(&v.code).1.starts_with(['{', '*']) {
            // What is only lent stays that: who wants it for good copies it.
            let mode = if v.mode == Mode::Ref { Mode::Ref } else { Mode::Own };
            let l = Local { null: true, boxed: v.boxed, declared: true, ..Local::new("", mode, ty) };
            self.declare(name, l);
            self.offered = Some((name.clone(), v));
            let (code, more) = self.stmt(next, after, if after.is_empty() { tail } else { &Tail::None });
            // What comes after the test needs the name: only `let Some(x) = .. else` gives it that.
            let leaves = matches!(&next.kind, StmtKind::If { t, e, .. }
                if e.is_empty() && super::body::diverges(t));
            let lost = leaves && count(after) > 0 && !marked(code.trim_start()).1.starts_with("let Some(");
            if self.offered.take().is_none() && !lost {
                return Some((code, 1 + more));
            }
            self.leave(known);
        }
        (self.locals, self.pre, self.errors) = kept;
        None
    }

    /// `if (x == null || f(x)) { return; }` is `let Some(x) = x.filter(|x| !f(x)) else { return };`
    /// where the code after it uses `x`. `!(x instanceof T)` is such a test of its own.
    pub fn there_or_leaves(&mut self, c: &Expr, t: &[Stmt], rest: &[Stmt]) -> Option<String> {
        let mut tests = Vec::new();
        flatten(c, false, &mut tests);
        let (place, first) = match (tested(tests[0], false), &tests[0].kind) {
            (Some(place), _) => (place, 1),
            (None, ExprKind::Unary { op: UnOp::Not, e }) => match &e.kind {
                ExprKind::Is { e, .. } => (&**e, 0),
                _ => return None,
            },
            _ => return None,
        };
        let ExprKind::Local(n) = &place.kind else { return None };
        let l = self.locals.get(n).filter(|l| l.null)?.clone();
        let mut used = false;
        let mut look = |x: &Expr| {
            used |= matches!(&x.kind, ExprKind::Local(m) if m == n) && self.f.narrowed.contains(&x.id);
        };
        walk(rest, &mut look, &mut |_| {});
        if tests.len() <= first
            || !used
            || !names(tests[first], n)
            || self.narrow.contains_key(n)
            || crate::specialize::assigns(rest, n)
        {
            return None;
        }
        let known = Known { narrow: self.narrow.clone(), aliases: self.aliases.clone() };
        let pre = self.pre.clone();
        let offered = self.offered.clone();
        let copy = self.is_copy(l.ty);
        let key = format!("{n}?");
        let (subject, mode) = self.lent_option(place, &key);
        let (marks, bare) = marked(&subject);
        let bare = match bare.strip_prefix('&') {
            Some(place) if !place.starts_with("mut ") => format!("{place}.as_ref()"),
            Some(place) => format!("{}.as_mut()", place.trim_start_matches("mut ")),
            None => bare.to_string(),
        };
        // It looks at the value through one more loan, which only a copy or a comparison notices.
        let seen = Local { mode: if copy { Mode::Own } else { Mode::Ref }, null: false, ..l.clone() };
        self.narrow.insert(n.clone(), seen);
        let tests: Vec<String> = tests[first..]
            .iter()
            .map(|t| {
                let (code, prec) = self.negated(t);
                tight(&code, prec, 46)
            })
            // It can be of one kind only.
            .filter(|test| test != "true")
            .collect();
        let alone = tests.is_empty();
        let mut tests = tests.join(" && ");
        if !copy {
            // What looks for a key takes a loan of any type, and this one is of a loan.
            for method in ["contains", "contains_key", "get", "remove", "shift_remove"] {
                let by = |mark: &str| format!(".{method}({mark}{})", l.rust);
                tests = tests.replace(&by(""), &by("*"));
            }
        }
        self.leave(known);
        let asks = alone || copy || reaches(&tests, &l.rust) || gives(&tests, &l.rust);
        if leaves(&tests) || self.pre != pre || !asks {
            self.pre = pre;
            self.offered = offered;
            return None;
        }
        let other = self.block(t, &Tail::None);
        let boxed = mode == Mode::Own && l.boxed;
        self.narrow.insert(n.clone(), Local { mode, null: false, boxed, ..l.clone() });
        let word = if mode == Mode::Own { self.mut_word(&key) } else { "" };
        let mark = if copy && !reaches(&tests, &l.rust) { "&" } else { "" };
        let filter = if alone { String::new() } else { format!(".filter(|{mark}{}| {tests})", l.rust) };
        Some(format!("let Some({word}{}) = {marks}{bare}{filter} else {{\n{other}}};", l.rust))
    }

    /// `if (x == null || y == null) { return; }` is `let (Some(x), Some(y)) = (x, y) else { return };`
    /// where the code after it uses both; other tests of the same `if` get one of their own.
    pub fn all_there_or_leaves(&mut self, c: &Expr, t: &[Stmt], rest: &[Stmt]) -> Option<String> {
        let mut tests = Vec::new();
        flatten(c, false, &mut tests);
        let (mut there, mut others): (Vec<(&str, &Expr)>, Vec<&Expr>) = (Vec::new(), Vec::new());
        for test in &tests {
            let place = tested(test, false).filter(|_| others.iter().all(|o| crate::infer::pure(o)));
            match place.map(|p| (p, &p.kind)) {
                Some((place, ExprKind::Local(n))) if self.has_to_be_there(n, &tests, rest) => {
                    if !there.iter().any(|(m, _)| m == n) {
                        there.push((n, place));
                    }
                }
                _ => others.push(test),
            }
        }
        if there.is_empty() || there.len() + others.len() < 2 || !others.is_empty() && t.len() > 1 {
            return None;
        }
        let whole = others.into_iter().cloned().reduce(|l, r| {
            let kind = ExprKind::Logic { and: false, l: Box::new(l), r: Box::new(r) };
            Expr { id: c.id, ty: Type::Bool, line: c.line, kind }
        });
        let movable = |g: &mut Self, n: &str| {
            let l = &g.locals[n];
            l.mode != Mode::Own || g.is_copy(l.ty) || g.bind_by_move(n)
        };
        if !there.iter().all(|(n, _)| movable(self, n)) {
            return None;
        }
        let other = self.block(t, &Tail::None);
        let (mut names, mut places) = (Vec::new(), Vec::new());
        for (n, place) in there {
            let l = self.locals[n].clone();
            let key = format!("{n}?");
            let (subject, mode) = self.lent_option(place, &key);
            let boxed = mode == Mode::Own && l.boxed;
            let word = if mode == Mode::Own { self.mut_word(&key) } else { "" };
            names.push(format!("Some({word}{})", l.rust));
            places.push(subject);
            self.narrow.insert(n.to_string(), Local { mode, null: false, boxed, ..l });
        }
        let (names, places) = if names.len() == 1 {
            (names.remove(0), places.remove(0))
        } else {
            (format!("({})", names.join(", ")), format!("({})", places.join(", ")))
        };
        let first = format!("let {names} = {places} else {{\n{other}}};");
        let Some(whole) = whole else { return Some(first) };
        let test = self.prim(&whole).0;
        let again = self.block(t, &Tail::None);
        Some(format!("{first}\nif {test} {{\n{again}}}"))
    }

    /// Whether the local can be missing, and the code after the tests needs it.
    fn has_to_be_there(&self, n: &str, tests: &[&Expr], rest: &[Stmt]) -> bool {
        if self.narrow.contains_key(n)
            || !self.locals.get(n).is_some_and(|l| l.null)
            || crate::specialize::assigns(rest, n)
        {
            return false;
        }
        let mut used = false;
        let mut look = |x: &Expr| {
            used |= matches!(&x.kind, ExprKind::Local(m) if m == n) && self.f.narrowed.contains(&x.id);
        };
        tests.iter().for_each(|t| walk_expr(t, &mut look, &mut |_| {}));
        walk(rest, &mut look, &mut |_| {});
        used
    }
}
