//! What a value is called first is what it is called: `for id in 0..n { .. }` for
//! `for i in 0..n { let id = i; .. }`, and `let Some(next) = queue.pop() else { break };` for one that
//! gives `next` the value after it. Where both names are used, the first is enough. And a name begins
//! where it has its value. A name with a number, which tells it from another one, loses the number
//! where the other one is not needed any more, or gets the name of the field that it is.

use super::edits::{At, Edits, at};
use super::rounds::{Function, each_function};
use super::same::same;
use super::shadows::Shadows;
use super::syntax::{all_fields, arguments, is_name, parsed, renamed, times_alone};
use super::this::this;
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Pat, PatIdent, Stmt};

/// The program without the second names of its values.
pub fn one_name(text: &str) -> Option<String> {
    let named = this(text);
    let text = named.as_deref().unwrap_or(text);
    let file = parsed(text)?;
    let mut fields = HashSet::new();
    for (_, all) in all_fields(&file) {
        fields.extend(all.iter().filter_map(|f| f.ident.as_ref()).map(ToString::to_string));
    }
    let names = |moves| Round::Names { moves };
    let mut rounds = vec![names(false), names(false), names(true), names(true), names(true)];
    rounds.extend([Round::Same; 8]);
    rounds.extend([Round::Numbers; 4]);
    each_function(text, &rounds, &mut |f, round| match round {
        Round::Names { moves } => {
            let mut names = Names { edits: Edits::new(f.text), moves, found: false };
            names.visit_block(f.block);
            names.found.then_some(names.edits)
        }
        Round::Same => same(f),
        Round::Numbers => without_numbers(f, &fields),
    })
    .or_else(|| named.clone())
}

/// What is looked for in a function.
#[derive(Clone, Copy, PartialEq)]
enum Round {
    /// Second names; `moves`: also for values that get another name after they are made.
    Names { moves: bool },
    /// The names of a value all over the function, one value after the other.
    Same,
    /// Names like `target2`.
    Numbers,
}

/// The function with better names than `target2`.
fn without_numbers<'t>(f: &Function<'t>, fields: &HashSet<String>) -> Option<Edits<'t>> {
    let mut bound = Bound(Vec::new());
    bound.visit_signature(f.sig);
    bound.visit_block(f.block);
    let bound = bound.0.iter().map(|p| p.ident.to_string()).collect();
    let mut edits = Edits::new(f.text);
    let mut numbers = Numbers { bound, fields, edits: &mut edits, touched: HashSet::new() };
    numbers.visit_block(f.block);
    let found = !numbers.touched.is_empty();
    found.then_some(edits)
}

struct Numbers<'e, 't> {
    /// The names that the function gives.
    bound: HashSet<String>,
    /// The names of the program's fields.
    fields: &'e HashSet<String>,
    edits: &'e mut Edits<'t>,
    touched: HashSet<String>,
}

