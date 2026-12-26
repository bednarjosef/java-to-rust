//! Loops that only work out one value are written as that value: a sum, a count, whether there is
//! one, the first, the least, or a list of them all, as a chain of steps over what the loop walks.
//! Where rustc refuses the chain, because its closures borrow what a loop would not, the loop stays.

use super::body::{Ret, Tail};
use super::expr::{level, mentions, tight};
use super::ops::replace_word;
use super::*;
use crate::positions::{Numbers, counted, letters};

/// Binds as `&&` does.
const BOTH: u8 = 40;

/// What the loop that is written next is for.
#[derive(Clone)]
pub struct Goal {
    /// The local that it gives its value, and what the local starts with.
    local: Option<(String, Expr)>,
    /// What the function gives if the loop runs to its end.
    otherwise: Option<Expr>,
    /// Whether the local starts with the first of what the loop walks, and the loop goes on from
    /// the second.
    first: Option<bool>,
}

/// The value that a loop works out.
pub struct Worth {
    code: String,
    prec: u8,
    /// How it is written where its type is said before it, and the type.
    said: Option<(String, String)>,
    mode: Mode,
    null: bool,
}

/// What a loop gives its body in each round.
pub struct Round<'a> {
    pub pattern: &'a str,
    pub items: &'a str,
    pub mode: Mode,
    pub copy: bool,
}

/// What happens to an element before it counts.
#[derive(Clone, Copy)]
enum Step<'a> {
    /// It goes on only if the test gives this.
    Test(&'a Expr, bool),
    Name(&'a str, &'a Expr),
}

/// What becomes of the elements that go on.
#[derive(Clone, Copy)]
enum End<'a> {
    Sum(BinOp, &'a Expr),
    Count(BinOp),
    /// Whether there is one; it is `false` if that is what the program calls it.
    Any(bool),
    First(&'a Expr),
    Extreme {
        most: bool,
        /// Of several that are equal, the last one is taken.
        last: bool,
        /// What is compared, if not the elements themselves.
        key: Option<&'a Expr>,
        value: &'a Expr,
    },
    Collect(&'a Expr),
    /// The same, of characters or texts into one text.
    Text(&'a Expr),
    /// The same, of lists that a loop of their own fills: the `let` of one, and that loop.
    Rows(&'a [Stmt]),
    /// Whether there is one in a loop of its own, for each of these.
    Within(&'a Stmt, bool),
}

pub fn is_local(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Local(n) if n == name)
}

pub fn names(e: &Expr, name: &str) -> bool {
    let mut found = false;
    walk_expr(e, &mut |x| found |= is_local(x, name), &mut |_| {});
    found
}

/// The parts of a test that all have to hold.
fn split<'a>(test: &'a Expr, holds: bool, steps: &mut Vec<Step<'a>>) {
    match &test.kind {
        ExprKind::Unary { op: UnOp::Not, e } => split(e, !holds, steps),
        ExprKind::Logic { and, l, r } if *and == holds => {
            split(l, holds, steps);
            split(r, holds, steps);
        }
        _ => steps.push(Step::Test(test, holds)),
    }
}

/// Whether `b` is `a` with `best` for `value`.
fn alike(a: &Expr, b: &Expr, best: &str, value: &Expr) -> bool {
    if is_local(b, best) {
        return super::moves::same_spot(a, value);
    }
    let all =
        |x: &[Expr], y: &[Expr]| x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(x, y, best, value));
    match (&a.kind, &b.kind) {
        (ExprKind::Local(x), ExprKind::Local(y)) => x == y,
        (ExprKind::This, ExprKind::This) => true,
        (ExprKind::Int(x), ExprKind::Int(y)) => x == y,
        (ExprKind::Str(x), ExprKind::Str(y)) => x == y,
        (ExprKind::Static { class: c, name: m }, ExprKind::Static { class: d, name: n }) => c == d && m == n,
        (ExprKind::Field { obj: x, class: c, name: m }, ExprKind::Field { obj: y, class: d, name: n }) => {
            c == d && m == n && alike(x, y, best, value)
        }
        (ExprKind::Cast(x), ExprKind::Cast(y)) => a.ty == b.ty && alike(x, y, best, value),
        (ExprKind::Unary { op: o, e: x }, ExprKind::Unary { op: p, e: y }) => {
            o == p && alike(x, y, best, value)
        }
        (ExprKind::Binary { op: o, l: x, r: i }, ExprKind::Binary { op: p, l: y, r: j }) => {
            o == p && alike(x, y, best, value) && alike(i, j, best, value)
        }
        (ExprKind::Index { array: x, index: i }, ExprKind::Index { array: y, index: j }) => {
            alike(x, y, best, value) && alike(i, j, best, value)
        }
        (ExprKind::Op(o, x), ExprKind::Op(p, y)) => o == p && all(x, y),
        (
            ExprKind::Call { class: c, method: m, recv: r, args: x, .. },
            ExprKind::Call { class: d, method: n, recv: s, args: y, .. },
        ) => {
            let recv = match (r, s) {
                (Some(r), Some(s)) => alike(r, s, best, value),
                (None, None) => true,
                _ => false,
            };
            c == d && m == n && recv && all(x, y)
        }
        _ => false,
    }
}

/// `value op best`, whichever way round the test has them.
fn compared<'a>(test: &'a Expr, best: &str) -> Option<(BinOp, &'a Expr, &'a Expr)> {
    let ExprKind::Binary { op, l, r } = &test.kind else { return None };
    let turned = op.turned().filter(|_| !matches!(op, BinOp::Eq | BinOp::Ne))?;
    match (names(l, best), names(r, best)) {
        (false, true) => Some((*op, l, r)),
        (true, false) => Some((turned, r, l)),
        _ => None,
    }
}

fn parse<'a>(goal: &Goal, body: &'a [Stmt]) -> Option<(Vec<Step<'a>>, End<'a>)> {
    let mut steps = Vec::new();
    let mut rest = body;
    let mut rows = None;
    loop {
        rest = match rest {
            [
                Stmt { kind: StmtKind::Let { name: row, init: Some(new), .. }, .. },
                _,
                Stmt { kind: StmtKind::Expr(Expr { kind: ExprKind::Op(push, args), .. }), .. },
            ] if matches!(push.as_str(), "list.push" | "array.push")
                && is_local(&args[1], row)
                && (crate::infer::fresh_empty(new) || sized(new).is_some())
                && looped(&rest[1]).is_some() =>
            {
                rows = Some(&rest[..2]);
                &rest[2..]
            }
            [Stmt { kind: StmtKind::Let { name, init: Some(init), .. }, .. }, more @ ..]
                if !more.is_empty() =>
            {
                steps.push(Step::Name(name, init));
                more
            }
            [Stmt { kind: StmtKind::If { c, t, e }, .. }, more @ ..]
                if e.is_empty()
                    && !more.is_empty()
                    && matches!(t[..], [Stmt { kind: StmtKind::Continue(None), .. }]) =>
            {
                split(c, false, &mut steps);
                more
            }
            [Stmt { kind: StmtKind::If { c, t, e }, .. }] if e.is_empty() => {
                split(c, true, &mut steps);
                t
            }
            [s @ Stmt { kind: StmtKind::Block(inner), .. }] if looped(s).is_none() => inner,
            _ => break,
        }
    }
    let within = || {
        let ([inner], Some(ExprKind::Bool(not)), None) =
            (rest, goal.otherwise.as_ref().map(|e| &e.kind), &goal.local)
        else {
            return None;
        };
        let (_, end) = parse(goal, looped(inner)?.0)?;
        let any = matches!(end, End::Any(found) | End::Within(_, found) if found != *not);
        any.then_some(End::Within(inner, !not))
    };
    let mut end = match within() {
        Some(end) => end,
        None => ending(goal, rest, &mut steps)?,
    };
    if let Some(rows) = rows {
        let End::Collect(_) = end else { return None };
        end = End::Rows(rows);
    }
    // The names that the steps give have to be read only by those after them.
    let mut calm = true;
    let mut look = |e: &Expr| {
        walk_expr(
            e,
            &mut |x| match &x.kind {
                ExprKind::Assign { .. } | ExprKind::Update { .. } | ExprKind::Match { .. } => calm = false,
                ExprKind::Local(n) => calm &= goal.local.as_ref().is_none_or(|(l, _)| l != n),
                _ => {}
            },
            &mut |_| {},
        )
    };
    for s in &steps {
        match s {
            Step::Test(e, _) | Step::Name(_, e) => look(e),
        }
    }
    match end {
        End::Sum(_, e) | End::First(e) | End::Collect(e) | End::Text(e) | End::Extreme { value: e, .. } => {
            look(e)
        }
        End::Rows(two) => {
            let list = goal.local.as_ref().map_or("", |(l, _)| l);
            calm &= !super::body::uses(two, list);
        }
        End::Count(_) | End::Any(_) | End::Within(..) => {}
    }
    calm.then_some((steps, end))
}

