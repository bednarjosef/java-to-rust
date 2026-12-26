//! Each long arm of a `match` in a long function has a function of its own: `Step::Wait { time, .. } =>
//! self.run_wait(*time, clock)`. So has what a function tries as a whole, which was a closure that is
//! called where it stands: `match self.try_transfer(from, to) {`. The types of what such a function is
//! given are asked of rustc.

use super::arms::Functions;
use super::certain::copied;
use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, is_name, parsed, times, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{Spacing, TokenStream, TokenTree};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::{Expr, FnArg, Pat, Stmt};

/// How much code a function has that is long, without spaces: about a hundred lines.
const LONG: usize = 2100;

/// The same for an arm that gets a function.
const ARM: usize = 350;

/// How many things such a function is given at most.
const GIVEN: usize = 6;

/// What an arm of a `match` becomes, or what is tried.
pub struct Part {
    pub name: String,
    /// The function that it is in.
    within: String,
    /// The `self` of that function, if the arm needs it.
    on: Option<String>,
    given: Vec<Given>,
    body: At,
    /// What the call of the new function stands for: the body, or the closure with it and its call.
    whole: At,
    /// The statement that gives what comes of it a name, and where the next one asks for that name, if
    /// nothing else does.
    named: Option<(At, At)>,
    /// Whether the body is a block, whose brackets the new function has.
    block: bool,
    gives: Gives,
    /// Where the new function goes.
    after: usize,
    /// Whether it is given `&T` where the arm has a reference to a `T` that is copied, also where the
    /// arm has it in another way than as `*name`.
    as_is: bool,
    /// Whether the texts that it is given live as long as the program: rustc does not say so.
    lasting: bool,
}

struct Given {
    name: String,
    /// The type, and whether rustc is asked for it.
    ty: Option<String>,
    asked: bool,
    /// What the program calls the type, if it is an index.
    id: Option<String>,
    /// How often the arm has it, and where as `*name` and as `&name`.
    uses: usize,
    stars: Vec<At>,
    lent: Vec<At>,
    /// Whether it is needed after the arm, and whether the arm changes it.
    later: bool,
    changed: bool,
}

#[derive(Clone)]
enum Gives {
    /// What the whole function gives, by its end or before.
    All(String),
    /// Nothing, or the value that a variable gets; with the type of what can go wrong.
    Part { value: Option<(usize, String)>, fails: Option<String> },
}

/// The parts that the long functions can be taken apart into, but for those that are `refused`.
pub fn parts(text: &str) -> Vec<Part> {
    let Some(file) = parsed(text) else { return Vec::new() };
    let types = Types::new(&file);
    let size = |at: At| text[at].chars().filter(|c| !c.is_whitespace()).count();
    let enums: HashSet<String> = file
        .items
        .iter()
        .filter_map(|i| if let syn::Item::Enum(e) = i { Some(e.ident.to_string()) } else { None })
        .collect();
    let ids: HashSet<String> = file
        .items
        .iter()
        .filter_map(|i| match i {
            syn::Item::Type(t) if type_name(&t.ty).is_some_and(|n| n == "usize") => Some(t.ident.to_string()),
            _ => None,
        })
        .collect();
    let mut taken: HashSet<(String, String)> = HashSet::new();
    all_functions(&file).for_each(|(of, _, sig, _)| _ = taken.insert((of, sig.ident.to_string())));
    let mut out = Vec::new();
    for (of, of_trait, sig, block) in all_functions(&file) {
        if of_trait || !sig.generics.params.is_empty() {
            continue;
        }
        let mut tried = Tried::default();
        tried.visit_block(block);
        let long = size(at(block)) >= LONG && sig.ident != "main";
        if !long && tried.found.len() != 1 {
            continue;
        }
        let locals = Locals::new(&of, sig, block);
        if let [one] = tried.found[..] {
            let whole = size(at(one.0)) * 2 > size(at(block));
            let look = Arm { text, of: &of, sig, locals: &locals, types: &types, enums: &enums, ids: &ids };
            out.extend(look.tried(one, whole, block, &mut taken));
        }
        if !long {
            continue;
        }
        let gives = match &sig.output {
            syn::ReturnType::Default => "()".to_string(),
            syn::ReturnType::Type(_, ty) => text[at(&**ty)].to_string(),
        };
        let mut look = Matches { ends: HashSet::new(), found: Vec::new() };
        look.ends_of(block);
        look.block(block, false);
        for m in &look.found {
            if m.whole.arms.len() < 3 {
                continue;
            }
            for arm in &m.whole.arms {
                if size(at(&*arm.body)) < ARM {
                    continue;
                }
                let part =
                    Arm { text, of: &of, sig, locals: &locals, types: &types, enums: &enums, ids: &ids };
                let after = at(block).end;
                let Some(part) = part.of(arm, m, &gives, after, &mut taken) else { continue };
                out.push(part);
            }
        }
    }
    out
}

/// The closures without parameters that are called where they stand, `(|| -> Result<(), Error> { .. })()`,
/// but for those in others: each call with its closure, and whether it is in a loop.
#[derive(Default)]
struct Tried<'a> {
    found: Vec<(&'a Expr, &'a syn::ExprClosure, bool)>,
    again: bool,
}