impl Numbers<'_, '_> {
    /// Gives what the pattern names with a number a name without one, if there is one that what
    /// comes `then` does without.
    fn numbered(&mut self, pat: &Pat, init: &Expr, then: &[Stmt]) {
        let short = |p: &PatIdent| Short::finds(pat, &p.ident);
        let mut names = Bound(Vec::new());
        names.visit_pat(pat);
        for p in names.0 {
            let of = p.ident.to_string();
            let base = of.trim_end_matches(|c: char| ('2'..='9').contains(&c));
            if base == of && matches!(pat, Pat::Ident(_)) {
                self.shorter(p, init, then);
                continue;
            }
            if base.len() + 1 != of.len()
                || base.ends_with(|c: char| c.is_ascii_digit())
                || short(p)
                || self.fields.contains(&of)
                || self.touched.contains(&of)
                || ["0", "1"].iter().any(|n| self.bound.contains(&format!("{base}{n}")))
            {
                continue;
            }
            let more = part_names(init, base);
            // It says which of several it is only where there are several.
            let alone = (2..=9).all(|n| {
                let other = format!("{base}{n}");
                other == of || !self.bound.contains(&other)
            });
            let known = self.bound.contains(base) || more.first().is_some_and(|m| m == base);
            let base = (known || alone).then_some(base);
            let to = base.map(ToString::to_string).into_iter().chain(more).find(|to| {
                let name = syn::Ident::new(to, p.ident.span());
                let fits = || places(&p.ident, then).is_some_and(|all| Shadows::of(to, then).fits(&all));
                !self.touched.contains(to) && (is_free(&p.ident, &name, then) || fits())
            });
            let Some(to) = to else { continue };
            let to = syn::Ident::new(&to, p.ident.span());
            let mut uses = Uses { of: &p.ident, first: &to, all: Vec::new(), other: 0, again: false };
            then.iter().for_each(|s| uses.visit_stmt(s));
            for (at, text) in uses.all {
                self.edits.put(at, text);
            }
            self.edits.put(at(&p.ident), to.to_string());
            self.touched.extend([of, to.to_string()]);
        }
    }
}

impl Numbers<'_, '_> {
    /// Calls `unit_shot_speed` what it is, `speed`, for `let unit_shot_speed = self.units[id].shot().speed;`,
    /// or `shot_speed` where the speed of something else is needed meanwhile.
    fn shorter(&mut self, p: &PatIdent, init: &Expr, then: &[Stmt]) {
        let of = p.ident.to_string();
        let Some(way) = way(init).filter(|way| way.len() > 1 && !self.touched.contains(&of)) else { return };
        let (last, before) = way.split_last().expect("there are two");
        let Some(prefix) = of.strip_suffix(last.as_str()).and_then(|p| p.strip_suffix('_')) else { return };
        // It says no more than where the value comes from.
        let whole = before.join("_");
        let ends = |a: &str, b: &str| a == b || a.strip_suffix(b).is_some_and(|a| a.ends_with('_'));
        if prefix.len() > 2 && !ends(&whole, prefix) && !ends(prefix, &whole) {
            return;
        }
        let Some(places) = places(&p.ident, then) else { return };
        let names = (0..before.len()).rev().map(|n| format!("{}_{last}", before[n..].join("_")));
        let fits = |to: &String| {
            to.len() < of.len()
                && syn::parse_str::<syn::Ident>(to).is_ok()
                && !self.touched.contains(to)
                && Shadows::of(to, then).fits(&places)
        };
        let Some(to) = std::iter::once(last.clone()).chain(names).find(fits) else { return };
        let to = syn::Ident::new(&to, p.ident.span());
        let mut uses = Uses { of: &p.ident, first: &to, all: Vec::new(), other: 0, again: false };
        then.iter().for_each(|s| uses.visit_stmt(s));
        for (at, text) in uses.all {
            self.edits.put(at, text);
        }
        self.edits.put(at(&p.ident), to.to_string());
        self.touched.extend([of, to.to_string()]);
    }
}

/// Where the statements use the name, if it means the same in all of them.
fn places(of: &syn::Ident, then: &[Stmt]) -> Option<Vec<At>> {
    let mut uses = Uses { of, first: of, all: Vec::new(), other: 0, again: false };
    then.iter().for_each(|s| uses.visit_stmt(s));
    let times: usize = then.iter().map(|s| times_alone(s.to_token_stream(), of)).sum();
    let all = !uses.again && uses.all.len() + uses.other == times;
    all.then(|| uses.all.into_iter().map(|(at, _)| at).collect())
}

