//! What a test finds to be there is taken with the test, where it is part of something else:
//! `let Some(action) = &data.on_hit else { return };` for `if data.on_hit.is_none() { return; }` before
//! `self.build(data.on_hit.clone().unwrap())`, and `if let Some(target) = self.runs[id].target { .. }`.
//! Nothing between the test and the last use may give it another value.

use super::edits::{At, Edits, at};
use super::one_name::way;
use super::rounds::{Function, each_function};
use super::shadows::Shadows;
use super::steady::Takes;
use super::syntax::{all_functions, arguments, bare, is_assignment, is_name, parsed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{BinOp, Block, Expr, Stmt};

/// How many such tests of one function are looked at.
const MOST: usize = 12;

/// How long what a guard does is at most, for it to stand there twice.
const SHORT: usize = 24;

/// The program with names for what is there.
pub fn guarded(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut known = Known { takes: Takes::of(&file), reads: HashMap::new() };
    for (_, _, sig, block) in all_functions(&file) {
        if sig.receiver().is_some() && sig.inputs.len() == 1 {
            let mut fields = Fields(known.reads.entry(sig.ident.to_string()).or_default());
            fields.visit_block(block);
        }
    }
    each_function(text, &[(); MOST], &mut |f, ()| one(f, &known))
}

/// What is known of the functions of the program.
struct Known {
    takes: Takes,
    /// The fields that a method without arguments names.
    reads: HashMap<String, HashSet<String>>,
}

struct Fields<'a>(&'a mut HashSet<String>);

impl<'a> Visit<'a> for Fields<'_> {
    fn visit_member(&mut self, m: &'a syn::Member) {
        self.0.insert(m.to_token_stream().to_string());
    }
}

/// A part of the way to a place.
#[derive(Clone, PartialEq, Debug)]
enum Part {
    Name(String),
    Element,
    /// What a method shows, `shot` of both `shot()` and `shot_mut()`.
    Shown(String),
}

/// The way to a place: `self`, `runs`, an element and `target` for `self.runs[id].target`.
fn path(e: &Expr) -> Option<Vec<Part>> {
    let with = |e: &Expr, part: Part| {
        let mut path = path(e)?;
        path.push(part);
        Some(path)
    };
    match e {
        Expr::Paren(p) => path(&p.expr),
        Expr::Reference(r) => path(&r.expr),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => path(&u.expr),
        Expr::Path(p) => Some(vec![Part::Name(p.path.get_ident()?.to_string())]),
        Expr::Field(f) => with(&f.base, Part::Name(f.member.to_token_stream().to_string())),
        Expr::Index(i) => with(&i.expr, Part::Element),
        Expr::MethodCall(m) if m.args.is_empty() => {
            let name = m.method.to_string();
            with(&m.receiver, Part::Shown(name.trim_end_matches("_mut").to_string()))
        }
        _ => None,
    }
}

impl Known {
    /// Whether what is done to one place can change what is in the other.
    fn meet(&self, changed: &[Part], place: &[Part]) -> bool {
        for (c, p) in changed.iter().zip(place) {
            match (c, p) {
                _ if c == p => {}
                (Part::Name(field), Part::Shown(by)) => {
                    return self.reads.get(by).is_none_or(|fields| fields.contains(field));
                }
                (Part::Shown(_), Part::Shown(_)) | (_, Part::Name(_)) => return false,
                _ => return true,
            }
        }
        true
    }

