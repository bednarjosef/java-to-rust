//! What is made of a value that may be missing, or of nothing where a condition does not hold, said
//! in one go: `name.map(|n| n.len())` for `if let Some(n) = name { Some(n.len()) } else { None }`,
//! `seen.then(|| sum / count)` for `if seen { Some(sum / count) } else { None }`.

use super::edits::{At, Edits, at};
use super::plainly::before;
use super::shorter::{is_empty, only};
use super::syntax::{arguments, bare, is_name, parsed, times};
use crate::visit::{self, Visit};
use syn::{Expr, Pat, Stmt};

/// How long one line of such code is at most: what is longer has a better place in a block.
const LINE: usize = 70;

/// How long what is made of a value is at most: this many lines take the place of five.
const LONG: usize = 100;

/// The program with less words for it.
pub fn maybe(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut found = Found::default();
    found.visit_file(&file);
    let mut edits = Edits::new(text);
    let mut changed = false;
    // The inner ones first: they are in what is made within the outer ones.
    found.all.sort_by_cached_key(|(e, _)| at(*e).len());
    for (e, after) in found.all {
        let new = match e {
            Expr::If(i) => chosen(i, &edits, after),
            Expr::MethodCall(c) => owned(c, &edits).or_else(|| at_hand(c, &edits)),
            Expr::Binary(b) => turned(b, &edits),
            Expr::Unary(u) => straight(u, &edits, after),
            Expr::ForLoop(l) => {
                let Some(found) = at_hand_already(l) else { continue };
                found.into_iter().for_each(|(at, new)| edits.instead(at, new));
                changed = true;
                continue;
            }
            _ => None,
        };
        if let Some(new) = new {
            edits.instead(at(e), new);
            changed = true;
        }
    }
    for (l, i) in found.sure {
        if let Some(new) = surely(l, i, &edits) {
            edits.instead(at(l), new);
            changed = true;
        }
    }
    for (guard, end) in found.tests {
        if let Some(new) = both(guard, end, &edits) {
            edits.instead(at(guard).start..at(end).end, new);
            changed = true;
        }
    }
    changed.then(|| edits.rendered(&(0..text.len())))
}

/// `for line in lines.iter()` for `for line in lines.iter().cloned().collect::<Vec<_>>()`: a loop goes
/// through what is there already. Rustc knows whether the loop changes that.
fn at_hand_already(l: &syn::ExprForLoop) -> Option<Vec<(At, String)>> {
    const WAYS: [&str; 9] =
        ["as_array", "copied", "cloned", "flatten", "into_iter", "iter", "keys", "values", "rev"];
    let Expr::MethodCall(all) = &*l.expr else { return None };
    let mut on = &*all.receiver;
    while let Expr::MethodCall(m) = on {
        if !m.args.is_empty() || !WAYS.iter().any(|w| m.method == w) {
            return None;
        }
        on = &m.receiver;
    }
    if all.method != "collect" || matches!(on, Expr::Range(_)) {
        return None;
    }
    let mut found = Vec::new();
    let mut end = at(&all.receiver).end;
    // What is only lent in the loop is not copied for it.
    if let (Expr::MethodCall(m), Pat::Ident(p)) = (&*all.receiver, &*l.pat)
        && m.method == "cloned"
        && p.mutability.is_none()
    {
        let mut only = Only { name: &p.ident, lent: Vec::new(), fine: true };
        only.visit_block(&l.body);
        if only.fine {
            end = at(&m.receiver).end;
            found.extend(only.lent.into_iter().map(|at| (at, p.ident.to_string())));
        }
    }
    found.push((end..at(all).end, String::new()));
    Some(found)
}

/// Where the elements of a loop are lent, if nothing else is done with them but to ask them something.
struct Only<'n> {
    name: &'n syn::Ident,
    lent: Vec<At>,
    fine: bool,
}