/// The way to a value, by the names on it: `unit`, `shot` and `speed` for `&self.units[id].shot().speed`.
pub fn way(e: &Expr) -> Option<Vec<String>> {
    const SAME: [&str; 8] =
        ["as_deref", "as_deref_mut", "as_mut", "as_ref", "as_str", "clone", "to_string", "unwrap"];
    let with = |e: &Expr, name: String| {
        let mut way = way(e)?;
        way.push(name.trim_end_matches("_mut").to_string());
        Some(way)
    };
    match e {
        Expr::Reference(r) => way(&r.expr),
        Expr::Paren(p) => way(&p.expr),
        Expr::Path(_) if is_name(e, "self") => Some(Vec::new()),
        Expr::Path(p) => Some(vec![p.path.get_ident()?.to_string()]),
        Expr::Field(f) => match &f.member {
            syn::Member::Named(name) => with(&f.base, name.to_string()),
            syn::Member::Unnamed(_) => None,
        },
        Expr::Index(i) => {
            let mut way = way(&i.expr)?;
            let list = way.pop()?;
            way.push(crate::unions::singular(&list));
            Some(way)
        }
        Expr::MethodCall(m) if m.args.is_empty() => {
            if SAME.iter().any(|n| m.method == n) {
                way(&m.receiver)
            } else {
                with(&m.receiver, m.method.to_string())
            }
        }
        _ => None,
    }
}

/// Whether what comes after a name has nothing to do with another one, or only from where that is
/// given again and the first is not used any more.
fn is_free(of: &syn::Ident, to: &syn::Ident, then: &[Stmt]) -> bool {
    let times = |s: &dyn ToTokens, name| times_alone(s.to_token_stream(), name);
    let end = then.iter().position(|s| times(s, to) > 0).unwrap_or(then.len());
    let (before, after) = then.split_at(end);
    let again = match after {
        [] => true,
        [Stmt::Local(l), rest @ ..] => {
            matches!(&l.pat, Pat::Ident(p) if p.ident == *to)
                && l.init.as_ref().is_some_and(|i| i.diverge.is_none() && times(&i.expr, to) == 0)
                && rest.iter().all(|s| times(s, of) == 0)
        }
        _ => false,
    };
    let mut uses = Uses { of, first: of, all: Vec::new(), other: 0, again: false };
    then.iter().for_each(|s| uses.visit_stmt(s));
    let there: usize = before.iter().chain(after.first()).map(|s| times(s, of)).sum();
    again && !uses.again && uses.all.len() + uses.other == there
}

/// How the names of methods begin that say what they do.
const VERBS: [&str; 8] = ["add_", "build_", "create_", "find_", "get_", "make_", "new_", "take_"];

/// What a value can be called after the part of something that it is: `view` and `entity_view` for
/// `entity.view`.
fn part_names(e: &Expr, base: &str) -> Vec<String> {
    match e {
        Expr::Reference(r) => part_names(&r.expr, base),
        Expr::Paren(p) => part_names(&p.expr, base),
        Expr::MethodCall(m) => {
            let name = m.method.to_string();
            if m.args.is_empty() && ["as_str", "as_deref", "as_ref", "clone", "unwrap"].contains(&&*name) {
                return part_names(&m.receiver, base);
            }
            // What a method does is no name for what it gives.
            let does = VERBS.iter().any(|v| name.starts_with(v));
            if name.ends_with(base) && !does { vec![name] } else { Vec::new() }
        }
        Expr::Field(f) => {
            let syn::Member::Named(name) = &f.member else { return Vec::new() };
            let name = name.to_string();
            let around = match &*f.base {
                Expr::Path(p) => p.path.get_ident().map(|i| format!("{i}_{name}")),
                _ => None,
            };
            let around = around.filter(|_| !is_name(&f.base, "self") && !name.contains('_'));
            std::iter::once(name).chain(around).collect()
        }
        _ => Vec::new(),
    }
}