/// How many names a closure has at most.
const NAMES: usize = 3;

/// Whether what the loop looks for is some names and then tests that use them, which one closure can
/// have. `found`: they are for what is there, not for what is missing.
fn names_first(steps: &[Step], found: bool) -> bool {
    let rest = steps.iter().skip_while(|s| matches!(s, Step::Test(..)));
    let names = rest.clone().take_while(|s| matches!(s, Step::Name(..))).count();
    let tests: Vec<&Step> = rest.skip(names).collect();
    let plain = tests.iter().all(|s| matches!(s, Step::Test(..)));
    (1..=NAMES).contains(&names) && plain && (tests.len() == 1 || found && !tests.is_empty())
}

fn ending<'a>(goal: &Goal, body: &'a [Stmt], steps: &mut Vec<Step<'a>>) -> Option<End<'a>> {
    let (act, ends) = match body {
        [act] => (act, false),
        [act, Stmt { kind: StmtKind::Break(None), .. }] => (act, true),
        _ => return None,
    };
    let e = match &act.kind {
        StmtKind::Return(Some(e)) => {
            let otherwise = goal.otherwise.as_ref()?;
            return Some(match (&e.kind, &otherwise.kind) {
                (ExprKind::Bool(found), ExprKind::Bool(not)) if found != not => End::Any(*found),
                _ => End::First(e),
            });
        }
        StmtKind::Expr(e) => e,
        _ => return None,
    };
    let (local, start) = goal.local.as_ref()?;
    let all_pure = |steps: &[Step]| {
        steps.iter().all(|s| match s {
            Step::Test(e, _) | Step::Name(_, e) => crate::infer::pure(e),
        })
    };
    let adds = |op: BinOp, value: &'a Expr| match value.kind {
        ExprKind::Int(1) if op != BinOp::Mul => End::Count(op),
        _ => End::Sum(op, value),
    };
    match &e.kind {
        ExprKind::Update { target, op, value, at, .. } if is_local(target, local) && !ends => match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul
                if target.ty == *at && matches!(at, Type::I32 | Type::I64) =>
            {
                Some(adds(*op, value))
            }
            BinOp::Or | BinOp::And if *at == Type::Bool => {
                let found = *op == BinOp::Or;
                let begins = matches!(start.kind, ExprKind::Bool(b) if b != found);
                steps.push(Step::Test(value, found));
                (begins && all_pure(steps)).then_some(End::Any(found))
            }
            _ => None,
        },
        ExprKind::Assign { target, value } if is_local(target, local) => {
            if let ExprKind::Bool(found) = value.kind {
                let begins = matches!(start.kind, ExprKind::Bool(b) if b != found);
                return (begins && (ends || all_pure(steps))).then_some(End::Any(found));
            }
            if ends {
                return Some(End::First(value));
            }
            if let ExprKind::Binary { op: op @ (BinOp::Add | BinOp::Mul), l, r } = &value.kind
                && is_local(l, local)
                && matches!(value.ty, Type::I32 | Type::I64)
            {
                return Some(adds(*op, r));
            }
            if let ExprKind::Op(name, args) = &value.kind
                && (name == "math.max" || name == "math.min")
            {
                let other = match &args[..] {
                    [a, b] if is_local(a, local) => b,
                    [a, b] if is_local(b, local) => a,
                    _ => return None,
                };
                return Some(End::Extreme { most: name == "math.max", last: false, key: None, value: other });
            }
            let Some(Step::Test(test, true)) = steps.pop() else { return None };
            let empty = matches!(start.kind, ExprKind::Null);
            let test = match &test.kind {
                ExprKind::Logic { and: false, l, r } if empty => {
                    let ExprKind::Binary { op: BinOp::Eq, l: a, r: b } = &l.kind else { return None };
                    let missing = is_local(a, local) && matches!(b.kind, ExprKind::Null)
                        || is_local(b, local) && matches!(a.kind, ExprKind::Null);
                    if !missing {
                        return None;
                    }
                    r
                }
                _ if !empty => test,
                _ => return None,
            };
            let (op, new, old) = compared(test, local)?;
            if !alike(new, old, local, value) {
                return None;
            }
            Some(End::Extreme {
                most: matches!(op, BinOp::Gt | BinOp::Ge),
                last: matches!(op, BinOp::Le | BinOp::Ge),
                key: (!is_local(old, local)).then_some(new),
                value,
            })
        }
        ExprKind::Op(name, args)
            if matches!(name.as_str(), "list.push" | "array.push" | "set.add")
                && is_local(&args[0], local)
                && !ends
                && (crate::infer::fresh_empty(start) || sized(start).is_some()) =>
        {
            Some(End::Collect(&args[1]))
        }
        ExprKind::Op(name, args)
            if name == "sb.push"
                && args.len() == 2
                && is_local(&args[0], local)
                && !ends
                && matches!(&start.kind, ExprKind::Op(new, _) if new == "sb.new")
                && matches!(args[1].ty, Type::Char | Type::Str | Type::Builder)
                && !matches!(args[1].kind, ExprKind::Concat(_)) =>
        {
            Some(End::Text(&args[1]))
        }
        _ => None,
    }
}