impl<'a> Visit<'a> for Tried<'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Expr::Call(c) = e
            && c.args.is_empty()
            && let Expr::Paren(p) = &*c.func
            && let Expr::Closure(of) = &*p.expr
            && of.inputs.is_empty()
        {
            self.found.push((e, of, self.again));
            return;
        }
        let repeats = matches!(e, Expr::ForLoop(_) | Expr::While(_) | Expr::Loop(_) | Expr::Closure(_));
        let before = self.again;
        self.again |= repeats;
        visit::visit_expr(self, e);
        self.again = before;
    }
}

/// The `let` that the value at a place is given to, and where the statement after it takes that apart, if
/// nothing else has the name.
fn asked_next(of: &syn::Block, value: &At) -> Option<(At, At)> {
    struct Find<'v>(&'v At, Option<(At, At)>);
    impl<'a> Visit<'a> for Find<'_> {
        fn visit_block(&mut self, b: &'a syn::Block) {
            for (i, s) in b.stmts.iter().enumerate() {
                let Stmt::Local(l) = s else { continue };
                let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
                if at(&*init.expr) != *self.0 || init.diverge.is_some() {
                    continue;
                }
                let asks = match b.stmts.get(i + 1) {
                    Some(Stmt::Expr(Expr::Match(m), _)) => &*m.expr,
                    Some(Stmt::Expr(Expr::If(i), _)) => match &*i.cond {
                        Expr::Let(l) => &*l.expr,
                        _ => return,
                    },
                    _ => return,
                };
                let rest: usize =
                    b.stmts[i + 1..].iter().map(|s| times(s.to_token_stream(), &name.ident)).sum();
                if is_name(asks, &name.ident.to_string()) && rest == 1 {
                    self.1 = Some((at(l), at(asks)));
                }
                return;
            }
            visit::visit_block(self, b);
        }
    }
    let mut find = Find(value, None);
    find.visit_block(of);
    find.1
}

/// A `match` that is a statement, or gives a function or a variable its value.
struct Match<'a> {
    whole: &'a syn::ExprMatch,
    /// Whether it is what the function ends with.
    end: bool,
    /// The variable that gets its value, and the end of the statement.
    value: Option<(String, usize)>,
    /// What comes after it in the function's blocks.
    then: Vec<&'a Stmt>,
    again: bool,
}

struct Matches<'a> {
    ends: HashSet<usize>,
    found: Vec<Match<'a>>,
}

impl<'a> Matches<'a> {
    /// Remembers what the function ends with.
    fn ends_of(&mut self, b: &'a syn::Block) {
        if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            self.end(e);
        }
    }

    fn end(&mut self, e: &'a Expr) {
        match e {
            Expr::Match(m) => {
                self.ends.insert(at(m).start);
                m.arms.iter().for_each(|a| self.end(&a.body));
            }
            Expr::If(i) => {
                self.ends_of(&i.then_branch);
                if let Some((_, e)) = &i.else_branch {
                    self.end(e);
                }
            }
            Expr::Block(b) if b.label.is_none() => self.ends_of(&b.block),
            _ => {}
        }
    }

    /// Finds what stands in a block as a statement. `again`: whether that is in a loop.
    fn block(&mut self, b: &'a syn::Block, again: bool) {
        for (i, s) in b.stmts.iter().enumerate() {
            let here = self.found.len();
            match s {
                Stmt::Expr(e, _) => self.stands(e, None, again),
                Stmt::Local(l) => {
                    if let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init)
                        && init.diverge.is_none()
                        && let Expr::Match(_) = &*init.expr
                    {
                        self.stands(&init.expr, Some((name.ident.to_string(), at(l).end)), again);
                    }
                }
                _ => {}
            }
            self.found[here..].iter_mut().for_each(|m| m.then.extend(&b.stmts[i + 1..]));
        }
    }

    fn stands(&mut self, e: &'a Expr, value: Option<(String, usize)>, again: bool) {
        match e {
            Expr::Match(m) => {
                let end = self.ends.contains(&at(m).start);
                self.found.push(Match { whole: m, end, value: value.clone(), then: Vec::new(), again });
            }
            Expr::If(i) => {
                self.block(&i.then_branch, again);
                if let Some((_, e)) = &i.else_branch {
                    self.stands(e, None, again);
                }
            }
            Expr::Block(b) if b.label.is_none() => self.block(&b.block, again),
            Expr::ForLoop(l) => self.block(&l.body, true),
            Expr::While(l) => self.block(&l.body, true),
            Expr::Loop(l) => self.block(&l.body, true),
            _ => {}
        }
    }
}

struct Arm<'t> {
    text: &'t str,
    of: &'t str,
    sig: &'t syn::Signature,
    locals: &'t Locals<'t>,
    types: &'t Types,
    enums: &'t HashSet<String>,
    /// Other names of `usize`.
    ids: &'t HashSet<String>,
}