impl<'a> Visit<'a> for Numbers<'_, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(l) = s
                && let Some(init) = &l.init
            {
                self.numbered(&l.pat, &init.expr, &b.stmts[i + 1..]);
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Expr::Let(l) = &*i.cond {
            self.numbered(&l.pat, &l.expr, &i.then_branch.stmts);
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.numbered(&l.pat, &l.expr, &l.body.stmts);
        visit::visit_expr_for_loop(self, l);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// Where a name is used, and what to write there for it to be another one.
pub struct Uses<'n> {
    pub of: &'n syn::Ident,
    pub first: &'n syn::Ident,
    pub all: Vec<(At, String)>,
    /// How often it is the name of a field.
    pub other: usize,
    /// Whether one of the two names is given to something else.
    pub again: bool,
}

impl<'a> Visit<'a> for Uses<'_> {
    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        if p.path.is_ident(self.of) {
            self.all.push((at(p), self.first.to_string()));
        }
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        let named = matches!(&f.member, syn::Member::Named(name) if name == self.of);
        if named && f.colon_token.is_none() {
            self.all.push((at(f), format!("{}: {}", self.of, self.first)));
            return;
        }
        self.other += usize::from(named);
        // `Shot { speed: speed }`
        if matches!(&f.member, syn::Member::Named(name) if name == self.first)
            && is_name(&f.expr, &self.of.to_string())
        {
            self.all.push((at(f), self.first.to_string()));
            return;
        }
        self.visit_expr(&f.expr);
    }

    fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
        let named = matches!(&f.member, syn::Member::Named(name) if name == self.of);
        self.other += usize::from(named && f.colon_token.is_some());
        visit::visit_field_pat(self, f);
    }

    fn visit_pat_ident(&mut self, p: &'a PatIdent) {
        self.again |= p.ident == *self.of || p.ident == *self.first;
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for a in arguments(m).into_iter().flatten() {
            // `{unit}` in a text that is filled in.
            if let Expr::Lit(l) = a {
                let mut edits = Vec::new();
                filled(l, self.of, self.first, &mut edits);
                self.all.extend(edits);
            } else {
                self.visit_expr(a);
            }
        }
    }
}

/// The text that is filled in, with another name in it, if it has the name.
fn filled(l: &syn::ExprLit, from: &syn::Ident, to: &syn::Ident, out: &mut Vec<(At, String)>) {
    let text = l.to_token_stream().to_string();
    let new = text
        .replace(&format!("{{{from}}}"), &format!("{{{to}}}"))
        .replace(&format!("{{{from}:"), &format!("{{{to}:"));
    if new != text {
        out.push((at(l), new));
    }
}

struct Names<'t> {
    edits: Edits<'t>,
    moves: bool,
    found: bool,
}