/// The size of a new container that has nothing in it yet, but room.
fn sized(e: &Expr) -> Option<&Expr> {
    let ExprKind::Op(name, args) = &e.kind else { return None };
    let sized = matches!(name.as_str(), "list.sized" | "array.empty") && crate::infer::pure(&args[0]);
    sized.then(|| &args[0])
}

/// A list that a loop walks, and where it starts in it.
type Walked<'a> = (&'a Expr, i64);

/// The body of a loop that can be a chain, and what it walks if that is a list or an array: the
/// list, and where the loop starts in it.
fn looped(s: &Stmt) -> Option<(&[Stmt], Option<Walked<'_>>)> {
    match &s.kind {
        StmtKind::Each { over, body, .. } => Some((body, Some((over, 0)))),
        StmtKind::Block(inner) => {
            if let Some(l) = letters(inner) {
                return Some((l.body, None));
            }
            let c = counted(inner)?;
            let over = match (&c.start.kind, &c.bound.kind) {
                (ExprKind::Int(from), ExprKind::Op(length, args))
                    if c.up
                        && c.by == 1
                        && c.test == BinOp::Lt
                        && matches!(&length[..], "len" | "array.len") =>
                {
                    Some((&args[0], *from))
                }
                _ => None,
            };
            Some((c.body, over))
        }
        _ => None,
    }
}

/// Whether `start` is the first element of the list `over`.
fn begins(start: &Expr, over: &Expr) -> bool {
    match &start.kind {
        ExprKind::Index { array, index } => {
            super::moves::same_spot(array, over) && matches!(index.kind, ExprKind::Int(0))
        }
        ExprKind::Op(name, args) if name == "list.get" => {
            super::moves::same_spot(&args[0], over) && matches!(args[1].kind, ExprKind::Int(0))
        }
        ExprKind::Op(name, args) if name == "list.first" => super::moves::same_spot(&args[0], over),
        _ => false,
    }
}

/// The names in a pattern.
fn bound(pattern: &str) -> impl Iterator<Item = &str> {
    pattern.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty() && *w != "_")
}

/// The pattern without the names that the code does not use.
fn fit(pattern: &str, code: &str) -> String {
    let mut out = pattern.to_string();
    let unused: Vec<&str> = bound(pattern).filter(|w| !mentions(code, w) && !inlined(code, w)).collect();
    for w in unused {
        out = replace_word(&out, w, "_").replace("&_", "_");
    }
    if bound(&out).next().is_none() { "_".into() } else { out }
}

/// Whether a text in the code names the word between braces.
fn inlined(code: &str, word: &str) -> bool {
    code.contains(&format!("{{{word}}}")) || code.contains(&format!("{{{word}:"))
}

/// Whether the code reads the name only to reach a field or a method of it.
pub fn reaches(code: &str, word: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).all(|(i, _)| {
        let before = code[..i].chars().next_back();
        let after = &code[i + word.len()..];
        if before.is_some_and(is_name) || after.starts_with(is_name) {
            return true;
        }
        after.starts_with('.') && !before.is_some_and(|c| c == '*' || c == '&')
    })
}

/// Whether the code reads the name only like that, or to give it to a function: a loan of a loan
/// is as good for that.
pub fn gives(code: &str, word: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).all(|(i, _)| {
        let (before, after) = (&code[..i], &code[i + word.len()..]);
        if before.ends_with(is_name) || after.starts_with(is_name) {
            return true;
        }
        if after.starts_with('.') {
            return !before.ends_with(['*', '&']);
        }
        let before = before.strip_suffix("(*").map_or(before, |b| &before[..=b.len()]);
        if !after.starts_with([')', ',']) || !before.ends_with(['(', ' ']) {
            return false;
        }
        let mut depth = 0;
        let open = before.char_indices().rev().find(|(_, c)| {
            depth += match c {
                ')' | ']' | '}' => 1,
                '(' | '[' | '{' => -1,
                _ => 0,
            };
            depth < 0
        });
        let Some((open, '(')) = open else { return false };
        let function = before[..open].rsplit(|c: char| !is_name(c)).next().unwrap_or_default();
        function.starts_with(|c: char| c.is_lowercase()) && !before[..open].ends_with('!')
    })
}

/// Whether the code leaves the function, or a loop, on its way.
pub fn leaves(code: &str) -> bool {
    let mut quoted = false;
    let mut bare = String::with_capacity(code.len());
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            _ if !quoted => bare.push(c),
            _ => {}
        }
    }
    bare.contains('?') || ["return", "break", "continue", "attempt"].iter().any(|w| mentions(&bare, w))
}

/// The marks that the code starts with, and the rest.
pub fn marked(code: &str) -> (&str, &str) {
    let mut end = 0;
    while code[end..].starts_with("/*~") {
        end += code[end..].find("~*/").map_or(code.len() - end, |i| i + 3);
    }
    code.split_at(end)
}

/// What a loop walks, as an iterator.
fn iterator(items: &str, mode: Mode) -> String {
    let (marks, items) = marked(items);
    let simple = |s: &str| s.chars().all(|c| c.is_alphanumeric() || "_.".contains(c)) && !s.contains("..");
    let lent = |how: &str| {
        let list = items.strip_prefix(how)?;
        Some(list.strip_prefix('*').unwrap_or(list)).filter(|l| simple(l))
    };
    let code = if let Some(list) = lent("&mut ") {
        format!("{list}.iter_mut()")
    } else if let Some(list) = lent("&") {
        format!("{list}.iter()")
    } else if simple(items) && !items.is_empty() {
        match mode {
            Mode::Own => format!("{items}.into_iter()"),
            Mode::Mut => format!("{items}.iter_mut()"),
            _ => format!("{items}.iter()"),
        }
    } else if walks(items) {
        items.to_string()
    } else if items.starts_with(['&', '*']) || span(items) {
        format!("({items}).into_iter()")
            .replace(").into_iter()", if span(items) { ")" } else { ").into_iter()" })
    } else {
        format!("{items}.into_iter()")
    };
    marks.to_string() + &code
}

/// Whether the code is a range that is not in parentheses.
pub fn span(code: &str) -> bool {
    let mut depth = 0;
    code.char_indices().any(|(i, c)| {
        depth += i32::from("([{".contains(c)) - i32::from(")]}".contains(c));
        depth == 0 && c == '.' && code[i..].starts_with("..")
    })
}