    /// The place that a test is about, if it is one that this can follow.
    fn place(&self, e: &Expr) -> Option<Place> {
        let mut names = Vec::new();
        let mut at = e;
        loop {
            at = match at {
                Expr::Field(f) => &f.base,
                Expr::Paren(p) => &p.expr,
                Expr::Index(i) => {
                    let mut root = &*i.index;
                    while let Expr::Field(f) = root {
                        root = &f.base;
                    }
                    names.push(root.to_token_stream().to_string());
                    if !matches!(root, Expr::Path(_)) {
                        return None;
                    }
                    &i.expr
                }
                Expr::MethodCall(m) if m.args.is_empty() => {
                    let name = m.method.to_string();
                    if !self.reads.contains_key(&name) || self.takes.receiver(&name) {
                        return None;
                    }
                    &m.receiver
                }
                Expr::Path(p) => {
                    names.push(p.path.get_ident()?.to_string());
                    break;
                }
                _ => return None,
            };
        }
        // What is a name itself has it already.
        let is_field = matches!(e, Expr::Field(_));
        is_field.then(|| path(e)).flatten().map(|path| Place {
            text: e.to_token_stream().to_string(),
            path,
            names,
        })
    }
}

struct Place {
    text: String,
    path: Vec<Part>,
    /// The names of what it begins with, and of what elements are found by.
    names: Vec<String>,
}

/// How the program takes out what is there.
#[derive(Clone, Copy, PartialEq)]
enum How {
    Itself,
    Lent,
    Shown,
    Cloned,
    /// `&x.clone().unwrap()`, which can be a loan of it as well as of another one.
    Either,
}

/// What comes after a test: what it does with the place, and what it changes.
struct After<'k> {
    known: &'k Known,
    place: &'k Place,
    taken: Vec<(At, How)>,
    /// From where on the place can have another value.
    changed: Option<usize>,
    /// From where on something else can be changed that belongs to the same thing.
    beside: Option<usize>,
    /// The same, with what the call that changes it is given.
    given: Option<usize>,
    /// Where the outermost loop or closure starts that this is in.
    turns: Option<usize>,
}

impl After<'_> {
    /// The part of the program changes what is there when it is done.
    fn change(&mut self, path: Option<&[Part]>, by: &At) {
        let from = self.turns.unwrap_or(by.end);
        let first = |known: &mut Option<usize>| *known = Some(known.map_or(from, |k| k.min(from)));
        let same = path.is_none_or(|p| p[0] == self.place.path[0]);
        if same {
            first(&mut self.beside);
            self.given = Some(self.given.unwrap_or(usize::MAX).min(from).min(by.start));
        }
        if path.is_none_or(|p| same && self.known.meet(p, &self.place.path)) {
            first(&mut self.changed);
        }
    }

    /// `x.unwrap()`, `x.as_ref().unwrap()` and the like, of the place.
    fn how(&self, e: &Expr) -> Option<How> {
        let Expr::MethodCall(m) = e else { return None };
        let is = |e: &Expr| e.to_token_stream().to_string() == self.place.text;
        if m.method != "unwrap" {
            return None;
        }
        match &*m.receiver {
            Expr::MethodCall(l) if l.args.is_empty() && is(&l.receiver) => match &*l.method.to_string() {
                "as_ref" => Some(How::Lent),
                "as_deref" => Some(How::Shown),
                "clone" => Some(How::Cloned),
                _ => None,
            },
            x => is(x).then_some(How::Itself),
        }
    }

    /// What is in the brackets on the way to a place.
    fn on_the_way(&mut self, e: &Expr) {
        match e {
            Expr::Paren(p) => self.on_the_way(&p.expr),
            Expr::Reference(r) => self.on_the_way(&r.expr),
            Expr::Unary(u) => self.on_the_way(&u.expr),
            Expr::Field(f) => self.on_the_way(&f.base),
            Expr::MethodCall(m) if m.args.is_empty() && self.how(e).is_none() => self.on_the_way(&m.receiver),
            Expr::Index(i) => {
                self.on_the_way(&i.expr);
                self.visit_expr(&i.index);
            }
            Expr::Path(_) => {}
            e => self.visit_expr(e),
        }
    }

    /// Arguments: those that are changed where they are given to, by the function's name.
    fn arguments<'a>(&mut self, name: Option<&str>, args: impl Iterator<Item = &'a Expr>, call: &At) {
        for (n, a) in args.enumerate() {
            let changes = name.is_none_or(|name| self.known.takes.argument(name, n));
            if changes && matches!(a, Expr::Path(_)) {
                self.change(path(a).as_deref(), call);
            } else {
                self.visit_expr(a);
            }
        }
    }

    fn turn(&mut self, e: &Expr) {
        let before = self.turns;
        self.turns = before.or(Some(at(e).start));
        match e {
            Expr::Closure(c) => {
                c.inputs.iter().for_each(|p| self.visit_pat(p));
                self.visit_expr(&c.body);
            }
            e => visit::visit_expr(self, e),
        }
        self.turns = before;
    }
}