impl Names<'_> {
    /// Declares a name where it gets its first value, if that is one of the statements after it.
    fn declared(&mut self, l: &syn::Local, then: &[Stmt]) {
        let Pat::Type(t) = &l.pat else { return };
        let (Pat::Ident(name), None) = (&*t.pat, &l.init) else { return };
        let uses = |code: &dyn ToTokens| times_alone(code.to_token_stream(), &name.ident);
        let first = |list: &'_ [Stmt]| list.iter().position(|s| uses(s) > 0);
        let mut list = then;
        while let Some(i) = first(list) {
            let Stmt::Expr(e, _) = &list[i] else { return };
            if let Expr::Assign(a) = e {
                if !is_name(&a.left, &name.ident.to_string()) || uses(&a.right) > 0 {
                    return;
                }
                let pat = self.edits.text(&at(&l.pat)).to_string();
                self.edits.put(at(&a.left), format!("let {pat}"));
                self.edits.without(at(l));
                self.found = true;
                return;
            }
            // All that has to do with it is in one of the blocks of a choice.
            let all: usize = list.iter().map(|s| uses(s)).sum();
            let Some(block) = blocks(e).into_iter().find(|b| uses(b) == all) else { return };
            list = &block.stmts;
        }
    }

    /// Gives a value from the start the name that it has in the end: `let mut list = Vec::new();
    /// list.push(1); let words = list;`.
    fn moved(&mut self, b: &syn::Block) -> bool {
        for (j, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            let (Pat::Ident(to), Some(init)) = (&l.pat, &l.init) else { continue };
            let Expr::Path(from) = &*init.expr else { continue };
            let Some(from) = from.path.get_ident() else { continue };
            let uses = |list: &[Stmt], name| {
                list.iter().map(|s| times_alone(s.to_token_stream(), name)).sum::<usize>()
            };
            let plain = |p: &PatIdent| p.by_ref.is_none() && p.subpat.is_none();
            let begins = b.stmts[..j].iter().enumerate().rev().find_map(|(i, s)| match s {
                Stmt::Local(syn::Local { pat: Pat::Ident(p), init: Some(_), .. }) if p.ident == *from => {
                    plain(p).then_some((i, p.mutability.is_some()))
                }
                _ => None,
            });
            let Some((i, mutable)) = begins else { continue };
            if init.diverge.is_some()
                || !plain(to)
                || to.ident.to_string().ends_with(|c: char| c.is_ascii_digit())
                || !l.attrs.is_empty()
                || uses(&b.stmts[j + 1..], from) > 0
                || uses(&b.stmts[i..j], &to.ident) > 0
                || b.stmts[i..j].iter().any(|s| Field::finds(s, from))
            {
                continue;
            }
            let Stmt::Local(first) = &b.stmts[i] else { continue };
            let mark = if mutable || to.mutability.is_some() { "mut " } else { "" };
            for s in &b.stmts[i + 1..j] {
                renamed(s.to_token_stream(), &from.to_string(), &to.ident.to_string(), &mut self.edits);
            }
            self.edits.put(at(&first.pat), format!("{mark}{}", to.ident));
            self.edits.without(at(l));
            self.found = true;
            return true;
        }
        false
    }

    /// Gives what `pat` binds the name that the first statement gives it, or takes that name away if
    /// something else uses the first one.
    fn renamed(&mut self, pat: &Pat, then: &[Stmt]) {
        if self.moves {
            return;
        }
        let Some(Stmt::Local(l)) = then.first() else { return };
        let to = if let Pat::Type(t) = &l.pat { &*t.pat } else { &l.pat };
        let (Pat::Ident(to), Some(init)) = (to, &l.init) else { return };
        let Expr::Path(from) = &*init.expr else { return };
        let Some(from) = from.path.get_ident() else { return };
        let used: usize = then.iter().map(|s| times_alone(s.to_token_stream(), from)).sum();
        if init.diverge.is_some() || to.by_ref.is_some() || to.subpat.is_some() || !l.attrs.is_empty() {
            return;
        }
        let mut bound = Bound(Vec::new());
        bound.visit_pat(pat);
        let named = |name: &syn::Ident| bound.0.iter().filter(|p| p.ident == *name).count();
        if named(from) != 1 || named(&to.ident) > 0 {
            return;
        }
        let Some(p) = bound.0.into_iter().find(|p| p.ident == *from) else { return };
        if used > 1 {
            let mut inside = Bound(Vec::new());
            then[1..].iter().for_each(|s| inside.visit_stmt(s));
            let again = inside.0.iter().any(|p| p.ident == *from || p.ident == to.ident);
            let stays = p.mutability.is_none() && p.by_ref.is_none() && to.mutability.is_none();
            if stays && !again && !then.iter().any(|s| Field::finds(s, &to.ident)) {
                for s in &then[1..] {
                    renamed(s.to_token_stream(), &to.ident.to_string(), &from.to_string(), &mut self.edits);
                }
                self.edits.without(at(l));
                self.found = true;
            }
            return;
        }
        if p.by_ref.is_none() && p.mutability.is_none() && p.subpat.is_none() {
            // `Point { x }` gives the field its own name.
            let text = self.edits.text(&at(to));
            let short = Short::finds(pat, from);
            self.edits.put(at(p), if short { format!("{from}: {text}") } else { text.to_string() });
            self.edits.without(at(l));
            self.found = true;
        }
    }
}