impl<'a> Visit<'a> for Only<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let is = |e: &Expr| matches!(e, Expr::Path(p) if p.path.is_ident(self.name));
        match e {
            Expr::Reference(r) if is(&r.expr) && r.mutability.is_none() => self.lent.push(at(e)),
            Expr::Field(f) if is(&f.base) => {}
            Expr::MethodCall(m) if is(&m.receiver) => m.args.iter().for_each(|a| self.visit_expr(a)),
            _ if is(e) => self.fine = false,
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.fine &= p.ident != *self.name;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.fine &= times(m.tokens.clone(), self.name) == 0,
        }
    }
}

/// `!seen && first.is_some()` for `!(seen || first.is_none())`: what is said without the brackets, if
/// that takes fewer negations. `beside` tells that it is one side of something.
fn straight(u: &syn::ExprUnary, edits: &Edits, beside: bool) -> Option<String> {
    if let (syn::UnOp::Not(_), Expr::MethodCall(c)) = (&u.op, &*u.expr) {
        return there_and_not(c, edits);
    }
    let (syn::UnOp::Not(_), Expr::Paren(inner)) = (&u.op, &*u.expr) else { return None };
    let e = bare(&inner.expr);
    let (new, either) = match e {
        Expr::Macro(_) | Expr::Call(_) | Expr::MethodCall(_) | Expr::Path(_) | Expr::Field(_) => {
            (format!("!{}", edits.rendered(&at(e))), false)
        }
        Expr::Binary(_) => opposite(e, edits)?,
        _ => return None,
    };
    let nots = |text: &str| {
        let bare =
            text.replace("is_none()", "!").replace("!=", "!").replace("matches!", "").replace("!(", "!!");
        bare.matches('!').count()
    };
    let old = format!("!({})", edits.rendered(&at(e)));
    let is_test = matches!(e, Expr::Binary(b) if !matches!(b.op, syn::BinOp::Or(_) | syn::BinOp::And(_)));
    let shorter = matches!(e, Expr::Binary(_)) && !is_test;
    if new.starts_with("!(") || shorter && nots(&new) >= nots(&old) {
        return None;
    }
    Some(if beside && either { format!("({new})") } else { new })
}

/// `seen || n > 1` for `if seen { return true; } n > 1`, at the end of a function that answers a
/// question.
fn both(guard: &syn::ExprIf, end: &Expr, edits: &Edits) -> Option<String> {
    let [Stmt::Expr(Expr::Return(r), _)] = &guard.then_branch.stmts[..] else { return None };
    let Some(Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(answer), .. })) = r.expr.as_deref() else {
        return None;
    };
    let whole = matches!(
        end,
        Expr::MethodCall(_)
            | Expr::Call(_)
            | Expr::Binary(_)
            | Expr::Path(_)
            | Expr::Field(_)
            | Expr::Unary(_)
            | Expr::Macro(_)
    );
    if guard.else_branch.is_some() || has_let(&guard.cond) || !whole {
        return None;
    }
    let either = |e: &Expr| matches!(e, Expr::Binary(b) if matches!(b.op, syn::BinOp::Or(_)));
    let said = edits.rendered(&at(end));
    let new = match answer.value {
        true => format!("{} || {said}", edits.rendered(&at(&guard.cond))),
        false => {
            let said = if either(end) { format!("({said})") } else { said };
            let (test, one) = opposite(&guard.cond, edits)?;
            if one { format!("({test}) && {said}") } else { format!("{test} && {said}") }
        }
    };
    (new.len() <= LINE + LINE / 3 && !new.contains('\n')).then_some(new)
}

/// `let first = list[0];` for `let first = if list.is_empty() { None } else { Some(list[0]) }.unwrap();`,
/// and with an `assert!` before it where the value by itself does not ask for what the test says.
fn surely(l: &syn::Local, i: &syn::ExprIf, edits: &Edits) -> Option<String> {
    let (_, other) = i.else_branch.as_ref()?;
    let Expr::Block(other) = &**other else { return None };
    let (then, other) = (only(&i.then_branch)?, only(&other.block)?);
    let (some, test) = match (there(then), there(other)) {
        _ if has_let(&i.cond) => return None,
        (Some(some), None) if is_name(other, "None") => (some, edits.rendered(&at(&i.cond))),
        (None, Some(some)) if is_name(then, "None") => (some, opposite(&i.cond, edits)?.0),
        _ => return None,
    };
    let value = edits.rendered(&at(some));
    let list = test.strip_prefix('!').and_then(|t| t.strip_suffix(".is_empty()"));
    let asks = list.is_some_and(|list| value.contains(&format!("{list}[")));
    let test = if asks { String::new() } else { format!("assert!({test});\n") };
    Some(format!("{test}let {} = {value};", edits.text(&at(&l.pat))))
}