impl<'a> Visit<'a> for After<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some(how) = self.how(e) {
            self.taken.push((at(e), how));
            return;
        }
        let here = at(e);
        match e {
            Expr::Reference(r) if r.mutability.is_none() && self.how(&r.expr) == Some(How::Cloned) => {
                self.taken.push((at(e), How::Either));
            }
            Expr::Assign(a) => {
                self.visit_expr(&a.right);
                self.on_the_way(&a.left);
                self.change(path(&a.left).as_deref(), &here);
            }
            Expr::Binary(b) if is_assignment(&b.op) => {
                self.visit_expr(&b.right);
                self.on_the_way(&b.left);
                self.change(path(&b.left).as_deref(), &here);
            }
            Expr::Reference(r) if r.mutability.is_some() => {
                self.on_the_way(&r.expr);
                self.change(path(&r.expr).as_deref(), &here);
            }
            Expr::Field(f) => self.on_the_way(&f.base),
            Expr::MethodCall(m) => {
                let name = m.method.to_string();
                let shows = m.args.is_empty() && name.ends_with("_mut") && path(e).is_some();
                self.on_the_way(&m.receiver);
                if shows {
                    self.change(path(e).as_deref(), &here);
                } else if self.known.takes.receiver(&name) {
                    self.change(path(&m.receiver).as_deref(), &here);
                }
                self.arguments(Some(&name), m.args.iter(), &here);
            }
            Expr::Call(c) => {
                let name = match &*c.func {
                    Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
                    _ => None,
                };
                let makes = name.as_ref().is_some_and(|n| n.starts_with(char::is_uppercase));
                if makes {
                    c.args.iter().for_each(|a| self.visit_expr(a));
                } else {
                    self.arguments(name.as_deref(), c.args.iter(), &here);
                }
            }
            Expr::ForLoop(_) | Expr::While(_) | Expr::Loop(_) | Expr::Closure(_) => self.turn(e),
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        if self.place.names.iter().any(|n| p.ident == n) {
            self.change(None, &(at(p).start..at(p).start));
        }
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.change(None, &(at(m).start..at(m).start)),
        }
    }
}

/// The parts of a condition that `&&` or `||` joins.
fn sides<'a>(e: &'a Expr, and: bool, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary(b)
            if matches!(b.op, BinOp::And(_)) == and && matches!(b.op, BinOp::And(_) | BinOp::Or(_)) =>
        {
            sides(&b.left, and, out);
            sides(&b.right, and, out);
        }
        e => out.push(e),
    }
}

/// What a test asks whether it is there: `x` of `x.is_some()`.
fn asked<'a>(e: &'a Expr, by: &str) -> Option<&'a Expr> {
    match e {
        Expr::MethodCall(m) if m.method == by && m.args.is_empty() => Some(bare(&m.receiver)),
        _ => None,
    }
}

/// An `if`, and the statements after it.
struct Found<'a> {
    test: &'a syn::ExprIf,
    whole: At,
    after: &'a [Stmt],
}

#[derive(Default)]
struct Tests<'a>(Vec<Found<'a>>, HashSet<usize>);

impl<'a> Visit<'a> for Tests<'a> {
    fn visit_block(&mut self, b: &'a Block) {
        for (n, s) in b.stmts.iter().enumerate() {
            if let Stmt::Expr(Expr::If(test), _) = s {
                self.1.insert(at(test).start);
                self.0.push(Found { test, whole: at(s), after: &b.stmts[n + 1..] });
            }
            self.visit_stmt(s);
        }
    }

    fn visit_expr_if(&mut self, test: &'a syn::ExprIf) {
        if !self.1.contains(&at(test).start) {
            self.0.push(Found { test, whole: at(test), after: &[] });
        }
        visit::visit_expr_if(self, test);
    }
}