/// Whether the last call in the code gives an iterator.
fn walks(code: &str) -> bool {
    let Some(inside) = code.strip_suffix(')') else { return false };
    let mut depth = 0;
    let Some((open, _)) = inside.char_indices().rev().find(|(_, c)| {
        depth += i32::from(")]}".contains(*c)) - i32::from("([{".contains(*c));
        depth < 0
    }) else {
        return false;
    };
    let head = &inside[..open];
    let name = head.rsplit('.').next().unwrap_or("");
    let steps = [
        "iter",
        "iter_mut",
        "into_iter",
        "chars",
        "bytes",
        "rev",
        "enumerate",
        "skip",
        "take",
        "keys",
        "values",
        "values_mut",
        "lines",
        "split_whitespace",
        "split",
        "zip",
        "step_by",
        "char_indices",
        "drain",
        "windows",
        "map",
        "filter",
        "copied",
        "cloned",
        "chain",
    ];
    head.len() > name.len() && steps.contains(&name)
}

/// Takes the statement out of a loop that leaves the function for one of the elements, where there is
/// nothing else in the loop but tests, and puts one there that gives `true`.
fn left_out(s: &mut Stmt, names: &mut Vec<String>) -> Option<Stmt> {
    let body = match &mut s.kind {
        StmtKind::Each { name, body, .. } => {
            names.push(name.clone());
            body
        }
        StmtKind::Block(body) => {
            let [
                Stmt { kind: StmtKind::Let { name, .. }, .. },
                Stmt { kind: StmtKind::Loop { body, .. }, .. },
            ] = &mut body[..]
            else {
                return None;
            };
            names.push(name.clone());
            body
        }
        StmtKind::If { t, e, .. } if e.is_empty() => t,
        StmtKind::Return(_) | StmtKind::Throw(_) => {
            let found = Expr { id: 0, ty: Type::Bool, line: s.line, kind: ExprKind::Bool(true) };
            let kind = std::mem::replace(&mut s.kind, StmtKind::Return(Some(found)));
            return Some(Stmt { line: s.line, kind });
        }
        _ => return None,
    };
    match &mut body[..] {
        [one] => left_out(one, names),
        _ => None,
    }
}