impl Arm<'_> {
    fn of(
        &self,
        arm: &syn::Arm,
        m: &Match,
        gives: &str,
        after: usize,
        taken: &mut HashSet<(String, String)>,
    ) -> Option<Part> {
        let body = at(&*arm.body);
        let mut flow = Flow::default();
        flow.visit_expr(&arm.body);
        let ends_here = m.end && !gives.contains('&') && !gives.contains("impl ");
        if flow.leaves || !ends_here && flow.returns {
            return None;
        }
        let gives = match &m.value {
            _ if ends_here => Gives::All(gives.to_string()),
            _ if m.end => return None,
            value => {
                let fails = || gives.strip_prefix("Result<")?.strip_suffix('>')?.rsplit_once(", ");
                let fails = if flow.fails { Some(fails()?.1.to_string()) } else { None };
                let value = value.as_ref().map(|(_, end)| (*end, String::new()));
                Gives::Part { value, fails }
            }
        };
        let later =
            |name: &syn::Ident| m.again || m.then.iter().any(|s| times(s.to_token_stream(), name) > 0);
        let (on, given) = self.given(&arm.body, Some(&arm.pat), &flow, &later)?;
        if given.len() > GIVEN {
            return None;
        }
        let name = self.name(&arm.pat, taken)?;
        taken.insert((self.of.to_string(), name.clone()));
        let block = matches!(&*arm.body, Expr::Block(b) if b.label.is_none() && b.attrs.is_empty());
        let whole = body.clone();
        Some(Part {
            name,
            within: self.within(),
            on,
            given,
            body,
            whole,
            named: None,
            block,
            gives,
            after,
            as_is: false,
            lasting: false,
        })
    }

    fn within(&self) -> String {
        format!("{}::{}", self.of, self.sig.ident)
    }

    /// What a function tries. `most`: whether that is most of what it does.
    fn tried(
        &self,
        (call, closure, again): (&Expr, &syn::ExprClosure, bool),
        most: bool,
        of: &syn::Block,
        taken: &mut HashSet<(String, String)>,
    ) -> Option<Part> {
        let syn::ReturnType::Type(_, gives) = &closure.output else { return None };
        let gives = self.text[at(&**gives)].to_string();
        let mut flow = Flow::default();
        flow.visit_expr(&closure.body);
        if flow.leaves || gives.contains('&') || gives.contains("impl ") {
            return None;
        }
        let name = match self.sig.ident.to_string() {
            main if main == "main" && self.of.is_empty() => most.then(|| "run".to_string())?,
            tried if tried.starts_with("try_") => return None,
            name => format!("try_{name}"),
        };
        if !taken.insert((self.of.to_string(), name.clone())) {
            return None;
        }
        let whole = at(call);
        let mut names = Vec::new();
        find(of.to_token_stream(), &HashSet::new(), &mut names);
        let later = |name: &syn::Ident| again || names.iter().any(|(n, at)| name == n && *at >= whole.end);
        let (on, given) = self.given(&closure.body, None, &flow, &later)?;
        Some(Part {
            name,
            within: self.within(),
            on,
            given,
            body: at(&*closure.body),
            named: asked_next(of, &whole),
            whole,
            block: true,
            gives: Gives::All(gives),
            after: at(of).end,
            as_is: false,
            lasting: false,
        })
    }

    /// The `self` that some code needs, and what else it has from outside of it. `pat`: what gives it
    /// some of its names; `later`: whether something after it needs a name.
    fn given(
        &self,
        code: &Expr,
        pat: Option<&Pat>,
        flow: &Flow,
        later: &dyn Fn(&syn::Ident) -> bool,
    ) -> Option<(Option<String>, Vec<Given>)> {
        let body = at(code);
        let mut uses = Uses::default();
        uses.visit_expr(code);
        find(code.to_token_stream(), &uses.bound, &mut uses.all);
        let on = if uses.all.iter().any(|(name, _)| name == "self") {
            let on = self.sig.receiver()?;
            Some(self.text[at(on)].to_string())
        } else {
            None
        };
        // What the names stand for that the arm has from outside.
        let outer = |(name, place): &&(String, usize)| {
            let begins = self.locals.begins(name, *place);
            self.locals.has(name, body.start) && begins == self.locals.begins(name, body.start)
        };
        uses.all = uses.all.iter().filter(outer).cloned().collect();
        let mut given: Vec<Given> = Vec::new();
        // In the order in which the function has them.
        let mut in_pattern = Vec::new();
        pat.into_iter().for_each(|p| find(p.to_token_stream(), &HashSet::new(), &mut in_pattern));
        let starts = pat.map_or(body.start, |p| at(p).start);
        let place = |name: &String| {
            let named = in_pattern.iter().find(|(n, _)| n == name).map(|(_, place)| *place);
            let begins = self.locals.begins(name, body.start);
            if begins < starts { begins } else { named.unwrap_or(begins) }
        };
        let mut names: Vec<String> = uses.all.iter().map(|(name, _)| name.clone()).collect();
        names.sort_by_cached_key(|name| (place(name), self.input(name), name.clone()));
        names.dedup();
        for name in names {
            let ident = syn::Ident::new(&name, proc_macro2::Span::call_site());
            if flow.assigned.contains(&name) {
                return None;
            }
            let ty = self.sig.inputs.iter().find_map(|i| match i {
                FnArg::Typed(p)
                    if is_pattern(&p.pat, &name) && self.locals.begins(&name, body.start) == 0 =>
                {
                    Some(self.text[at(&*p.ty)].to_string())
                }
                _ => None,
            });
            if ty.as_ref().is_some_and(|t| t.contains("impl ")) {
                return None;
            }
            let places: HashSet<usize> =
                uses.all.iter().filter(|(n, _)| *n == name).map(|(_, place)| *place).collect();
            let of = |all: &[(At, usize)]| -> Vec<At> {
                all.iter().filter(|(_, place)| places.contains(place)).map(|(at, _)| at.clone()).collect()
            };
            given.push(Given {
                id: self.id(&ident, code),
                uses: places.len(),
                stars: of(&uses.stars),
                lent: of(&uses.lent),
                later: later(&ident),
                changed: flow.changed.contains(&name),
                name,
                asked: ty.is_none(),
                ty,
            });
        }
        Some((on, given))
    }

    /// Which of the parameters has the name.
    fn input(&self, name: &str) -> usize {
        let is = |i: &FnArg| matches!(i, FnArg::Typed(p) if is_pattern(&p.pat, name));
        self.sig.inputs.iter().position(is).unwrap_or(self.sig.inputs.len())
    }

    /// `UnitId`, for a variable of that type.
    fn id(&self, name: &syn::Ident, at_start: &Expr) -> Option<String> {
        let mut name = name.clone();
        name.set_span(at_start.span());
        let ty = type_name(&self.types.of(&syn::parse_quote!(#name), self.locals)?)?;
        self.ids.contains(&ty).then_some(ty)
    }

    /// `run_wait`, for the arm `Step::Wait { .. }` of `run`.
    fn name(&self, pat: &Pat, taken: &HashSet<(String, String)>) -> Option<String> {
        let what = self.kind(pat)?;
        let whole = self.sig.ident.to_string();
        let verb = whole.split('_').next().unwrap_or(&whole);
        let named = |verb: &str| match what.starts_with(&format!("{verb}_")) {
            true => what.clone(),
            false => format!("{verb}_{what}"),
        };
        [named(verb), format!("{whole}_{what}")].into_iter().find(|n| {
            syn::parse_str::<syn::Ident>(n).is_ok() && !taken.contains(&(self.of.to_string(), n.clone()))
        })
    }

    /// What the pattern says that something is, as a name.
    fn kind(&self, pat: &Pat) -> Option<String> {
        let path = |p: &syn::Path| {
            let names: Vec<String> = p.segments.iter().map(|s| s.ident.to_string()).collect();
            match &names[..] {
                [.., of, kind] if of == "Self" || self.enums.contains(of) => Some(super::snake(kind)),
                _ => None,
            }
        };
        match pat {
            Pat::Struct(s) => path(&s.path),
            Pat::TupleStruct(t) => path(&t.path),
            Pat::Path(p) => path(&p.path),
            Pat::Reference(r) => self.kind(&r.pat),
            Pat::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) => {
                let text = s.value();
                let plain = text.starts_with(|c: char| c.is_ascii_alphabetic())
                    && text.len() > 2
                    && text.chars().all(|c| c.is_ascii_alphanumeric() || "_- ".contains(c));
                plain.then(|| super::snake(&text.replace(['-', ' '], "_")))
            }
            _ => None,
        }
    }
}

fn is_pattern(pat: &Pat, name: &str) -> bool {
    matches!(pat, Pat::Ident(p) if p.ident == *name)
}

/// The names that an arm has.
#[derive(Default)]
struct Uses {
    /// Each with its place.
    all: Vec<(String, usize)>,
    /// Where the arm gives a name to something of its own.
    bound: HashSet<usize>,
    /// Where it has `*name` and `&name`, with the place of the name.
    stars: Vec<(At, usize)>,
    lent: Vec<(At, usize)>,
}

impl<'a> Visit<'a> for Uses {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.bound.insert(at(&p.ident).start);
        visit::visit_pat_ident(self, p);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) && matches!(&*u.expr, Expr::Path(_)) => {
                self.stars.push((at(e), at(&*u.expr).start));
            }
            Expr::Reference(r) if matches!(&*r.expr, Expr::Path(_)) => {
                self.lent.push((at(e), at(&*r.expr).start));
            }
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Finds the names that stand on their own in the code, but for those that it gives.
fn find(code: TokenStream, given: &HashSet<usize>, out: &mut Vec<(String, usize)>) {
    let mut part = false;
    let mut code = code.into_iter().peekable();
    while let Some(t) = code.next() {
        let before = part;
        part = false;
        let place = t.span().byte_range().start;
        match t {
            TokenTree::Group(g) => find(g.stream(), given, out),
            TokenTree::Punct(p) => part = p.as_char() == '.' && !before,
            TokenTree::Ident(i) => {
                // `name: ..` is what a field gets.
                let field = matches!(code.peek(), Some(TokenTree::Punct(p))
                    if p.as_char() == ':' && p.spacing() == Spacing::Alone);
                if !before && !field && !given.contains(&place) {
                    out.push((i.to_string(), place));
                }
            }
            TokenTree::Literal(l) => {
                for inside in l.to_string().split('{').skip(1) {
                    let end = inside.find(|c: char| !c.is_alphanumeric() && c != '_');
                    out.push((inside[..end.unwrap_or(inside.len())].to_string(), place));
                }
            }
        }
    }
}

/// Which ways lead out of an arm, and what it changes.
#[derive(Default)]
struct Flow {
    returns: bool,
    /// Whether it goes on or ends something around it, or has code that is not looked into.
    leaves: bool,
    fails: bool,
    /// The variables that get another value, and those with something in them that does.
    assigned: HashSet<String>,
    changed: HashSet<String>,
    loops: usize,
    labels: Vec<String>,
}

impl Flow {
    fn place(&mut self, e: &Expr) {
        let mut now = e;
        let mut whole = true;
        loop {
            now = match now {
                Expr::Field(f) => &f.base,
                Expr::Index(i) => &i.expr,
                Expr::Paren(p) => &p.expr,
                Expr::Path(p) => {
                    if let Some(name) = p.path.get_ident() {
                        let all = if whole { &mut self.assigned } else { &mut self.changed };
                        all.insert(name.to_string());
                    }
                    return;
                }
                _ => return,
            };
            whole = false;
        }
    }

    fn within(&mut self, label: Option<&syn::Label>, look: impl FnOnce(&mut Self)) {
        self.loops += 1;
        self.labels.extend(label.map(|l| l.name.ident.to_string()));
        look(self);
        if label.is_some() {
            self.labels.pop();
        }
        self.loops -= 1;
    }

    fn left(&mut self, label: Option<&syn::Lifetime>) {
        self.leaves |= match label {
            Some(l) => !self.labels.contains(&l.ident.to_string()),
            None => self.loops == 0,
        };
    }
}

impl<'a> Visit<'a> for Flow {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Break(b) => {
                self.left(b.label.as_ref());
                visit::visit_expr(self, e);
            }
            Expr::Continue(c) => self.left(c.label.as_ref()),
            Expr::Return(_) => {
                self.returns = true;
                visit::visit_expr(self, e);
            }
            Expr::Try(_) => {
                self.fails = true;
                visit::visit_expr(self, e);
            }
            Expr::Loop(l) => self.within(l.label.as_ref(), |f| visit::visit_expr(f, e)),
            Expr::While(l) => self.within(l.label.as_ref(), |f| visit::visit_expr(f, e)),
            Expr::ForLoop(l) => self.within(l.label.as_ref(), |f| visit::visit_expr(f, e)),
            Expr::Block(b) => {
                self.labels.extend(b.label.as_ref().map(|l| l.name.ident.to_string()));
                visit::visit_expr(self, e);
                if b.label.is_some() {
                    self.labels.pop();
                }
            }
            Expr::Assign(a) => {
                self.place(&a.left);
                visit::visit_expr(self, e);
            }
            Expr::Binary(b) if is_assignment(&b.op) => {
                self.place(&b.left);
                visit::visit_expr(self, e);
            }
            Expr::Closure(_) => {
                // What returns there does not return from the arm.
                let known = (self.returns, self.fails, self.leaves);
                visit::visit_expr(self, e);
                (self.returns, self.fails, self.leaves) = known;
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
            None => self.leaves = true,
        }
    }
}