/// The function with one more name.
fn one<'t>(f: &Function<'t>, known: &Known) -> Option<Edits<'t>> {
    let mut tests = Tests::default();
    tests.visit_block(f.block);
    tests.0.iter().find_map(|t| t.named(f.text, known))
}

/// The name for what is there, how it is taken, and the edits of what comes after.
type Named<'t> = (String, &'static str, Edits<'t>);

/// The name for what is in the place, where the expressions and the statements come after the test.
fn names<'t>(e: &Expr, exprs: &[&Expr], stmts: &[Stmt], text: &'t str, known: &Known) -> Option<Named<'t>> {
    let place = known.place(e)?;
    let (taken, turns) = (Vec::new(), None);
    let mut after = After { known, place: &place, taken, changed: None, beside: None, given: None, turns };
    exprs.iter().for_each(|e| after.visit_expr(e));
    stmts.iter().for_each(|s| after.visit_stmt(s));
    let until = after.changed.unwrap_or(usize::MAX);
    after.taken.retain(|(at, _)| at.end <= until);
    let last = after.taken.last()?.0.start;
    let how = after.taken[0].1;
    let any = |how: How| after.taken.iter().any(|(_, h)| *h == how);
    let first = said(stmts, &after.taken[0].0);
    // Where it is needed for the last time, also by the name that the program gives it.
    let named = first.iter().flat_map(|(n, name)| looked(name, &[], &stmts[n + 1..]).free);
    let last = named.map(|at| at.start).fold(last, usize::max);
    // A loan of it can go on for as long as nothing beside it changes.
    let other = first.is_some() || after.taken.iter().any(|(_, how)| *how != How::Cloned);
    let lent = if other { after.given } else { after.beside }.is_none_or(|from| last < from);
    let by = match how {
        How::Itself if after.taken.iter().all(|(_, h)| *h == How::Itself) => "",
        How::Shown if after.taken.iter().all(|(_, h)| *h == How::Shown) && lent => ".as_deref()",
        _ if any(How::Itself) || any(How::Shown) => return None,
        // One that is only needed itself is made with the test.
        _ => {
            let itself = how == How::Cloned && (first.is_some() || is_name(root(e), "self"));
            match any(How::Lent) {
                false if itself || !lent => ".clone()",
                _ if lent => "&",
                _ => return None,
            }
        }
    };
    let mut edits = Edits::new(text);
    let uses: Vec<At> = after.taken.iter().map(|(at, _)| at.clone()).collect();
    // The name that it gets itself.
    let kept = |(n, name): &(usize, String)| {
        let whole = by != ".clone()" || how == How::Cloned;
        let (before, then) = (looked(name, exprs, &stmts[..*n]), looked(name, &[], &stmts[n + 1..]));
        whole && before.free.is_empty() && before.own.is_empty() && then.fits_own(&uses[1..])
    };
    let name = if let Some((n, name)) = first.filter(kept) {
        edits.without(at(&stmts[n]));
        after.taken.remove(0);
        name
    } else {
        let parts = way(e)?;
        let (own, on) = parts.split_last()?;
        let longer = (0..on.len()).rev().map(|n| format!("{}_{own}", on[n..].join("_")));
        let fits = |name: &String| {
            syn::parse_str::<syn::Ident>(name).is_ok() && looked(name, exprs, stmts).fits(&uses)
        };
        std::iter::once(own.clone()).chain(longer).find(fits)?
    };
    let last = after.taken.len();
    for (n, (at, how)) in after.taken.iter().enumerate() {
        let new = match how {
            How::Cloned if by == "&" || n + 1 < last => format!("{name}.clone()"),
            How::Either if by == ".clone()" => format!("&{name}"),
            _ => name.clone(),
        };
        edits.instead(at.clone(), new);
    }
    Some((name, by, edits))
}