/// The blocks that a choice is between.
fn blocks(e: &Expr) -> Vec<&syn::Block> {
    match e {
        Expr::Block(b) => vec![&b.block],
        Expr::If(i) => {
            let mut all = vec![&i.then_branch];
            all.extend(i.else_branch.iter().flat_map(|(_, e)| blocks(e)));
            all
        }
        Expr::Match(m) => m.arms.iter().flat_map(|a| blocks(&a.body)).collect(),
        _ => Vec::new(),
    }
}

/// The names that a pattern gives.
struct Bound<'a>(Vec<&'a PatIdent>);

impl<'a> Visit<'a> for Bound<'a> {
    fn visit_pat_ident(&mut self, p: &'a PatIdent) {
        self.0.push(p);
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// Whether the pattern has the name for a field that is called the same.
struct Short<'a>(&'a syn::Ident, bool);

impl Short<'_> {
    fn finds(pat: &Pat, name: &syn::Ident) -> bool {
        let mut look = Short(name, false);
        look.visit_pat(pat);
        look.1
    }
}

impl<'a> Visit<'a> for Short<'_> {
    fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
        let own = matches!(&*f.pat, Pat::Ident(p) if p.ident == *self.0);
        self.1 |= f.colon_token.is_none() && own;
        visit::visit_field_pat(self, f);
    }
}

/// Whether the code makes or takes apart something with a field of the name.
struct Field<'a>(&'a syn::Ident, bool);

impl Field<'_> {
    fn finds(s: &Stmt, name: &syn::Ident) -> bool {
        let mut look = Field(name, false);
        look.visit_stmt(s);
        look.1
    }
}

impl<'a> Visit<'a> for Field<'_> {
    fn visit_member(&mut self, m: &'a syn::Member) {
        self.1 |= matches!(m, syn::Member::Named(n) if n == self.0);
    }

    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        self.visit_expr(&f.base);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