/// The opposite of a condition, and whether it is one or the other.
pub fn opposite(e: &Expr, edits: &Edits) -> Option<(String, bool)> {
    let of = |e: &Expr| edits.rendered(&at(e));
    match e {
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => {
            let said = bare(&u.expr);
            Some((of(said), matches!(said, Expr::Binary(b) if matches!(b.op, syn::BinOp::Or(_)))))
        }
        Expr::Binary(b) => match b.op {
            syn::BinOp::Eq(_) => Some((format!("{} != {}", of(&b.left), of(&b.right)), false)),
            syn::BinOp::Ne(_) => Some((format!("{} == {}", of(&b.left), of(&b.right)), false)),
            // Of a number that is none, both can be wrong; for all others there is a shorter word.
            syn::BinOp::Lt(_) | syn::BinOp::Le(_) | syn::BinOp::Gt(_) | syn::BinOp::Ge(_) => {
                if has_floats(edits) && !is_whole(&b.left) && !is_whole(&b.right) {
                    return Some((format!("!({})", of(e)), false));
                }
                let op = match b.op {
                    syn::BinOp::Lt(_) => ">=",
                    syn::BinOp::Le(_) => ">",
                    syn::BinOp::Gt(_) => "<=",
                    _ => "<",
                };
                Some((format!("{} {op} {}", before(&of(&b.left), &b.left, op), of(&b.right)), false))
            }
            syn::BinOp::Or(_) => {
                let both = [opposite(&b.left, edits)?, opposite(&b.right, edits)?];
                let [l, r] = both.map(|(said, either)| if either { format!("({said})") } else { said });
                Some((format!("{l} && {r}"), false))
            }
            syn::BinOp::And(_) if !has_let(e) => {
                let (l, r) = (opposite(&b.left, edits)?, opposite(&b.right, edits)?);
                Some((format!("{} || {}", l.0, r.0), true))
            }
            _ => None,
        },
        Expr::MethodCall(c) if c.args.is_empty() && (c.method == "is_some" || c.method == "is_none") => {
            let other = if c.method == "is_some" { "is_none" } else { "is_some" };
            Some((format!("{}.{other}()", of(&c.receiver)), false))
        }
        Expr::MethodCall(c) if c.method == "is_none_or" => Some((there_and_not(c, edits)?, false)),
        e if alone(e) => Some((format!("!{}", of(e)), false)),
        _ => None,
    }
}

/// `left.is_some_and(|n| n <= 0)` for `!left.is_none_or(|n| n > 0)`.
fn there_and_not(c: &syn::ExprMethodCall, edits: &Edits) -> Option<String> {
    let Some(Expr::Closure(f)) = c.args.first().filter(|_| c.method == "is_none_or") else { return None };
    let (test, _) = opposite(&f.body, edits)?;
    let given: Vec<&str> = f.inputs.iter().map(|p| edits.text(&at(p))).collect();
    Some(format!("{}.is_some_and(|{}| {test})", edits.rendered(&at(&c.receiver)), given.join(", ")))
}

/// Whether there are numbers in the program that a comparison can be of which are none.
fn has_floats(edits: &Edits) -> bool {
    ["f64", "f32"].iter().any(|ty| edits.all().contains(ty))
}

/// Whether it is a whole number, so that what it is compared with is one as well.
fn is_whole(e: &Expr) -> bool {
    match bare(e) {
        Expr::Lit(l) => matches!(l.lit, syn::Lit::Int(_)),
        Expr::MethodCall(m) => m.args.is_empty() && (m.method == "len" || m.method == "count"),
        Expr::Cast(c) => !matches!(&*c.ty, syn::Type::Path(p) if is_float(&p.path)),
        Expr::Binary(b) => is_whole(&b.left) || is_whole(&b.right),
        _ => false,
    }
}