/// The program with a question to rustc for each type that is not known: `let _: () = name;`.
pub fn asked(text: &str, parts: &[Part]) -> Option<String> {
    let mut edits = Edits::new(text);
    let mut any = false;
    let ask = |name: &str| format!("let _: () = {name};");
    let mut ends = HashSet::new();
    for p in parts {
        let all: String = p.given.iter().filter(|g| g.ty.is_none()).map(|g| ask(&g.name)).collect();
        if !all.is_empty() {
            edits.put(p.body.start..p.body.start, format!("{{ {all} "));
            edits.put(p.body.end..p.body.end, " }");
            any = true;
        }
        if let Gives::Part { value: Some((end, _)), .. } = &p.gives
            && ends.insert(*end)
        {
            edits.put(*end..*end, format!(" {}", ask(&value_name(text, *end)?)));
            any = true;
        }
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

/// The name that the statement which ends at a place gives to its value.
fn value_name(text: &str, end: usize) -> Option<String> {
    let file = parsed(text)?;
    struct Find(usize, Option<String>);
    impl<'a> Visit<'a> for Find {
        fn visit_local(&mut self, l: &'a syn::Local) {
            if at(l).end == self.0
                && let Pat::Ident(p) = &l.pat
            {
                self.1 = Some(p.ident.to_string());
            }
            visit::visit_local(self, l);
        }
    }
    let mut find = Find(end, None);
    find.visit_file(&file);
    find.1
}

/// Fills in what rustc says, by the places in the text of [`asked`] that it says it of. What is left
/// without a type stays in its place.
pub fn answered(text: &str, asked: &str, mut parts: Vec<Part>, said: &[(usize, String)]) -> Vec<Part> {
    let answers: HashMap<usize, &str> = said.iter().map(|(place, says)| (*place, says.as_str())).collect();
    // The questions stand in the order of the text.
    let mut from = 0;
    let mut next = |name: &str| -> Option<String> {
        let question = format!("let _: () = {name};");
        let start = from + asked[from..].find(&question)?;
        from = start + question.len();
        written(answers.get(&(start + "let _: () = ".len()))?)
    };
    let mut order: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut ends = HashSet::new();
    for (i, p) in parts.iter().enumerate() {
        let asks = p.given.iter().enumerate().filter(|(_, g)| g.ty.is_none());
        order.extend(asks.map(|(n, _)| (p.body.start, i, Some(n))));
        if let Gives::Part { value: Some((end, _)), .. } = &p.gives
            && ends.insert(*end)
        {
            order.push((*end, i, None));
        }
    }
    order.sort_by_key(|(place, _, n)| (*place, *n));
    let mut values: HashMap<usize, Option<String>> = HashMap::new();
    for (place, i, n) in order {
        match n {
            Some(n) => {
                let given = &mut parts[i].given[n];
                given.ty = next(&given.name).map(|ty| match &given.id {
                    Some(id) => ty.replace("usize", id),
                    None => ty,
                });
            }
            None => {
                let found = value_name(text, place).and_then(|name| next(&name));
                values.insert(place, found);
            }
        }
    }
    parts.retain_mut(|p| {
        if let Gives::Part { value: Some((end, ty)), .. } = &mut p.gives {
            match values.get(end).cloned().flatten() {
                Some(found) => *ty = found,
                None => return false,
            }
        }
        p.given.iter().all(|g| g.ty.is_some())
    });
    parts
}

/// The type that is meant by what rustc says of a value that is not `()`.
fn written(says: &str) -> Option<String> {
    let found = says.split("expected `()`, found ").nth(1)?;
    let ty = match found.strip_prefix('`') {
        Some(rest) => rest.split('`').next()?,
        None if found.starts_with("integer") => "i32",
        None if found.starts_with("floating-point number") => "f64",
        None => return None,
    };
    let odd = ["{", "impl ", "_", "'"].iter().any(|o| match *o {
        "_" => ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "_"),
        o => ty.contains(o),
    });
    (!odd).then(|| hashes(ty))
}

/// `FxHashMap<K, V>`, for `HashMap<K, V, BuildHasherDefault<FxHasher>>`.
fn hashes(ty: &str) -> String {
    const HASHER: &str = ", BuildHasherDefault<FxHasher>>";
    let mut ty = ty.replace(", FxBuildHasher>", HASHER);
    while let Some(end) = ty.find(HASHER) {
        // The bracket that the hasher is in begins at the one that is still open there.
        let mut open = 0;
        let Some(start) = ty[..end].char_indices().rev().find_map(|(i, c)| {
            match c {
                '>' if !ty[..i].ends_with('-') => open += 1,
                '<' if open == 0 => return Some(i),
                '<' => open -= 1,
                _ => {}
            }
            None
        }) else {
            return ty;
        };
        let word = ty[..start].rfind(|c: char| !c.is_alphanumeric()).map_or(0, |i| i + 1);
        let named = format!("{}Fx{}{}>", &ty[..word], &ty[word..start], &ty[start..end]);
        ty = named + &ty[end + HASHER.len()..];
    }
    ty
}

/// The program with the parts as functions, but for those that are `refused`, by their names.
pub fn apart(text: &str, parts: &[Part], refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let copied = copied(&file);
    let mut edits = Edits::new(text);
    let mut functions: Vec<(usize, String)> = Vec::new();
    let parts: Vec<&Part> = parts.iter().filter(|p| !refused.contains(&p.key())).collect();
    for p in &parts {
        let mut own = Edits::new(text);
        let mut inputs: Vec<String> = p.on.iter().cloned().collect();
        let mut args = Vec::new();
        for g in &p.given {
            let ty = g.ty.as_deref()?;
            let ty = if p.lasting && g.asked { &ty.replace("&str", "&'static str") } else { ty };
            let name = &g.name;
            let copies = |ty: &str| is_copied(ty, &copied);
            // `time: i32`, for `time: &i32`.
            let plain = |ty: &&str| copies(ty) && (!p.as_is || g.uses == g.stars.len());
            if let Some(inner) = ty.strip_prefix('&').filter(plain) {
                g.stars.iter().for_each(|at| own.put(at.clone(), name));
                inputs.push(format!("{name}: {inner}"));
                args.push(format!("*{name}"));
            } else if ty.starts_with('&') || copies(ty) {
                let ty = if p.as_is { ty.to_string() } else { looked_at(ty) };
                inputs.push(format!("{name}: {ty}"));
                args.push(name.clone());
            } else if g.changed || g.later {
                let lent = if g.changed { "&mut " } else { "&" };
                g.lent.iter().for_each(|at| own.put(at.clone(), name));
                let ty = format!("{lent}{ty}");
                inputs.push(format!("{name}: {}", if p.as_is { ty } else { looked_at(&ty) }));
                args.push(format!("{lent}{name}"));
            } else {
                inputs.push(format!("{name}: {ty}"));
                args.push(name.clone());
            }
        }
        let body = own.rendered(&p.body);
        let on = if p.on.is_some() {
            "self."
        } else if p.within.starts_with("::") {
            ""
        } else {
            "Self::"
        };
        let call = format!("{on}{}({})", p.name, args.join(", "));
        let (call, gives, body) = match &p.gives {
            Gives::All(ty) => (call, ty.clone(), braced(&body, p.block)),
            Gives::Part { value, fails } => {
                let ty = value.as_ref().map_or("()", |(_, ty)| ty);
                match fails {
                    None => (call, ty.to_string(), braced(&body, p.block)),
                    Some(e) => {
                        (format!("{call}?"), format!("Result<{ty}, {e}>"), fine(&body, p.block, ty == "()")?)
                    }
                }
            }
        };
        let gives = if gives == "()" { String::new() } else { format!(" -> {gives}") };
        // A block takes no comma after it, and a call does.
        let comma = p.block && p.whole == p.body && !text[p.body.end..].trim_start().starts_with(',');
        match &p.named {
            Some((given, asked)) => {
                edits.without(given.clone());
                edits.instead(asked.clone(), call);
            }
            None => edits.instead(p.whole.clone(), format!("{call}{}", if comma { "," } else { "" })),
        }
        functions.push((p.after, format!("\n\nfn {}({}){gives} {body}", p.name, inputs.join(", "))));
    }
    let mut after: Vec<usize> = functions.iter().map(|(at, _)| *at).collect();
    after.dedup();
    for place in after {
        let all: String = functions.iter().filter(|(at, _)| *at == place).map(|(_, f)| f.as_str()).collect();
        edits.put(place..place, all);
    }
    (!parts.is_empty()).then(|| edits.rendered(&(0..text.len())))
}

/// The parts that an error is about, by the places in the new text that it names.
pub fn against(text: &str, parts: &[Part], places: &[usize]) -> HashSet<String> {
    let functions = Functions::of(text);
    let line = |place: usize| {
        let start = text[..place].rfind('\n').map_or(0, |n| n + 1);
        &text[start..text[place..].find('\n').map_or(text.len(), |n| n + place)]
    };
    let (mut found, mut around) = (HashSet::new(), HashSet::new());
    for place in places {
        let Some(within) = functions.at(*place) else { continue };
        for p in parts.iter().filter(|p| p.key() == within || p.within == within) {
            let here = p.key() == within || line(*place).contains(&format!("{}(", p.name));
            (if here { &mut found } else { &mut around }).insert(p.key());
        }
    }
    // It can be what follows a call that is wrong because of it.
    if found.is_empty() { around } else { found }
}

impl Part {
    /// Has the function take what the arm has, and no `T` or `&[T]` for it. Whether that makes a
    /// difference.
    pub fn keep_references(&mut self) -> bool {
        let other = |g: &Given| {
            let ty = g.ty.as_deref().unwrap_or_default();
            ty.starts_with('&') && (g.uses > g.stars.len() || looked_at(ty) != ty)
                || (g.changed || g.later) && looked_at(&format!("&{ty}")) != format!("&{ty}")
        };
        !std::mem::replace(&mut self.as_is, true) && self.given.iter().any(other)
    }

    /// Has the function take texts that live as long as the program. Whether that makes a difference.
    pub fn outlasts(&mut self) -> bool {
        let text = |g: &Given| g.asked && g.ty.as_ref().is_some_and(|ty| ty.contains("&str"));
        !std::mem::replace(&mut self.lasting, true) && self.given.iter().any(text)
    }

    /// Has the function change what it is given by the name. Whether that is new.
    pub fn changes(&mut self, name: &str) -> bool {
        let given = self.given.iter_mut().find(|g| g.name == name && !g.changed);
        given.map(|g| g.changed = true).is_some()
    }

    /// What [`Functions`] calls the new function.
    pub fn key(&self) -> String {
        let of = self.within.rsplit_once("::").map_or("", |(of, _)| of);
        format!("{of}::{}", self.name)
    }
}

/// `&[T]`, for a list that is only looked at.
fn looked_at(ty: &str) -> String {
    let list = ty.strip_prefix("&Vec<").and_then(|t| t.strip_suffix('>'));
    match list {
        Some(of) => format!("&[{of}]"),
        None if ty == "&String" => "&str".to_string(),
        None => ty.to_string(),
    }
}

fn is_copied(ty: &str, copied: &HashSet<String>) -> bool {
    let inner = ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')).unwrap_or(ty);
    copied.contains(inner) || inner == "&str" || inner == "&'static str"
}

fn braced(body: &str, block: bool) -> String {
    if block { body.to_string() } else { format!("{{\n{body}\n}}") }
}

/// The body with `Ok` around what it gives.
fn fine(body: &str, block: bool, nothing: bool) -> Option<String> {
    if !block {
        return Some(if nothing {
            format!("{{\n{body};\nOk(())\n}}")
        } else {
            format!("{{\nOk({body})\n}}")
        });
    }
    let parsed: syn::Block = syn::parse_str(body).ok()?;
    let inner = body.trim().strip_suffix('}')?;
    match parsed.stmts.last() {
        Some(Stmt::Expr(e, None)) if !nothing => {
            let e = at(e);
            Some(format!("{}Ok({}){}", &body[..e.start], &body[e.clone()], &body[e.end..]))
        }
        Some(Stmt::Expr(_, None)) => Some(format!("{inner};\nOk(())\n}}")),
        _ if nothing => Some(format!("{inner}\nOk(())\n}}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_arm_has_a_function() {
        let much = |what: &str| format!("{what};\n").repeat(LONG / what.len() / 2 + 1);
        let text = format!(
            "enum Step {{ Wait {{ time: i32, name: String }}, Turn(Side), Stop }}
impl Clock {{
fn run(&mut self, step: &Step, log: &mut Log) -> Result<i32, Error> {{
let names = self.names(step);
let left = match step {{
Step::Wait {{ time, name }} => {{
{}
log.say(name, &names)?;
*time + 1
}}
Step::Turn(side) => {{ self.turn(side); 1 }}
Step::Stop => {{
for i in 0..9 {{
if i > 7 {{ break; }}
}}
{}
return Ok(0);
}}
}};
Ok(left)
}}
}}
",
            much("self.at += *time"),
            much("log.stop(self)")
        );
        let parts = parts(&text);
        // What ends the function is not in one of its own, as the value is needed in it.
        assert_eq!(parts.iter().map(Part::key).collect::<Vec<_>>(), ["Clock::run_wait"]);
        let asked = asked(&text, &parts).expect("the types of what a pattern names are not said");
        let place = |question: &str| asked.find(question).expect(question) + "let _: () = ".len();
        let said = [
            (
                place("let _: () = names;"),
                "expected `()`, found `HashMap<i32, String, BuildHasherDefault<FxHasher>>`",
            ),
            (place("let _: () = time;"), "expected `()`, found `&i32`"),
            (place("let _: () = name;"), "expected `()`, found `&String`"),
            (place("let _: () = left;"), "expected `()`, found integer"),
        ];
        let said = said.map(|(at, says)| (at, format!("mismatched types\n{says}")));
        let parts = answered(&text, &asked, parts, &said);
        let new = apart(&text, &parts, &HashSet::new()).expect("there is a long arm");
        let head = "fn run_wait(&mut self, log: &mut Log, names: FxHashMap<i32, String>, time: i32, name: &str) \
                    -> Result<i32, Error> {";
        assert!(new.contains(head), "{new}");
        assert!(
            new.contains("Step::Wait { time, name } => self.run_wait(log, names, *time, name)?,"),
            "{new}"
        );
        assert!(new.contains("self.at += time;\n"), "{new}");
        assert!(new.contains("log.say(name, &names)?;\nOk(time + 1)\n}"), "{new}");
        let place = new.find("self.run_wait(").expect("it is called");
        assert_eq!(against(&new, &parts, &[place]), HashSet::from(["Clock::run_wait".to_string()]));
        assert_eq!(apart(&text, &parts, &HashSet::from(["Clock::run_wait".to_string()])), None);
    }

    #[test]
    fn what_is_tried_has_a_function() {
        let text = "impl Bank {
fn transfer(&mut self, from: &str, amount: i64) {
let limit = self.limit();
let outcome = (|| -> Result<(), Error> {
let source = self.find(from)?;
if amount > limit { return Err(Error::Limit(limit)); }
self.take(source, amount)
})();
if let Err(e) = outcome { println!(\"{from}: {e}\"); }
}
}
fn main() {
let mut bank = Bank::new();
(|| -> Result<(), Error> { bank.open()?; bank.close() })().unwrap();
}
";
        let parts = parts(text);
        assert_eq!(parts.iter().map(Part::key).collect::<Vec<_>>(), ["Bank::try_transfer", "::run"]);
        let asked = asked(text, &parts).expect("the types of locals are not said");
        let place = |question: &str| asked.find(question).expect(question) + "let _: () = ".len();
        let said = [
            (place("let _: () = limit;"), "expected `()`, found `i64`".to_string()),
            (place("let _: () = bank;"), "expected `()`, found `Bank`".to_string()),
        ];
        let mut parts = answered(text, &asked, parts, &said);
        assert!(parts[1].changes("bank"));
        let new = apart(text, &parts, &HashSet::new()).expect("there is something tried");
        assert!(new.contains("if let Err(e) = self.try_transfer(from, amount, limit) {"), "{new}");
        let head = "fn try_transfer(&mut self, from: &str, amount: i64, limit: i64) -> Result<(), Error> {";
        assert!(new.contains(head), "{new}");
        assert!(new.contains("run(&mut bank).unwrap();\n"), "{new}");
        assert!(
            new.contains("fn run(bank: &mut Bank) -> Result<(), Error> { bank.open()?; bank.close() }"),
            "{new}"
        );
    }

    #[test]
    fn the_hasher_of_a_map_is_not_said() {
        let ty = "&HashMap<String, Vec<Rc<dyn Fn(&mut World) -> HashSet<i32, BuildHasherDefault<FxHasher>>>>, BuildHasherDefault<FxHasher>>";
        assert_eq!(hashes(ty), "&FxHashMap<String, Vec<Rc<dyn Fn(&mut World) -> FxHashSet<i32>>>>");
        assert_eq!(written("expected `()`, found closure"), None);
        assert_eq!(written("expected `()`, found `Vec<_>`"), None);
    }
}