impl<'a> Visit<'a> for Names<'_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        if self.moves {
            // One by one: the next round sees what it is called then.
            if !self.moved(b) {
                visit::visit_block(self, b);
            }
            return;
        }
        for (i, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            match &l.init {
                None => self.declared(l, &b.stmts[i + 1..]),
                Some(init) if init.diverge.is_some() => self.renamed(&l.pat, &b.stmts[i + 1..]),
                Some(_) => {}
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.renamed(&l.pat, &l.body.stmts);
        visit::visit_expr_for_loop(self, l);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        if let (Expr::Block(b), [pat]) = (&*c.body, &c.inputs.iter().collect::<Vec<_>>()[..]) {
            self.renamed(pat, &b.block.stmts);
        }
        visit::visit_expr_closure(self, c);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        if let (Expr::Block(b), None) = (&*a.body, &a.guard) {
            self.renamed(&a.pat, &b.block.stmts);
        }
        visit::visit_arm(self, a);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Expr::Let(l) = &*i.cond {
            self.renamed(&l.pat, &i.then_branch.stmts);
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        if let Expr::Let(l) = &*w.cond {
            self.renamed(&l.pat, &w.body.stmts);
        }
        visit::visit_expr_while(self, w);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::one_name;

    fn check(text: &str, new: &str) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let found = one_name(text).unwrap_or_else(|| text.to_string());
        assert_eq!(plain(&found), plain(new), "{found}");
    }

    #[test]
    fn numbers() {
        check(
            "fn hit(&mut self, target: usize, damage: i32) {
                 let entity = &self.units[target];
                 let view2 = entity.view;
                 let damage2 = self.damage(target) + damage;
                 self.show(view2, damage2);
                 if let Some(points2) = entity.points {
                     let points = &mut self.points[points2];
                     points.left -= 1;
                 }
                 let target2 = self.next(target);
                 self.hit(target2, target as i32);
                 for unit2 in 0..3 { self.ends[unit2].push(target); }
             }",
            "fn hit(&mut self, target: usize, damage: i32) {
                 let entity = &self.units[target];
                 let view = entity.view;
                 let damage = self.damage(target) + damage;
                 self.show(view, damage);
                 if let Some(points) = entity.points {
                     let points = &mut self.points[points];
                     points.left -= 1;
                 }
                 let target2 = self.next(target);
                 self.hit(target2, target as i32);
                 for unit in 0..3 { self.ends[unit].push(target); }
             }",
        );
        let text = "fn length(x1: i32, line: &Line) -> i32 { let x2 = line.x; (x2 - x1).abs() }";
        check(text, text);
    }

    #[test]
    fn names_that_say_where_a_value_is_from() {
        check(
            "fn hit(&mut self, target: usize, unit: i32) {
                 let unit_shot_speed = self.units[target].shot().speed.clone();
                 let unit_view = &self.units[target].view;
                 if unit_shot_speed > 1 { let speed = 2; g(speed, unit_view); }
                 let target_view = self.units[target].view;
                 g(Shot { speed: unit_shot_speed }, target_view);
                 let unit2 = self.units[target].name.as_str();
                 self.say(unit2, &self.other.name, unit);
                 let unit_shot_x = self.units[target].shot().x;
                 g(unit_shot_x, self.x);
                 if unit_shot_x > 0 { let x = unit_shot_x + 1; g(x, unit_shot_x); }
             }",
            "fn hit(&mut self, target: usize, unit: i32) {
                 let speed = self.units[target].shot().speed.clone();
                 let view = &self.units[target].view;
                 if speed > 1 { let speed = 2; g(speed, view); }
                 let target_view = self.units[target].view;
                 g(Shot { speed }, target_view);
                 let name = self.units[target].name.as_str();
                 self.say(name, &self.other.name, unit);
                 let shot_x = self.units[target].shot().x;
                 g(shot_x, self.x);
                 if shot_x > 0 { let x = shot_x + 1; g(x, shot_x); }
             }",
        );
    }

    #[test]
    fn a_value_that_stays_has_one_name() {
        let before = "fn f(all: &[i32]) {\n    for i in 0..9 {\n        let at = i;\n        g(i, || all[at]);\n        println!(\"{at}\");\n    }\n}\n";
        let after = "fn f(all: &[i32]) {\n    for i in 0..9 {\n                g(i, || all[i]);\n        println!(\"{i}\");\n    }\n}\n";
        assert_eq!(one_name(before).as_deref(), Some(after));
        let other = |inner: &str| {
            one_name(&format!(
                "fn f() {{\n    for i in 0..9 {{\n        let at = i;\n        {inner}\n    }}\n}}\n"
            ))
        };
        let first = other("let i = g(i); h(i, at);").unwrap();
        assert!(first.contains("for at in 0..9 {") && first.contains("let i = g(at); h(i, at);"));
        assert!(other("h(i, P { at });").unwrap().contains("h(i, P { at: i });"));
    }

    #[test]
    fn a_value_has_the_name_that_it_gets_in_the_end() {
        let before = "fn f() -> V {\n    let mut list = V::new();\n    list.push(1);\n    let words = list;\n    words.shown();\n    words\n}\n";
        let after = "fn f() -> V {\n    let mut words = V::new();\n    words.push(1);\n        words.shown();\n    words\n}\n";
        assert_eq!(one_name(before).as_deref(), Some(after));
        assert_eq!(
            one_name("fn f() {\n    let list = V::new();\n    let words = list;\n    list.b(words);\n}\n")
                .as_deref(),
            Some("fn f() {\n    let list = V::new();\n        list.b(list);\n}\n")
        );
        assert_eq!(
            one_name(
                "fn f() {\n    let list = 1;\n    let p = P { list: 2 };\n    let words = list;\n    g(words, p);\n}\n"
            )
            .as_deref(),
            Some("fn f() {\n    let list = 1;\n    let p = P { list: 2 };\n        g(list, p);\n}\n")
        );
    }
}