fn is_float(p: &syn::Path) -> bool {
    p.is_ident("f64") || p.is_ident("f32")
}

/// What `Some` holds.
fn there(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Call(c) if is_name(&c.func, "Some") && c.args.len() == 1 => c.args.first(),
        _ => None,
    }
}

/// `source.filter(|&id| self.is_unit(id))` for `if let Some(id) = source && self.is_unit(id) { Some(id) }
/// else { None }`. What is not copied stays as it was, as rustc does not take it.
fn kept_if(i: &syn::ExprIf, then: &Expr, edits: &Edits) -> Option<String> {
    let mut first = &*i.cond;
    while let Expr::Binary(b) = first
        && matches!(b.op, syn::BinOp::And(_))
    {
        first = &b.left;
    }
    let Expr::Let(l) = first else { return None };
    let Pat::TupleStruct(p) = &*l.pat else { return None };
    let Some(Pat::Ident(name)) = p.elems.first().filter(|_| p.path.is_ident("Some")) else { return None };
    let test = edits.rendered(&(at(first).end..at(&i.cond).end));
    let test = test.trim_start().strip_prefix("&&")?.trim_start();
    let whole = name.by_ref.is_none() && name.mutability.is_none() && name.subpat.is_none();
    if !whole || !is_name(there(then)?, &name.ident.to_string()) || ends(&i.cond) || lets(&i.cond) > 1 {
        return None;
    }
    (test.len() <= 2 * LINE).then(|| format!("{}.filter(|&{}| {test})", asked(&l.expr, edits), name.ident))
}

/// How many patterns a condition asks for.
fn lets(e: &Expr) -> usize {
    match e {
        Expr::Let(_) => 1,
        Expr::Binary(b) => lets(&b.left) + lets(&b.right),
        Expr::Paren(p) => lets(&p.expr),
        _ => 0,
    }
}

/// A choice in one go. `after` tells that something is asked of it right away.
fn chosen(i: &syn::ExprIf, edits: &Edits, after: bool) -> Option<String> {
    let (_, other) = i.else_branch.as_ref()?;
    let Expr::Block(other) = &**other else { return None };
    let (then, other) = (only(&i.then_branch)?, only(&other.block)?);
    // What leaves the function cannot be in a closure.
    if leaves(then) || after {
        return None;
    }
    if let Some(new) = taken(&i.cond, then, other, edits) {
        return Some(new);
    }
    let none = is_name(other, "None");
    if let Some(new) = kept_if(i, then, edits).filter(|_| none) {
        return Some(new);
    }
    let Expr::Let(l) = &*i.cond else {
        let (some, test) = match (there(then), there(other)) {
            (Some(some), None) if none && !has_let(&i.cond) => (some, asked(&i.cond, edits)),
            (None, Some(some)) if is_name(then, "None") && !leaves(some) => {
                (some, format!("({})", opposite(&i.cond, edits)?.0))
            }
            _ => return None,
        };
        let value = edits.rendered(&at(some));
        let new = if is_made(some) {
            format!("{test}.then_some({value})")
        } else {
            format!("{test}.then(|| {value})")
        };
        return (value.len() <= LONG && !value.contains('\n')).then_some(new);
    };
    let Pat::TupleStruct(p) = &*l.pat else { return None };
    let part = p.elems.first().filter(|_| p.path.is_ident("Some") && p.elems.len() == 1)?;
    if !matches!(part, Pat::Ident(n) if n.by_ref.is_none() && n.mutability.is_none() && n.subpat.is_none())
        && !matches!(part, Pat::Tuple(_))
    {
        return None;
    }
    let of = asked(&l.expr, edits);
    let part = edits.text(&at(part));
    let whole = edits.rendered(&at(then));
    if whole.len() > if none { LONG } else { LINE } || whole.contains('\n') {
        return None;
    }
    Some(match there(then) {
        Some(some) if none => format!("{of}.map(|{part}| {})", edits.rendered(&at(some))),
        _ if none => format!("{of}.and_then(|{part}| {whole})"),
        Some(_) => return None,
        None if is_empty(other) => format!("{of}.map(|{part}| {whole}).unwrap_or_default()"),
        None if plain(other) => format!("{of}.map_or({}, |{part}| {whole})", edits.text(&at(other))),
        None => return None,
    })
}