impl Gen<'_> {
    /// `if numbers.iter().any(|&n| n < 0) { return false; }`, for a loop that does nothing but look
    /// whether it has to leave.
    pub fn leaves_if(&mut self, s: &Stmt) -> Option<String> {
        looped(s)?;
        let (mut asks, mut names) = (s.clone(), Vec::new());
        let leave = left_out(&mut asks, &mut names)?;
        if names.iter().any(|n| super::body::uses(std::slice::from_ref(&leave), n)) {
            return None;
        }
        let none = Expr { id: 0, ty: Type::Bool, line: s.line, kind: ExprKind::Bool(false) };
        let next = [Stmt { line: s.line, kind: StmtKind::Return(Some(none)) }];
        let (code, _) = self.chain(&asks, &next, &Tail::None)?;
        let code = code.strip_prefix("return ")?.strip_suffix(';')?;
        let code = match code.strip_prefix("Ok(") {
            Some(code) => code.strip_suffix(')').filter(|c| !c.starts_with("Some("))?,
            None => code,
        };
        let (leave, _) = self.stmt(&leave, &[], &Tail::None);
        Some(format!("if {code} {{\n{leave}\n}}"))
    }

    /// Writes the loop at `s`, or the one after the `let` there, as the value that it works out:
    /// the code, and how many of `rest` it takes in.
    pub fn chain(&mut self, s: &Stmt, rest: &[Stmt], tail: &Tail) -> Option<(String, usize)> {
        let (local, at) = match &s.kind {
            StmtKind::Let { name, init: Some(init), .. } => (Some((name.clone(), init.clone())), 1),
            _ => (None, 0),
        };
        let stmt = |i: usize| if i == 0 { Some(s) } else { rest.get(i - 1) };
        let whole = stmt(at)?;
        let (body, over) = looped(whole)?;
        let next = stmt(at + 1).and_then(|s| match &s.kind {
            StmtKind::Return(Some(e)) => Some(e),
            _ => None,
        });
        let first = match (&local, over) {
            (Some((_, start)), Some((over, from @ (0 | 1)))) => begins(start, over).then_some(from == 1),
            _ => None,
        };
        let otherwise = if local.is_none() { Some(next?.clone()) } else { None };
        let goal = Goal { local, otherwise, first };
        let (steps, end) = parse(&goal, body)?;
        if let Some((n, _)) = &goal.local
            && !matches!(end, End::Collect(_) | End::Text(_) | End::Rows(_))
            && !self.reads.contains(n)
        {
            return None;
        }
        // There is no room for a negative number of elements, which nothing would say then.
        let room = goal.local.as_ref().and_then(|(_, start)| sized(start));
        if room.is_some_and(|n| !self.natural(n)) {
            return None;
        }
        let id = match (steps.first(), end) {
            (Some(Step::Test(e, _) | Step::Name(_, e)), _) => e.id,
            (
                _,
                End::Sum(_, e)
                | End::First(e)
                | End::Collect(e)
                | End::Text(e)
                | End::Extreme { value: e, .. },
            ) => e.id,
            (_, End::Rows(two)) => match &two[0].kind {
                StmtKind::Let { init: Some(new), .. } => new.id,
                _ => return None,
            },
            (_, End::Within(inner, _)) => match &inner.kind {
                StmtKind::Each { over, .. } => over.id,
                StmtKind::Block(inner) => counted(inner)?.bound.id,
                _ => return None,
            },
            (_, End::Count(_) | End::Any(_)) => return None,
        };
        let plain = Repair::Loop(id);
        if self.d.has(&plain) {
            return None;
        }
        let used = if next.is_some() { at + 1 } else { at };
        let taken = [Some(s)].into_iter().chain((1..=used).map(stmt)).flatten();
        let taken: Vec<&Stmt> = taken.collect();
        let aliases = std::mem::take(&mut self.aliases);
        let steady = |(p, _): &&(Expr, Local)| !taken.iter().any(|s| self.moves_on(p, s));
        self.aliases = aliases.iter().filter(steady).cloned().collect();
        let kept = (self.locals.clone(), self.narrow.clone(), self.pre.clone(), self.errors.clone());
        self.goal = Some(goal.clone());
        self.asking = true;
        self.stmt(whole, &[], &Tail::None);
        self.asking = false;
        self.goal = None;
        let found = self.worth.take();
        (self.locals, self.narrow, self.pre) = (kept.0, kept.1, kept.2);
        let Some(worth) = found else {
            self.aliases = aliases;
            self.errors = kept.3;
            return None;
        };
        let mark = self.mark(plain);
        let last = rest.len() == used && matches!(tail, Tail::Return);
        let Some((name, _)) = &goal.local else {
            return Some((self.leave_with(&format!("{mark}{}{mark}", worth.code), last), used));
        };
        let ty = self.f.locals[&(self.method.clone(), name.clone())];
        let size = self.is_position(name);
        let l = Local { null: worth.null, size, declared: true, ..Local::new("", worth.mode, ty) };
        let inside = usize::from(!matches!(end, End::Collect(_) | End::Text(_) | End::Rows(_)));
        if let Some(e) = next
            && self.assignments.get(name).copied().unwrap_or(0) == inside
            && direct(e, name)
        {
            // Where the function gives just this, its type says what it is.
            let whole = match &e.kind {
                ExprKind::Op(op, args) if op == "sb.text" => is_local(&args[0], name),
                _ => is_local(e, name),
            };
            let said = matches!(&self.ret, Ret::Value(t) if !self.f.null(*t)) && whole && !size;
            let code = match worth.said {
                Some((_, code)) if said => code,
                _ if worth.prec < ATOM => format!("({})", worth.code),
                _ => worth.code,
            };
            self.locals.insert(name.clone(), Local { rust: format!("{mark}{code}{mark}"), ..l });
            return Some((self.return_(Some(e), last), used));
        }
        let rust = self.declare(name, l);
        let word = self.mut_word(name);
        let (kind, code) = match worth.said {
            Some((kind, code)) => (format!(": {kind}"), code),
            None => (String::new(), worth.code),
        };
        Some((format!("let {word}{rust}{kind} = {mark}{code}{mark};"), at))
    }

    /// Whether the round's loop is written as what it works out, instead of a loop with `body`.
    pub fn gathered(&mut self, round: &Round, body: &[Stmt]) -> bool {
        let Some(goal) = self.goal.take() else { return false };
        let Some((mut steps, mut end)) = parse(&goal, body) else { return false };
        // What gets a name only to be put into the text needs none.
        if let End::Text(value) = &mut end
            && let Some(Step::Name(name, init)) = steps.last()
            && is_local(value, name)
            && matches!(init.ty, Type::Str | Type::Builder)
        {
            *value = *init;
            steps.pop();
        }
        if mentions(round.pattern, "mut") {
            return false;
        }
        self.asking = false;
        let pre = std::mem::take(&mut self.pre);
        let top = std::mem::replace(&mut self.top, false);
        let kept = (self.locals.clone(), self.narrow.clone(), self.pre.clone(), self.errors.clone());
        let mut worth = self.worth_of(&goal, round, &steps, end, false);
        if worth.is_none()
            && let End::Any(found) = end
            && names_first(&steps, found)
        {
            (self.locals, self.narrow, self.pre, self.errors) = kept;
            worth = self.worth_of(&goal, round, &steps, end, true);
        }
        let calm = self.pre.is_empty();
        self.pre = pre;
        self.top = top;
        self.worth = worth.filter(|w| calm && !leaves(&w.code));
        self.asking = self.worth.is_none();
        self.worth.is_some()
    }

    /// `inside`: the closure of the last step has the names, `|i| { let d = all[i] - i; d == 0 }`.
    fn worth_of(
        &mut self,
        goal: &Goal,
        round: &Round,
        steps: &[Step],
        end: End,
        inside: bool,
    ) -> Option<Worth> {
        let mut chain = Chain {
            code: iterator(round.items, round.mode),
            pattern: round.pattern.to_string(),
            mode: round.mode,
            copy: round.copy,
            tests: Vec::new(),
            names: String::new(),
            gone: Vec::new(),
            broken: false,
        };
        let lasting = steps.iter().rposition(|s| matches!(s, Step::Test(..)));
        let mut named: Vec<Stmt> = Vec::new();
        for (i, step) in steps.iter().enumerate() {
            match step {
                Step::Test(test, holds) => {
                    if inside && !named.is_empty() {
                        chain.names = self.stmts(&std::mem::take(&mut named), &Tail::None);
                    }
                    // The last test for whether there is none is what the others lack.
                    let all = Some(i) == lasting && matches!(end, End::Any(false));
                    if all {
                        chain.filter()?;
                    }
                    let (code, prec) = if *holds != all { self.prim(test) } else { self.negated(test) };
                    chain.test(tight(&code, prec, BOTH + 1));
                }
                Step::Name(name, init) if inside => {
                    chain.filter()?;
                    let ty = init.ty.clone();
                    let kind = StmtKind::Let { name: name.to_string(), ty, init: Some((*init).clone()) };
                    named.push(Stmt { line: init.line, kind });
                }
                Step::Name(name, init) if lasting.is_some_and(|l| i < l) => {
                    chain.filter()?;
                    let ty = self.f.locals[&(self.method.clone(), name.to_string())];
                    let size = self.is_position(name);
                    if self.assigned(name) || !self.is_copy(ty) || self.f.null(ty) {
                        return None;
                    }
                    let code = if size { self.index(init) } else { self.own(init, ty) };
                    let rust =
                        self.declare(name, Local { size, declared: true, ..Local::new("", Mode::Own, ty) });
                    let before: Vec<String> = bound(&chain.pattern).map(str::to_string).collect();
                    chain.map(&code);
                    chain.gone.extend(before);
                    (chain.pattern, chain.mode, chain.copy) = (rust, Mode::Own, true);
                }
                Step::Name(name, init) => {
                    let ty = init.ty.clone();
                    let kind = StmtKind::Let { name: name.to_string(), ty, init: Some((*init).clone()) };
                    named.push(Stmt { line: init.line, kind });
                }
            }
        }
        let before = match named.len() {
            0 => String::new(),
            1 | 2 if matches!(end, End::Sum(..) | End::Collect(_) | End::Text(_)) => {
                self.stmts(&named, &Tail::None)
            }
            _ => return None,
        };
        let within = |code: String| if before.is_empty() { code } else { format!("{{\n{before}{code}\n}}") };
        let local = goal.local.as_ref();
        let ty = local.map(|(n, _)| self.f.locals[&(self.method.clone(), n.clone())]);
        let size = local.is_some_and(|(n, _)| self.is_position(n));
        let kind = |g: &Self| match ty.map(|t| (g.f.shape(t), g.f.null(t))) {
            Some(_) if size => Some("usize"),
            Some((Shape::Prim(t), false)) => Some(prim(t)),
            _ => None,
        };
        let own = |code: String, prec: u8| Worth { code, prec, said: None, mode: Mode::Own, null: false };
        let worth = match end {
            End::Any(found) => {
                if chain.tests.is_empty() {
                    return None;
                }
                own(chain.any(found), ATOM)
            }
            End::Within(inner, found) => {
                if !found {
                    chain.filter()?;
                }
                let not = StmtKind::Return(Some(goal.otherwise.clone()?));
                let next = [Stmt { line: inner.line, kind: not }];
                let (code, _) = self.chain(inner, &next, &Tail::None)?;
                let code = code.strip_prefix("return ")?.strip_suffix(';')?;
                let code = match code.strip_prefix("Ok(") {
                    Some(code) => code.strip_suffix(')')?,
                    None => code,
                };
                chain.test(code.to_string());
                own(chain.any(found), ATOM)
            }
            End::Count(op) => {
                chain.filter()?;
                let kind = kind(self)?;
                let count = match chain.code.strip_suffix(".iter()") {
                    Some(list) => format!("{list}.len()"),
                    None => format!("{}.count()", chain.code),
                };
                let (count, prec) = if size { (count, ATOM) } else { (format!("{count} as {kind}"), AS) };
                let (code, prec) = self.from_start(&local?.1, size, op, (count, prec))?;
                own(code, prec)
            }
            End::Sum(op, value) => {
                chain.filter()?;
                let kind = kind(self)?;
                let code = if size { self.index(value) } else { self.prim(value).0 };
                chain.map(&within(code));
                let how = if op == BinOp::Mul { "product" } else { "sum" };
                let sum = (format!("{}.{how}::<{kind}>()", chain.code), ATOM);
                let zero = i64::from(op == BinOp::Mul);
                let (code, prec) = self.from_start(&local?.1, size, op, sum)?;
                let said = (matches!(local?.1.kind, ExprKind::Int(n) if n == zero) && op != BinOp::Sub)
                    .then(|| (kind.to_string(), format!("{}.{how}()", chain.code)));
                Worth { said, ..own(code, prec) }
            }
            End::Extreme { key: None, value, most, .. } => {
                chain.filter()?;
                let kind = kind(self)?;
                let float = kind.starts_with('f');
                let code = if size { self.index(value) } else { self.prim(value).0 };
                let whole = chain.pattern.trim_start_matches('&') == code;
                chain.map(&within(code));
                let which = if most { "max" } else { "min" };
                let start = &local?.1;
                if let Some(second) = goal.first
                    && whole
                    && steps.is_empty()
                {
                    if second {
                        chain.code = chain.code.strip_suffix(".skip(1)")?.to_string();
                    }
                    self.panics = true;
                    return Some(if float {
                        chain.copied();
                        own(format!("{}.reduce({kind}::{which}).unwrap()", chain.code), ATOM)
                    } else if chain.pattern.starts_with('&') {
                        own(format!("*{}.{which}().unwrap()", chain.code), UNARY)
                    } else {
                        own(format!("{}.{which}().unwrap()", chain.code), ATOM)
                    });
                }
                if !crate::infer::pure(start) {
                    return None;
                }
                chain.copied();
                let limit = match (&local?.1.kind, &value.ty, most) {
                    (ExprKind::Int(n), Type::I32, true) if *n == i64::from(i32::MIN) => Some("i32::MIN"),
                    (ExprKind::Int(n), Type::I32, false) if *n == i64::from(i32::MAX) => Some("i32::MAX"),
                    (ExprKind::Int(i64::MIN), Type::I64, true) => Some("i64::MIN"),
                    (ExprKind::Int(i64::MAX), Type::I64, false) => Some("i64::MAX"),
                    (ExprKind::Int(0), Type::I32 | Type::I64, true) if size || self.natural(value) => {
                        Some("0")
                    }
                    _ => None,
                };
                if let Some(limit) = limit
                    && !(size && limit != "0")
                {
                    return Some(own(format!("{}.{which}().unwrap_or({limit})", chain.code), ATOM));
                }
                let start = if size { self.index(start) } else { self.prim(start).0 };
                own(format!("{}.fold({start}, {kind}::{which})", chain.code), ATOM)
            }
            End::Extreme { key: Some(key), value, most, last } => {
                chain.filter()?;
                let (name, _) = local?;
                let write = self.d.exclusive_locals.contains(&(self.method.clone(), name.clone()));
                let v = self.val(value, write);
                let elem = chain.pattern.trim_start_matches('&').to_string();
                let t = self.f.of(key);
                let owned = self.d.has(&Repair::Own(self.method.clone(), name.clone()));
                if !before.is_empty()
                    || v.code != elem
                    || v.null
                    || !chain.copy && (chain.mode == Mode::Own || owned)
                    || !self.is_copy(t)
                    || self.f.null(t)
                {
                    return None;
                }
                let (k, prec) = self.prim(key);
                chain.sees(&k);
                let pattern = chain.lent(&k);
                let how = if last { "max_by" } else { "min_by" };
                chain.code += &if matches!(self.f.shape(t), Shape::Prim(Type::F32 | Type::F64)) {
                    if mentions(&k, "a") || mentions(&k, "b") || pattern.starts_with(['(', '_']) {
                        return None;
                    }
                    let k = tight(&k, prec, ATOM);
                    let one = |name: &str| replace_word(&k, &elem, name);
                    let given = |name: &str| replace_word(&pattern, &elem, name);
                    let (x, y) = if last == most { (one("a"), one("b")) } else { (one("b"), one("a")) };
                    format!(".{how}(|{}, {}| {x}.total_cmp(&{y}))", given("a"), given("b"))
                } else {
                    let k = if last == most { k } else { format!("Reverse({k})") };
                    format!(".{how}_key(|{pattern}| {k})")
                };
                if chain.pattern.starts_with('&') {
                    chain.code += ".copied()";
                }
                let mode = if chain.copy { Mode::Own } else { chain.mode };
                let null = goal.first.is_none();
                if !null {
                    if !steps.is_empty() {
                        return None;
                    }
                    if goal.first == Some(true) {
                        // The step that leaves the first out comes right after what is walked.
                        let at = chain.code.find(".skip(1)")?;
                        chain.code.replace_range(at..at + ".skip(1)".len(), "");
                    }
                    self.panics = true;
                    chain.code += ".unwrap()";
                } else if !matches!(local?.1.kind, ExprKind::Null) {
                    return None;
                }
                Worth { mode, null, ..own(chain.code.clone(), ATOM) }
            }
            End::First(value) => return self.first_worth(goal, chain, value, &before),
            End::Rows(two) => {
                chain.filter()?;
                let ty = ty.filter(|t| self.collects(*t) && !self.f.null(self.f.arg(*t, 0)))?;
                let (row, _) = self.chain(&two[0], &two[1..], &Tail::None)?;
                let (head, row) = row.strip_suffix(';')?.split_once(" = ")?;
                let (_, of) = head.split_once(": ")?;
                chain.map(&within(row.to_string()));
                let kind = self.ty(ty);
                let (head, _) = kind.split_once('<')?;
                let (first, last) = chain.code.rsplit_once(".collect()")?;
                let of = of.split_once('<')?.0;
                let code = format!("{first}.collect::<{of}<_>>(){last}.collect::<{head}<_>>()");
                Worth { said: Some((kind, format!("{}.collect()", chain.code))), ..own(code, ATOM) }
            }
            End::Collect(value) => {
                chain.filter()?;
                let ty = ty.filter(|t| self.collects(*t))?;
                let code = self.own(value, self.f.arg(ty, 0));
                let elem = chain.pattern.trim_start_matches('&').to_string();
                let still = match &value.kind {
                    ExprKind::Op(name, args) => args.is_empty() && crate::dissolve::made_empty(name),
                    _ => crate::dissolve::is_const(super::unwrapped(value)),
                };
                if still
                    && before.is_empty()
                    && matches!(self.f.shape(ty), Shape::List | Shape::Array)
                    && !self.has_objects(self.f.arg(ty, 0), 0)
                    && !self.pooled_node(self.f.arg(ty, 0))
                    && let Some(n) = self.times(&chain)
                {
                    return Some(own(format!("vec![{code}; {n}]"), ATOM));
                }
                if code == format!("{elem}.clone()") && before.is_empty() && chain.mode == Mode::Ref {
                    chain.code += ".cloned()";
                } else {
                    chain.map(&within(code));
                    chain.copied();
                }
                let kind = self.ty(ty);
                let (head, _) = kind.split_once('<')?;
                let code = format!("{}.collect::<{head}<_>>()", chain.code);
                Worth { said: Some((kind, format!("{}.collect()", chain.code))), ..own(code, ATOM) }
            }
            End::Text(value) => {
                chain.filter()?;
                if self.ty(ty?) != "String" || self.f.null(ty?) {
                    return None;
                }
                let pattern = chain.pattern.clone();
                let whole = |code: &str| pattern.trim_start_matches('&') == code && before.is_empty();
                let code = if value.ty == Type::Char {
                    self.prim(value).0
                } else {
                    let v = self.val(value, false);
                    match v.mode {
                        _ if v.null => return None,
                        Mode::Own if !self.is_copy(v.ty) => v.code,
                        Mode::Place if !whole(&v.code) => {
                            format!("{}.as_str()", tight(&v.code, v.prec, ATOM))
                        }
                        _ => self.text_ref(&v),
                    }
                };
                if code.starts_with('&') {
                    return None;
                }
                let whole = whole(&code);
                if matches!(value.kind, ExprKind::Char(_) | ExprKind::Str(_) | ExprKind::Local(_))
                    && !bound(&chain.pattern).any(|w| mentions(&code, w))
                    && before.is_empty()
                    && let Some(n) = self.times(&chain)
                {
                    let text = match &value.kind {
                        ExprKind::Char(c) => {
                            format!("\"{}\"", super::text::escape(&char::from_u32(*c)?.to_string()))
                        }
                        _ if value.ty == Type::Char => format!("{code}.to_string()"),
                        _ => code,
                    };
                    return Some(own(format!("{text}.repeat({n})"), ATOM));
                }
                let list = chain.code.strip_suffix(".iter()").filter(|_| whole && value.ty != Type::Char);
                if let Some(list) = list {
                    return Some(own(format!("{list}.concat()"), ATOM));
                }
                if let Some(text) = chain.code.strip_suffix(".chars()").filter(|_| whole) {
                    return Some(own(format!("{text}.to_string()"), ATOM));
                }
                let lent = matches!(&value.kind, ExprKind::Local(n)
                    if self.locals.get(n).is_some_and(|l| l.string == Some(true)));
                if lent && whole {
                    chain.code += ".map(String::as_str)";
                } else {
                    chain.map(&within(code));
                    chain.copied();
                }
                let code = format!("{}.collect::<String>()", chain.code);
                let said = ("String".to_string(), format!("{}.collect()", chain.code));
                Worth { said: Some(said), ..own(code, ATOM) }
            }
        };
        (!chain.broken).then_some(worth)
    }

    /// How often a chain goes round that does nothing but count from 0.
    fn times(&self, chain: &Chain) -> Option<String> {
        let sizes = |name: &str| {
            let mut named = self.locals.values().filter(|l| l.rust == name).peekable();
            named.peek().is_some() && named.all(|l| l.size)
        };
        let range = chain.code.strip_prefix('(')?.strip_suffix(')')?;
        let (last, n) = match range.strip_prefix("1..=") {
            Some(n) => (false, n),
            None => {
                let n = range.strip_prefix("0..")?;
                n.strip_prefix('=').map_or((false, n), |n| (true, n))
            }
        };
        let counts = chain.pattern == "_" || sizes(&chain.pattern) || sizes(n);
        let whole = !n.strip_suffix(".len()").unwrap_or(n).contains(['(', ')', '{']) && !n.contains("..");
        let known = n.parse::<u64>().ok();
        let n = match known {
            Some(n) if last => (n + 1).to_string(),
            _ if last => format!("{n} + 1"),
            _ => n.to_string(),
        };
        ((counts || known.is_some()) && whole && chain.tests.is_empty()).then_some(n)
    }

    /// Whether what a chain gives can be collected into a container of the type.
    fn collects(&mut self, ty: Ty) -> bool {
        !self.f.null(ty)
            && match self.f.shape(ty) {
                Shape::List | Shape::Array => self.f.length(ty).is_none(),
                Shape::Set => self.map_kind(ty) != MapKind::Linked,
                _ => false,
            }
    }

    /// The first element that goes on, or what the program gives if there is none.
    fn first_worth(&mut self, goal: &Goal, mut chain: Chain, value: &Expr, before: &str) -> Option<Worth> {
        if chain.tests.is_empty() || !before.is_empty() {
            return None;
        }
        // What the place holds that gets it, and its code for the value and for none.
        let (code, null, mode, other) = if let Some((name, start)) = &goal.local {
            let ty = self.f.locals[&(self.method.clone(), name.clone())];
            let null = self.f.null(ty);
            let empty = matches!(start.kind, ExprKind::Null);
            if self.is_copy(ty) {
                let size = self.is_position(name);
                let code = if size { self.index(value) } else { self.own_as(value, false, false).0 };
                let other = match (empty, null) {
                    (true, true) => None,
                    (false, false) if crate::infer::pure(start) => {
                        Some(if size { self.index(start) } else { self.prim(start).0 })
                    }
                    _ => return None,
                };
                (code, null, Mode::Own, other)
            } else {
                let write = self.d.exclusive_locals.contains(&(self.method.clone(), name.clone()));
                let v = self.val(value, write);
                let owned = self.d.has(&Repair::Own(self.method.clone(), name.clone()));
                if !empty || owned || v.null || v.code != chain.pattern || chain.mode == Mode::Own {
                    return None;
                }
                (v.code, true, chain.mode, None)
            }
        } else {
            let null = match self.ret.clone() {
                Ret::Value(t) | Ret::Lent(t) => self.f.null(t),
                _ => return None,
            };
            let given = self.ret_value(value);
            let (marks, code) = marked(&given);

            chain.code.insert_str(0, marks);
            let otherwise = goal.otherwise.as_ref()?;
            let other = self.ret_value(otherwise);
            let other = marked(&other).1.to_string();
            if null {
                if other != "None" {
                    return None;
                }
                let code = code.strip_prefix("Some(")?.strip_suffix(')')?.to_string();
                (code, true, Mode::Own, None)
            } else {
                if !crate::infer::pure(otherwise) {
                    return None;
                }
                (code.to_string(), false, Mode::Own, Some(other))
            }
        };
        chain.sees(&code);
        let elem = chain.pattern.trim_start_matches('&').to_string();
        let tests = chain.tests.join(" && ");
        // `position` is the number of the first one that goes on.
        if let Some(walked) = chain.code.strip_suffix(".enumerate()")
            && let Some((i, x)) =
                chain.pattern.strip_prefix('(').and_then(|p| p.strip_suffix(')')?.split_once(", "))
            && !mentions(&tests, i)
            && !bound(x).any(|x| mentions(&code, x))
        {
            chain.code = format!("{walked}.position(|{x}| {tests})");
            chain.pattern = i.to_string();
        } else if let Some(walked) = chain.code.strip_suffix(".enumerate().rev()")
            && let Some((i, x)) =
                chain.pattern.strip_prefix('(').and_then(|p| p.strip_suffix(')')?.split_once(", "))
            && !mentions(&tests, i)
            && !bound(x).any(|x| mentions(&code, x))
        {
            chain.code = format!("{walked}.rposition(|{x}| {tests})");
            chain.pattern = i.to_string();
        } else {
            chain.code += &format!(".find(|{}| {tests})", chain.lent(&tests));
        }
        let mut out = chain.code.clone();
        let whole = code == elem || code == chain.pattern;
        if whole && chain.pattern.starts_with('&') {
            out += ".copied()";
        } else if code == format!("{elem}.clone()") && chain.pattern == elem && chain.mode == Mode::Ref {
            out += ".cloned()";
        } else if !whole {
            let pattern = fit(&chain.pattern, &code);
            out += &match &other {
                Some(other) => format!(".map_or({other}, |{pattern}| {code})"),
                None => format!(".map(|{pattern}| {code})"),
            };
            return (!chain.broken).then_some(Worth { code: out, prec: ATOM, said: None, mode, null });
        }
        if let Some(other) = other {
            out += &format!(".unwrap_or({other})");
        }
        (!chain.broken).then_some(Worth { code: out, prec: ATOM, said: None, mode, null })
    }

    /// The sum of what the local starts with and what the loop adds.
    fn from_start(
        &mut self,
        start: &Expr,
        size: bool,
        op: BinOp,
        (code, prec): (String, u8),
    ) -> Option<(String, u8)> {
        let zero = i64::from(op == BinOp::Mul);
        if op != BinOp::Sub && matches!(start.kind, ExprKind::Int(n) if n == zero) {
            return Some((code, prec));
        }
        if !crate::infer::pure(start) {
            return None;
        }
        let (first, p) = if size { (self.index(start), ATOM) } else { self.prim(start) };
        let sign = super::expr::sign(op);
        let l = level(op);
        Some((format!("{} {sign} {}", tight(&first, p, l), tight(&code, prec, l + 1)), l))
    }
}