/// What the expressions and then the statements do with a name.
fn looked<'n>(name: &'n str, exprs: &[&Expr], stmts: &[Stmt]) -> Shadows<'n> {
    let mut shadows = Shadows::new(name);
    exprs.iter().for_each(|e| shadows.visit_expr(e));
    let end = stmts.last().map_or(0, |s| at(s).end);
    stmts.iter().for_each(|s| shadows.stmt(s, end));
    shadows
}

/// The statement that does nothing but give this part of the program a name, and the name.
fn said(stmts: &[Stmt], part: &At) -> Option<(usize, String)> {
    stmts.iter().enumerate().find_map(|(n, s)| {
        let Stmt::Local(l) = s else { return None };
        let (syn::Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return None };
        let plain = p.mutability.is_none() && p.by_ref.is_none() && init.diverge.is_none();
        (plain && at(&*init.expr) == *part).then(|| (n, p.ident.to_string()))
    })
}

/// What the way to a place begins with.
fn root(e: &Expr) -> &Expr {
    match e {
        Expr::Field(f) => root(&f.base),
        Expr::Index(i) => root(&i.expr),
        Expr::MethodCall(m) => root(&m.receiver),
        Expr::Paren(p) => root(&p.expr),
        e => e,
    }
}

impl Found<'_> {
    fn named<'t>(&self, text: &'t str, known: &Known) -> Option<Edits<'t>> {
        let said = |e: &Expr, by: &str| {
            let of = &text[at(e)];
            if by == "&" { format!("&{of}") } else { format!("{of}{by}") }
        };
        let then = &self.test.then_branch;
        let mut all = Vec::new();
        sides(&self.test.cond, true, &mut all);
        for (n, test) in all.iter().enumerate() {
            let Some(e) = asked(test, "is_some") else { continue };
            if let Some((name, by, mut edits)) = names(e, &all[n + 1..], &then.stmts, text, known) {
                edits.instead(at(*test), format!("let Some({name}) = {}", said(e, by)));
                return Some(edits);
            }
        }
        let missing = asked(&self.test.cond, "is_none");
        if let Some((_, other)) = &self.test.else_branch {
            let Expr::Block(other) = &**other else { return None };
            let (name, by, mut edits) = names(missing?, &[], &other.block.stmts, text, known)?;
            edits.instead(at(&*self.test.cond), format!("let Some({name}) = {}", said(missing?, by)));
            let (first, second) = (at(then), at(&other.block));
            let (there, not) = (edits.rendered(&second), &text[first.clone()]);
            let mut whole = Edits::new(text);
            let cond = edits.rendered(&at(&*self.test.cond));
            whole.instead(at(self.test), format!("if {cond} {there} else {not}"));
            return Some(whole);
        }
        // A guard: what comes after it knows that it is there.
        let ends = match then.stmts.last()? {
            Stmt::Expr(e, _) => matches!(e, Expr::Return(_) | Expr::Continue(_) | Expr::Break(_)),
            Stmt::Macro(m) => m.mac.path.is_ident("panic"),
            _ => false,
        };
        let mut all = Vec::new();
        sides(&self.test.cond, false, &mut all);
        let does = &text[at(then)];
        if !ends || self.after.is_empty() || all.len() > 1 && does.len() > SHORT {
            return None;
        }
        for (n, test) in all.iter().enumerate() {
            let Some(e) = asked(test, "is_none") else { continue };
            let Some((name, by, mut edits)) = names(e, &all[n + 1..], self.after, text, known) else {
                continue;
            };
            let mut lines = Vec::new();
            let mut others = |all: &[&Expr], edits: &Edits| {
                if let (Some(first), Some(last)) = (all.first(), all.last()) {
                    let cond = edits.rendered(&(at(*first).start..at(*last).end));
                    lines.push(format!("if {cond} {does}"));
                }
            };
            others(&all[..n], &edits);
            let mut rest = Vec::new();
            std::mem::swap(&mut lines, &mut rest);
            rest.push(format!("let Some({name}) = {} else {does};", said(e, by)));
            if n + 1 < all.len() {
                let cond = edits.rendered(&(at(all[n + 1]).start..at(all[all.len() - 1]).end));
                rest.push(format!("if {cond} {does}"));
            }
            edits.instead(self.whole.clone(), rest.join("\n"));
            return Some(edits);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(body: &str, new: Option<&str>) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let of = |body: &str| {
            format!(
                "impl W {{\nfn hit(&mut self, data: &Data, id: usize) {{ {body} }}\n\
                 fn shot(&self) -> &Shot {{ &self.kind }}\n\
                 fn go(&mut self, x: usize) {{}}\nfn near(&self, x: usize) -> bool {{ true }}\n}}\n"
            )
        };
        assert_eq!(guarded(&of(body)).as_deref().map(plain), new.map(|new| plain(&of(new))));
    }

    #[test]
    fn what_a_test_is_about_is_taken_with_it() {
        check(
            "if self.units[id].target.is_some() && self.near(self.units[id].target.unwrap()) {
                 self.units[id].left = 3;
                 self.go(self.units[id].target.unwrap());
             }",
            Some(
                "if let Some(target) = self.units[id].target && self.near(target) {
                     self.units[id].left = 3;
                     self.go(target);
                 }",
            ),
        );
        check(
            "if self.shot().next.is_none() { return; } self.build(self.shot().next.clone().unwrap(), 1);",
            Some("let Some(next) = self.shot().next.clone() else { return; }; self.build(next, 1);"),
        );
        check(
            "if id > 3 || data.name.is_none() || data.name.as_ref().unwrap().len() > id { return; }
             self.say(data.name.as_ref().unwrap());",
            Some(
                "if id > 3 { return; }
                 let Some(name) = &data.name else { return; };
                 if name.len() > id { return; }
                 self.say(name);",
            ),
        );
        check(
            "if data.name.is_some() { let text = data.name.clone().unwrap(); self.say(&text, &data.name.clone().unwrap()); }",
            Some("if let Some(text) = data.name.clone() { self.say(&text, &text); }"),
        );
        check(
            "if self.name.is_some() { let text = &self.name.clone().unwrap(); self.say(1); self.go(text); }",
            Some("if let Some(name) = self.name.clone() { let text = &name; self.say(1); self.go(text); }"),
        );
        check(
            "if data.name.is_none() { return; } self.go(1); let text = data.name.clone().unwrap(); self.say(text);",
            Some("let Some(text) = data.name.clone() else { return; }; self.go(1); self.say(text);"),
        );
        check(
            "if data.name.is_none() { self.go(1); } else { self.say(data.name.as_ref().unwrap()); }",
            Some("if let Some(name) = &data.name { self.say(name); } else { self.go(1); }"),
        );
    }

    #[test]
    fn what_can_have_changed_is_asked_again() {
        check("if self.target.is_some() { self.go(3); self.show(self.target.unwrap()); }", None);
        check("if self.target.is_some() { self.target = next; self.show(self.target.unwrap()); }", None);
        check("if self.shot().next.is_some() { self.kind = 3; self.show(self.shot().next.unwrap()); }", None);
        check(
            "if self.units[id].target.is_some() { for id in 0..3 { self.show(self.units[id].target.unwrap()); } }",
            None,
        );
        check(
            "if self.target.is_some() { for i in 0..3 { self.show(self.target.unwrap()); self.go(i); } }",
            None,
        );
        check(
            "if self.target.is_some() { self.show(self.target.unwrap()); self.go(1); self.show(self.target.unwrap()); }",
            Some(
                "if let Some(target) = self.target { self.show(target); self.go(1); self.show(self.target.unwrap()); }",
            ),
        );
    }

    #[test]
    fn a_name_that_means_something_else_is_not_taken() {
        check(
            "let target = 1; if self.unit.target.is_some() { self.show(self.unit.target.unwrap() + target); }",
            Some(
                "let target = 1; if let Some(unit_target) = self.unit.target { self.show(unit_target + target); }",
            ),
        );
    }
}