/// What a container gives if there is something in it, where that is asked first: `queue.pop()` for
/// `if queue.is_empty() { None } else { Some(queue.pop().unwrap()) }`, and
/// `queue.pop().map_or(-1, |it| it.id)` for the same with `-1` and `queue.pop().unwrap().id`.
fn taken(test: &Expr, then: &Expr, other: &Expr, edits: &Edits) -> Option<String> {
    let (test, given, other) = match bare(test) {
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => (bare(&u.expr), then, other),
        test => (test, other, then),
    };
    let Expr::MethodCall(empty) = test else { return None };
    let option = is_name(other, "None");
    if empty.method != "is_empty" || leaves(given) || !option && !plain(other) {
        return None;
    }
    let given = if option { there(given)? } else { given };
    // What is taken is what everything else in it begins with.
    let mut first = given;
    let found = loop {
        first = match first {
            Expr::MethodCall(m) if m.method == "unwrap" => {
                if let Expr::MethodCall(take) = &*m.receiver
                    && TAKES.iter().any(|t| take.method == t)
                    && take.args.is_empty()
                    && edits.text(&at(&*take.receiver)) == edits.text(&at(&*empty.receiver))
                {
                    break at(&*m.receiver).start..at(m).end;
                }
                &m.receiver
            }
            Expr::MethodCall(m) => &m.receiver,
            Expr::Field(f) => &f.base,
            Expr::Cast(c) => &c.expr,
            Expr::Unary(u) if !matches!(u.op, syn::UnOp::Not(_)) => &u.expr,
            Expr::Paren(p) => &p.expr,
            _ => return None,
        };
    };
    let whole = edits.rendered(&at(given));
    let one = edits.text(&found);
    let of = one.strip_suffix(".unwrap()")?;
    if whole.matches(one).count() != 1 || whole.contains('\n') || whole.len() > LONG {
        return None;
    }
    let made = whole.replacen(one, "it", 1);
    let other = edits.text(&at(other));
    let words = whole.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "it");
    Some(match (&made[..], option) {
        ("it", true) => of.to_string(),
        ("it", false) => format!("{of}.unwrap_or({other})"),
        ("*it", true) => format!("{of}.copied()"),
        ("*it", false) => format!("{of}.copied().unwrap_or({other})"),
        _ if words => return None,
        (made, true) => format!("{of}.map(|it| {made})"),
        (made, false) => format!("{of}.map_or({other}, |it| {made})"),
    })
}

/// What gives something of a container, or nothing if that is empty.
const TAKES: [&str; 10] =
    ["pop", "pop_front", "pop_back", "pop_first", "pop_last", "first", "last", "front", "back", "peek"];

/// `x.as_deref().map(|v| v.to_vec())` of what a call has just made: that is there to be had.
fn owned(c: &syn::ExprMethodCall, edits: &Edits) -> Option<String> {
    let [Expr::Closure(f)] = &c.args.iter().collect::<Vec<_>>()[..] else { return None };
    let (Expr::MethodCall(own), [Pat::Ident(name)]) = (&*f.body, &f.inputs.iter().collect::<Vec<_>>()[..])
    else {
        return None;
    };
    let copies = ["to_vec", "to_string", "clone", "to_owned"].iter().any(|n| own.method == n);
    if c.method != "map" || !copies || !is_name(&own.receiver, &name.ident.to_string()) {
        return None;
    }
    let Expr::MethodCall(lent) = &*c.receiver else { return None };
    let made = matches!(&*lent.receiver, Expr::Call(_))
        || matches!(&*lent.receiver, Expr::MethodCall(m)
            if !["get", "as_ref", "as_mut", "first", "last", "iter"].iter().any(|n| m.method == n));
    ((lent.method == "as_deref" || lent.method == "as_ref") && made)
        .then(|| edits.rendered(&at(&lent.receiver)))
}