/// A chain of steps while it is written.
struct Chain {
    code: String,
    /// What a closure calls what comes out of it.
    pattern: String,
    mode: Mode,
    copy: bool,
    /// Tests that are not in it yet.
    tests: Vec<String>,
    /// The names that they use, as statements.
    names: String,
    /// Names that a step before has taken away.
    gone: Vec<String>,
    /// Something reads one of them.
    broken: bool,
}

impl Chain {
    /// The pattern for a loan of an element, for code that reads it.
    fn lent(&self, code: &str) -> String {
        let pattern = fit(&self.pattern, code);
        if pattern == "_" {
            return pattern;
        }
        let plain = !pattern.contains('&') && bound(&pattern).all(|w| reaches(code, w));
        let own = self.mode == Mode::Mut || self.mode == Mode::Own && !self.copy;
        if plain && (!self.copy || self.mode != Mode::Own) || own && !pattern.starts_with('(') {
            pattern
        } else {
            format!("&{pattern}")
        }
    }

    fn filter(&mut self) -> Option<()> {
        if self.tests.is_empty() {
            return Some(());
        }
        let tests = self.tests.join(" && ");
        self.tests.clear();
        // A text that a closure compares is one loan too many for it.
        self.code += &format!(".filter(|{}| {tests})", self.lent(&tests));
        Some(())
    }