/// Whether the value is there without anything being done for it.
fn is_made(e: &Expr) -> bool {
    matches!(e, Expr::Path(_)) || plain(e)
}

/// `near.then_some(owner)` for `near.then(|| owner)`.
fn at_hand(c: &syn::ExprMethodCall, edits: &Edits) -> Option<String> {
    let Some(Expr::Closure(f)) = c.args.first().filter(|_| c.method == "then" && c.args.len() == 1) else {
        return None;
    };
    (f.inputs.is_empty() && is_made(&f.body))
        .then(|| format!("{}.then_some({})", edits.rendered(&at(&c.receiver)), edits.text(&at(&*f.body))))
}

/// `name == "x"` for `"x" == name`.
fn turned(b: &syn::ExprBinary, edits: &Edits) -> Option<String> {
    let word = |e: &Expr| matches!(there(e).unwrap_or(e), Expr::Lit(l) if matches!(l.lit, syn::Lit::Str(_)));
    let op = match b.op {
        syn::BinOp::Eq(_) => "==",
        syn::BinOp::Ne(_) => "!=",
        _ => return None,
    };
    (word(&b.left) && !word(&b.right) && (alone(&b.right) || matches!(&*b.right, Expr::Try(_))))
        .then(|| format!("{} {op} {}", edits.rendered(&at(&b.right)), edits.text(&at(&b.left))))
}

/// The value as one that something can be asked of. One that is lent whole is lent inside.
fn asked(e: &Expr, edits: &Edits) -> String {
    match e {
        Expr::Reference(r) if alone(&r.expr) => {
            let lent = if r.mutability.is_some() { "as_mut" } else { "as_ref" };
            format!("{}.{lent}()", edits.rendered(&at(&r.expr)))
        }
        e if alone(e) => edits.rendered(&at(e)),
        e => format!("({})", edits.rendered(&at(e))),
    }
}

fn alone(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Path(_)
            | Expr::Field(_)
            | Expr::MethodCall(_)
            | Expr::Call(_)
            | Expr::Index(_)
            | Expr::Paren(_)
            | Expr::Macro(_)
            | Expr::Lit(_)
    )
}

/// Whether the value costs nothing to have where it is not wanted.
fn plain(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) => true,
        Expr::Path(p) => p.path.get_ident().is_some_and(|n| n.to_string().chars().all(|c| !c.is_lowercase())),
        Expr::Unary(u) => matches!(&*u.expr, Expr::Lit(_)),
        _ => false,
    }
}

fn has_let(e: &Expr) -> bool {
    match e {
        Expr::Let(_) => true,
        Expr::Binary(b) => has_let(&b.left) || has_let(&b.right),
        Expr::Paren(p) => has_let(&p.expr),
        _ => false,
    }
}

/// Whether the expression can leave the function, or changes something in a way that has its place in
/// a statement.
fn leaves(e: &Expr) -> bool {
    has(e, &|e| ends_here(e) || matches!(e, Expr::Macro(m) if m.mac.path.is_ident("matches")))
}

/// The same, where a pattern is as good as any other test.
fn ends(e: &Expr) -> bool {
    has(e, &ends_here)
}

fn ends_here(e: &Expr) -> bool {
    matches!(e, Expr::Try(_) | Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) | Expr::Assign(_))
}

fn has(e: &Expr, what: &dyn Fn(&Expr) -> bool) -> bool {
    struct Has<'w>(&'w dyn Fn(&Expr) -> bool, bool);
    impl<'a> Visit<'a> for Has<'_> {
        fn visit_expr(&mut self, e: &'a Expr) {
            self.1 |= (self.0)(e);
            visit::visit_expr(self, e);
        }
    }
    let mut all = Has(what, false);
    all.visit_expr(e);
    all.1
}