    fn sees(&mut self, code: &str) {
        self.broken |= self.gone.iter().any(|w| mentions(code, w) || inlined(code, w));
    }

    fn test(&mut self, code: String) {
        self.sees(&code);
        self.tests.push(code);
    }

    fn map(&mut self, code: &str) {
        self.sees(code);
        if self.pattern.trim_start_matches('&') != code {
            self.code += &format!(".map(|{}| {code})", fit(&self.pattern, code));
            self.pattern = String::new();
        }
    }

    /// The elements themselves, not loans of them.
    fn copied(&mut self) {
        if self.pattern.starts_with('&') {
            self.code += ".copied()";
            self.pattern.remove(0);
        }
    }

    /// Whether one of the elements passes the tests, or all of them do.
    fn any(&mut self, found: bool) -> String {
        let tests = self.tests.join(" && ");
        let how = if found { "any" } else { "all" };
        if !self.names.is_empty() {
            let body = format!("{{\n{}{tests}\n}}", self.names);
            return format!("{}.{how}(|{}| {body})", self.code, fit(&self.pattern, &body));
        }
        if found
            && let Some(list) = self.code.strip_suffix(".iter()")
            && let Some(x) = self.pattern.strip_prefix('&')
            && let Some(one) = tests.strip_prefix(&format!("{x} == "))
            && !mentions(one, x)
            && !one.contains("&&")
        {
            return format!(
                "{list}.contains(&{})",
                if one.contains(' ') { format!("({one})") } else { one.into() }
            );
        }
        format!("{}.{how}(|{}| {tests})", self.code, fit(&self.pattern, &tests))
    }
}

/// Whether the expression reads the local once, on its way to its value and with nothing else to do.
fn direct(e: &Expr, name: &str) -> bool {
    let mut reads = 0;
    let mut parts = 0;
    walk_expr(
        e,
        &mut |x| {
            parts += 1;
            reads += usize::from(is_local(x, name));
        },
        &mut |_| {},
    );
    fn path(e: &Expr, name: &str) -> bool {
        match &e.kind {
            ExprKind::Local(n) => n == name,
            ExprKind::Cast(e) | ExprKind::Unary { e, .. } => path(e, name),
            ExprKind::Op(op, args) => op == "sb.text" && path(&args[0], name),
            ExprKind::Binary { l, r, .. } => {
                path(l, name) && crate::infer::pure(r) || path(r, name) && crate::infer::pure(l)
            }
            _ => false,
        }
    }
    reads == 1 && parts <= 8 && path(e, name)
}