#[derive(Default)]
struct Found<'a> {
    /// The places, and whether something is asked of one right away.
    all: Vec<(&'a Expr, bool)>,
    /// The last test of a function that answers a question, and what is its answer else.
    tests: Vec<(&'a syn::ExprIf, &'a Expr)>,
    /// The choices between a value and nothing that a variable gets the value of in any case.
    sure: Vec<(&'a syn::Local, &'a syn::ExprIf)>,
    before: Option<At>,
    /// Whether the next negation is one side of `&&` or `||`.
    beside: bool,
}

impl<'a> Found<'a> {
    /// One side of an operation, which `joins` two conditions or needs its sides whole.
    fn side(&mut self, e: &'a Expr, joins: bool) {
        match e {
            Expr::Unary(_) if !joins => visit::visit_expr(self, e),
            Expr::Unary(_) => {
                self.beside = true;
                self.visit_expr(e);
            }
            e => self.visit_expr(e),
        }
    }

    /// What is in a choice. One that comes after `else` has no place of its own.
    fn within(&mut self, i: &'a syn::ExprIf) {
        self.visit_expr(&i.cond);
        self.visit_block(&i.then_branch);
        match i.else_branch.as_ref().map(|(_, e)| &**e) {
            Some(Expr::If(next)) => self.within(next),
            Some(e) => self.visit_expr(e),
            None => {}
        }
    }

    fn function(&mut self, sig: &syn::Signature, b: &'a syn::Block) {
        let asks = matches!(&sig.output, syn::ReturnType::Type(_, ty)
            if matches!(&**ty, syn::Type::Path(p) if p.path.is_ident("bool")));
        if let [.., Stmt::Expr(Expr::If(guard), _), Stmt::Expr(end, None)] = &b.stmts[..]
            && asks
        {
            self.tests.push((guard, end));
        }
    }
}

impl<'a> Visit<'a> for Found<'a> {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.function(&f.sig, &f.block);
        visit::visit_item_fn(self, f);
    }

    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        self.function(&f.sig, &f.block);
        visit::visit_impl_item_fn(self, f);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none())
            && let Expr::MethodCall(c) = &*init.expr
            && c.method == "unwrap"
            && let Expr::If(i) = bare(&c.receiver)
        {
            self.sure.push((l, i));
        }
        visit::visit_local(self, l);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::If(i) => {
                self.all.push((e, self.before.take() == Some(at(e))));
                self.within(i);
            }
            Expr::MethodCall(c) => {
                self.all.push((e, false));
                self.before = Some(at(bare(&c.receiver)));
                visit::visit_expr(self, e);
            }
            Expr::Binary(b) => {
                self.all.push((e, false));
                let joins = matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_));
                for side in [&b.left, &b.right] {
                    self.side(side, joins);
                }
            }
            Expr::Cast(c) => self.side(&c.expr, false),
            Expr::ForLoop(_) => {
                self.all.push((e, false));
                visit::visit_expr(self, e);
            }
            Expr::Unary(_) => {
                let beside = std::mem::take(&mut self.beside);
                self.all.push((e, beside));
                visit::visit_expr(self, e);
            }
            _ => visit::visit_expr(self, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(value: &str) -> Option<String> {
        let new = maybe(&format!("fn f() {{\nlet x = {value};\n}}\n"))?;
        Some(new.strip_prefix("fn f() {\nlet x = ")?.strip_suffix(";\n}\n")?.to_string())
    }

    #[test]
    fn a_loop_goes_through_what_is_there() {
        let of = |all: &str, one: &str| {
            format!("fn f() {{\nfor row in rows.iter().flatten(){all} {{\ng({one}, row.n);\n}}\n}}\n")
        };
        let copies = ".cloned().collect::<Vec<_>>()";
        assert_eq!(maybe(&of(copies, "&row")), Some(of("", "row")));
        assert_eq!(maybe(&of(copies, "row")), Some(of(".cloned()", "row")));
        assert_eq!(maybe(&of(".map(h).collect::<Vec<_>>()", "row")), None);
    }

    #[test]
    fn what_may_be_missing_is_said_in_one_go() {
        for (long, short) in [
            ("if let Some(n) = name { Some(n.len()) } else { None }", "name.map(|n| n.len())"),
            (
                "if let Some(n) = &name { n.find('a') } else { None }",
                "name.as_ref().and_then(|n| n.find('a'))",
            ),
            (
                "if let Some(n) = &self.name { n.len() } else { 0 }",
                "self.name.as_ref().map_or(0, |n| n.len())",
            ),
            ("Some(\"a\") == t.get(1)", "t.get(1) == Some(\"a\")"),
            ("if q.is_empty() { None } else { Some(q.pop().unwrap()) }", "q.pop()"),
            ("if !q.is_empty() { Some(q.pop().unwrap().0) } else { None }", "q.pop().map(|it| it.0)"),
            ("if q.is_empty() { -1 } else { *q.first().unwrap() }", "q.first().copied().unwrap_or(-1)"),
            (
                "if q.is_empty() { 0 } else { q.peek().unwrap().size(n) as i32 }",
                "q.peek().map_or(0, |it| it.size(n) as i32)",
            ),
            ("!(!a && b.is_none())", "a || b.is_some()"),
            ("c && !(!a || n < 0)", "c && a && n >= 0"),
            ("!(n == 3)", "n != 3"),
            ("!left.is_none_or(|n| n > 0)", "left.is_some_and(|n| n <= 0)"),
            ("!(matches!(a, 1 | 2))", "!matches!(a, 1 | 2)"),
            ("if a && b { Some(c / 2) } else { None }", "(a && b).then(|| c / 2)"),
            ("if a { Some(b) } else { None }", "a.then_some(b)"),
            ("a.then(|| 3)", "a.then_some(3)"),
            (
                "if name.is_empty() { None } else { Some(name.len()) }",
                "(!name.is_empty()).then(|| name.len())",
            ),
            (
                "if let Some(id) = source && self.is_unit(id) && id > 2 { Some(id) } else { None }",
                "source.filter(|&id| self.is_unit(id) && id > 2)",
            ),
            (
                "if let Some(v) = t.list(1).as_deref() { v.to_vec() } else { Vec::new() }",
                "t.list(1).as_deref().map(|v| v.to_vec()).unwrap_or_default()",
            ),
            ("t.list(1).as_deref().map(|v| v.to_vec()).unwrap_or_default()", "t.list(1).unwrap_or_default()"),
        ] {
            assert_eq!(of(long).as_deref(), Some(short));
        }
    }

    #[test]
    fn what_has_to_be_there_is_not_asked_for() {
        let of = |value: &str| maybe(&format!("fn f() {{\nlet x = {value};\n}}\n"));
        let is = |body: &str| Some(format!("fn f() {{\n{body}\n}}\n"));
        assert_eq!(
            of("(if a.all.is_empty() { None } else { Some(a.all[n]) }).unwrap()"),
            is("let x = a.all[n];")
        );
        assert_eq!(
            of("(if n > 2 { Some(a.all[n]) } else { None }).unwrap()"),
            is("assert!(n > 2);\nlet x = a.all[n];")
        );
    }

    #[test]
    fn a_question_has_one_answer() {
        let of = |body: &str| maybe(&format!("fn f() -> bool {{\n{body}\n}}\n"));
        let is = |body: &str| Some(format!("fn f() -> bool {{\n{body}\n}}\n"));
        assert_eq!(of("if seen {\nreturn true;\n}\nn > 1"), is("seen || n > 1"));
        assert_eq!(of("if n == 0 {\nreturn false;\n}\na || b"), is("n != 0 && (a || b)"));
        assert_eq!(of("if let Some(n) = x {\nreturn true;\n}\nn > 1"), None);
    }

    #[test]
    fn what_leaves_the_function_stays() {
        assert_eq!(of("if let Some(n) = name { Some(read(n)?) } else { None }"), None);
        assert_eq!(of("if a { Some(read(n)?) } else { None }"), None);
        assert_eq!(of("if a { 1 } else if let Some(n) = name { n } else { 0 }"), None);
        assert_eq!(of("if a { 1 } else if b { 2 } else if c { Some(3) } else { None }"), None);
        let third = "if a { None } else if b { Some(1) } else if c { Some(2) } else { None }";
        assert_eq!(of(third), None);
    }
}
