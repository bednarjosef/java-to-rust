//! The short way to say what the parts of an expression say one by one: `x.unwrap_or(0)` for
//! `if let Some(n) = x { n } else { 0 }`, `else if` for an `else` that holds only an `if`, and
//! `f().expect("no x")` for `let Some(x) = f() else { panic!("no x") };`.

use super::edits::{At, Edits, at};
use super::gathered::calm;
use super::syntax::{all_functions, arguments, bare, goes_first, is_name, parsed, still, times, times_alone};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{BinOp, Block, Expr, Pat, Stmt};

/// How often what is shorter can make something else shorter.
const ROUNDS: usize = 6;

/// The program with what can be said shorter.
pub fn shorter(text: &str) -> Option<String> {
    let mut now = None;
    for _ in 0..ROUNDS {
        let Some(next) = once(now.as_deref().unwrap_or(text)) else { break };
        now = Some(next);
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut look = Look { text, lent: HashSet::new(), found: Vec::new() };
    for (_, _, sig, block) in all_functions(&file) {
        look.lent = sig.inputs.iter().filter_map(lent).collect();
        look.visit_block(block);
    }
    let mut edits = Edits::new(text);
    let any = !look.found.is_empty();
    look.found.into_iter().for_each(|(at, new)| edits.instead(at, new));
    any.then(|| edits.rendered(&(0..text.len())))
}

/// The name of a parameter that is a loan.
fn lent(input: &syn::FnArg) -> Option<String> {
    let syn::FnArg::Typed(t) = input else { return None };
    match (&*t.pat, &*t.ty) {
        (Pat::Ident(name), syn::Type::Reference(_)) => Some(name.ident.to_string()),
        _ => None,
    }
}

struct Look<'t> {
    text: &'t str,
    lent: HashSet<String>,
    found: Vec<(At, String)>,
}

/// The only expression in a block that does nothing else.
pub fn only(b: &Block) -> Option<&Expr> {
    match &b.stmts[..] {
        [Stmt::Expr(e, None)] => Some(e),
        _ => None,
    }
}

/// The only expression of an `else`.
fn only_other(i: &syn::ExprIf) -> Option<&Expr> {
    match &*i.else_branch.as_ref()?.1 {
        Expr::Block(b) if b.label.is_none() && b.attrs.is_empty() => only(&b.block),
        _ => None,
    }
}

/// The name that `Some(name)` gives to what is there.
pub fn some_name(p: &Pat) -> Option<String> {
    one_name(p, "Some")
}

fn one_name(p: &Pat, of: &str) -> Option<String> {
    let Pat::TupleStruct(t) = p else { return None };
    match t.elems.first() {
        Some(Pat::Ident(name))
            if t.path.is_ident(of)
                && t.elems.len() == 1
                && name.by_ref.is_none()
                && name.mutability.is_none()
                && name.subpat.is_none() =>
        {
            Some(name.ident.to_string())
        }
        _ => None,
    }
}

/// Whether a method can be called on the expression as it is written.
fn is_atom(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Path(_)
            | Expr::Field(_)
            | Expr::MethodCall(_)
            | Expr::Call(_)
            | Expr::Index(_)
            | Expr::Macro(_)
            | Expr::Try(_)
    )
}

/// Whether the expression is a place, or a value that is written out.
fn is_plain(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) | Expr::Path(_) => true,
        Expr::Field(f) => is_plain(&f.base),
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_)) && matches!(&*u.expr, Expr::Lit(_)),
        _ => false,
    }
}

/// `Vec::new`, for `Vec::new()` and the like.
fn maker(e: &Expr) -> Option<&Expr> {
    let Expr::Call(c) = e else { return None };
    let Expr::Path(p) = &*c.func else { return None };
    let last = p.path.segments.last()?;
    let makes = c.args.is_empty() && p.path.segments.len() == 2 && last.arguments.is_empty();
    (makes && (last.ident == "new" || last.ident == "default")).then_some(&*c.func)
}

/// Whether it is one of the library's containers or texts with nothing in it.
pub fn is_empty(e: &Expr) -> bool {
    const OF: [&str; 11] = [
        "Vec",
        "String",
        "VecDeque",
        "BTreeMap",
        "BTreeSet",
        "FxHashMap",
        "FxHashSet",
        "HashMap",
        "HashSet",
        "IndexMap",
        "IndexSet",
    ];
    let Some(Expr::Path(p)) = maker(e) else { return false };
    p.path.segments.first().is_some_and(|s| OF.iter().any(|o| s.ident == o))
}

/// The container that can be missing, for one that is used as if there were nothing in it then:
/// `all.get(k)`, for `all.get(k).unwrap_or(&FxHashSet::default())`.
fn or_nothing(e: &Expr) -> Option<&Expr> {
    let Expr::MethodCall(m) = e else { return None };
    let (Expr::MethodCall(from), Some(Expr::Reference(other))) = (&*m.receiver, m.args.first()) else {
        return None;
    };
    let nothing = matches!(&*other.expr, Expr::Array(a) if a.elems.is_empty()) || is_empty(&other.expr);
    if m.method != "unwrap_or" || !nothing || is_text(&other.expr) {
        return None;
    }
    let slice = |e: &Expr| matches!(e, Expr::Path(p) if p.to_token_stream().to_string() == "Vec :: as_slice");
    match from.method.to_string().as_str() {
        "map" if from.args.first().is_some_and(slice) => Some(&from.receiver),
        "get" | "as_deref" | "as_ref" => Some(&m.receiver),
        _ => None,
    }
}

/// `String::new()`
fn is_text(e: &Expr) -> bool {
    maker(e).is_some_and(|m| m.to_token_stream().to_string().starts_with("String"))
}

impl Look<'_> {
    fn at(&self, e: &(impl syn::spanned::Spanned + 'static)) -> &str {
        &self.text[at(e)]
    }

    /// `if let Some(n) = x { n } else { 0 }`: `x.unwrap_or(0)`.
    fn or_else(&self, i: &syn::ExprIf) -> Option<String> {
        let Expr::Let(l) = &*i.cond else { return None };
        let name = some_name(&l.pat)?;
        self.or(&l.expr, &name, only(&i.then_branch)?, only_other(i)?)
    }

    /// `if x.is_none() { None } else { x }`: `x`.
    fn same(&self, i: &syn::ExprIf) -> Option<String> {
        let Expr::MethodCall(test) = &*i.cond else { return None };
        let place = self.at(&*test.receiver);
        let (nothing, there) = match test.method.to_string().as_str() {
            "is_none" => (only(&i.then_branch)?, only_other(i)?),
            "is_some" => (only_other(i)?, only(&i.then_branch)?),
            _ => return None,
        };
        let is = is_steady(&test.receiver) && is_name(nothing, "None") && self.at(there) == place;
        is.then(|| place.to_string())
    }

    /// `match x { Some(n) => n, None => 0 }`
    fn or_arm(&self, m: &syn::ExprMatch) -> Option<String> {
        let [a, b] = &m.arms[..] else { return None };
        let none = matches!(&b.pat, Pat::Wild(_))
            || matches!(&b.pat, Pat::Ident(i) if i.ident == "None" && i.subpat.is_none());
        if a.guard.is_some() || b.guard.is_some() {
            return None;
        }
        let unasked = matches!(&b.pat, Pat::TupleStruct(p) if p.path.is_ident("Err")
            && matches!(p.elems.first(), Some(Pat::Wild(_))));
        let failure = if unasked { Some("_".to_string()) } else { one_name(&b.pat, "Err") };
        if let (Some(value), Some(failure)) = (one_name(&a.pat, "Ok"), failure)
            && is_name(&a.body, &value)
            && !matches!(&*b.body, Expr::Block(_) | Expr::Match(_) | Expr::If(_))
            && calm(&b.body)
            && is_atom(&m.expr)
            && !self.is_lent(&m.expr)
        {
            let (x, other) = (self.at(&*m.expr), self.at(&*b.body));
            return Some(if unasked && still(&b.body) {
                format!("{x}.unwrap_or({other})")
            } else {
                format!("{x}.unwrap_or_else(|{failure}| {other})")
            });
        }
        if !none {
            return None;
        }
        self.or(&m.expr, &some_name(&a.pat)?, &a.body, &b.body)
    }

    fn or(&self, x: &Expr, name: &str, there: &Expr, other: &Expr) -> Option<String> {
        let x = bare(x);
        // What a loan of it gives is a loan.
        if !is_name(there, name) || !is_atom(x) || self.is_lent(x) {
            return None;
        }
        let x = self.at(x);
        if is_empty(other) {
            Some(format!("{x}.unwrap_or_default()"))
        } else if is_plain(other) && !is_name(other, "None") {
            Some(format!("{x}.unwrap_or({})", self.at(other)))
        } else {
            None
        }
    }

    /// `let Some(x) = f() else { panic!("no x") };`: `let x = f().expect("no x");`.
    fn expected(&self, l: &syn::Local) -> Option<Vec<(At, String)>> {
        let init = l.init.as_ref()?;
        let (_, other) = init.diverge.as_ref()?;
        let name = some_name(&l.pat)?;
        let Expr::Block(b) = &**other else { return None };
        let failure = match &b.block.stmts[..] {
            [Stmt::Macro(m)] => &m.mac,
            [Stmt::Expr(Expr::Macro(m), _)] => &m.mac,
            _ => return None,
        };
        let said = failure.tokens.to_string();
        let plain = said.starts_with('"') && said.ends_with('"') && !said.contains(['{', '}']);
        if !failure.path.is_ident("panic") || !plain || syn::parse_str::<syn::LitStr>(&said).is_err() {
            return None;
        }
        let x = match &*init.expr {
            Expr::Reference(r)
                if r.mutability.is_none() && matches!(&*r.expr, Expr::Path(_) | Expr::Field(_)) =>
            {
                format!("{}.as_ref()", self.at(&*r.expr))
            }
            x if is_atom(x) && !self.is_lent(x) => self.at(x).to_string(),
            _ => return None,
        };
        Some(vec![
            (at(&l.pat), name),
            (at(&*init.expr).start..at(&**other).end, format!("{x}.expect({said})")),
        ])
    }

    /// `let v = if let Ok(v) = f() { v } else { return None };`: `let Ok(v) = f() else { return None };`.
    fn or_leave(&self, name: &str, value: &Expr) -> Option<String> {
        let (pat, from, there, other) = match value {
            Expr::If(i) => {
                let Expr::Let(l) = &*i.cond else { return None };
                let Expr::Block(other) = &*i.else_branch.as_ref()?.1 else { return None };
                let plain = other.label.is_none() && other.attrs.is_empty();
                (&*l.pat, &*l.expr, only(&i.then_branch)?, plain.then_some(&other.block)?)
            }
            Expr::Match(m) => {
                let [a, b] = &m.arms[..] else { return None };
                let Expr::Block(other) = &*b.body else { return None };
                let plain = a.guard.is_none() && b.guard.is_none() && names(&b.pat).is_empty();
                (&a.pat, &*m.expr, &*a.body, plain.then_some(&other.block)?)
            }
            _ => return None,
        };
        let [one] = names(pat)[..] else { return None };
        let is = matches!(pat, Pat::TupleStruct(_))
            && one.by_ref.is_none()
            && one.mutability.is_none()
            && one.subpat.is_none()
            && is_name(there, &one.ident.to_string())
            && matches!(
                from,
                Expr::Path(_) | Expr::Field(_) | Expr::MethodCall(_) | Expr::Call(_) | Expr::Index(_)
            )
            && super::outright::leaves(other);
        let (all, own) = (at(pat), at(&one.ident));
        let (before, after) = (&self.text[all.start..own.start], &self.text[own.end..all.end]);
        is.then(|| format!("let {before}{name}{after} = {} else {};", self.at(from), self.at(other)))
    }

    /// Whether what is in it can only be lent, as far as its name tells.
    fn is_lent(&self, x: &Expr) -> bool {
        matches!(x, Expr::Path(p) if p.path.get_ident().is_none_or(|n| self.lent.contains(&n.to_string())))
    }

    /// `let x = self.next; self.next = None;`: `let x = self.next.take();`.
    fn taken(&self, pair: &[Stmt]) -> Option<Vec<(At, String)>> {
        let [Stmt::Local(l), next] = pair else { return None };
        let (init, a) = (l.init.as_ref()?, given(next)?);
        let place = match &*init.expr {
            Expr::MethodCall(m) if m.method == "clone" => &m.receiver,
            e => e,
        };
        let is = matches!(&l.pat, Pat::Ident(p) if p.by_ref.is_none())
            && init.diverge.is_none()
            && is_name(&a.right, "None")
            && matches!(place, Expr::Path(_) | Expr::Field(_))
            && self.at(place) == self.at(&*a.left);
        let from = at(&*init.expr).start;
        is.then(|| vec![(from..at(next).end, format!("{}.take();", self.at(place)))])
    }

    /// `let mut x = f(); if x.is_none() { x = g(); }`: `let mut x = f().or_else(|| g());`.
    fn or_other(&self, pair: &[Stmt]) -> Option<Vec<(At, String)>> {
        let [Stmt::Local(l), Stmt::Expr(Expr::If(i), _)] = pair else { return None };
        let (init, Pat::Ident(name)) = (l.init.as_ref()?, &l.pat) else { return None };
        let ([set], Expr::MethodCall(test), None) = (&i.then_branch.stmts[..], &*i.cond, &i.else_branch)
        else {
            return None;
        };
        let (a, own) = (given(set)?, name.ident.to_string());
        let is = init.diverge.is_none()
            && test.method == "is_none"
            && is_name(&test.receiver, &own)
            && is_name(&a.left, &own)
            && matches!(&*init.expr, Expr::MethodCall(_) | Expr::Call(_))
            && matches!(&*a.right, Expr::MethodCall(_))
            && times(a.right.to_token_stream(), &name.ident) == 0
            && fits_closure(&a.right);
        let code = || format!(".or_else(|| {});", self.at(&*a.right));
        is.then(|| vec![(at(&*init.expr).end..at(&pair[1]).end, code())])
    }

    /// `if x.done.is_some() { x.done.clone().unwrap()(y); }`: `if let Some(done) = x.done.clone() { done(y); }`.
    fn present(&self, i: &syn::ExprIf) -> Option<Vec<(At, String)>> {
        let Expr::MethodCall(test) = &*i.cond else { return None };
        if test.method != "is_some" || !is_steady(&test.receiver) {
            return None;
        }
        if let Some(new) = self.named_there(i, &test.receiver) {
            return Some(new);
        }
        let Expr::Field(f) = &*test.receiver else { return None };
        let syn::Member::Named(name) = &f.member else { return None };
        let place = self.at(&*test.receiver);
        let mut uses = Taken { of: self.text, place, by: &["clone"], found: Vec::new() };
        uses.visit_stmt(i.then_branch.stmts.first()?);
        let [found] = &uses.found[..] else { return None };
        let block = &i.then_branch;
        let all = self.text[at(block)].matches(place).count();
        if all != 1 || times_alone(block.to_token_stream(), name) > 0 {
            return None;
        }
        let name = name.to_string().trim_end_matches('_').to_string();
        let name = syn::parse_str::<syn::Ident>(&name).ok()?;
        Some(vec![
            (at(&*i.cond), format!("let Some({name}) = {place}.clone()")),
            (found.clone(), name.to_string()),
        ])
    }

    /// `if x.done.is_some() { let done = x.done.take().unwrap(); .. }`: `if let Some(done) = x.done.take() { .. }`.
    fn named_there(&self, i: &syn::ExprIf, place: &Expr) -> Option<Vec<(At, String)>> {
        let first @ Stmt::Local(l) = i.then_branch.stmts.first()? else { return None };
        let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
        let (Pat::Ident(name), Expr::MethodCall(unwrap)) = (&l.pat, &*init.expr) else { return None };
        let of = match &*unwrap.receiver {
            Expr::MethodCall(m)
                if m.args.is_empty()
                    && ["take", "clone", "as_ref", "as_mut", "as_deref", "as_deref_mut"]
                        .iter()
                        .any(|n| m.method == n) =>
            {
                &*m.receiver
            }
            e => e,
        };
        (unwrap.method == "unwrap" && self.at(of) == self.at(place)).then(|| {
            let test = format!("let Some({}) = {}", self.at(name), self.at(&*unwrap.receiver));
            vec![(at(&*i.cond), test), (at(first), String::new())]
        })
    }

    /// `if x.is_none() { x = Some(Vec::new()); } x.as_mut().unwrap().push(1);`:
    /// `x.get_or_insert_with(Vec::new).push(1);`.
    fn first_made(&self, pair: &[Stmt]) -> Option<Vec<(At, String)>> {
        let [Stmt::Expr(Expr::If(i), _), next] = pair else { return None };
        let [Stmt::Expr(Expr::Assign(a), _)] = &i.then_branch.stmts[..] else { return None };
        let (Expr::MethodCall(test), Expr::Call(some), None) = (&*i.cond, &*a.right, &i.else_branch) else {
            return None;
        };
        let place = self.at(&*test.receiver);
        if test.method != "is_none"
            || place != self.at(&*a.left)
            || !matches!(&*test.receiver, Expr::Path(_) | Expr::Field(_))
            || !is_name(&some.func, "Some")
        {
            return None;
        }
        let value = some.args.first()?;
        let mut uses = Taken { of: self.text, place, by: &["as_mut", "as_ref"], found: Vec::new() };
        uses.visit_stmt(next);
        let [found] = &uses.found[..] else { return None };
        // Nothing else has to do with it there.
        let (last, code) = (place.rsplit('.').next()?, next.to_token_stream());
        let last = syn::parse_str::<syn::Ident>(last).ok()?;
        // `let names = self.names.as_mut().unwrap();`
        let named =
            matches!(next, Stmt::Local(syn::Local { pat: Pat::Ident(name), .. }) if name.ident == last);
        if times(code, &last) != 1 + usize::from(named) || !goes_first(next, found) {
            return None;
        }
        let made = maker(value).map_or_else(|| format!("|| {}", self.at(value)), |m| self.at(m).to_string());
        let line = usize::from(self.text[at(&pair[0]).end..].starts_with('\n'));
        let gone = at(&pair[0]).start..at(&pair[0]).end + line;
        Some(vec![(gone, String::new()), (found.clone(), format!("{place}.get_or_insert_with({made})"))])
    }
}

/// The names that a pattern gives.
fn names(p: &Pat) -> Vec<&syn::PatIdent> {
    struct Names<'a>(Vec<&'a syn::PatIdent>);
    impl<'a> Visit<'a> for Names<'a> {
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            // `None` is no name.
            if p.subpat.is_some() || p.ident.to_string().starts_with(char::is_lowercase) {
                self.0.push(p);
            }
            visit::visit_pat_ident(self, p);
        }
    }
    let mut found = Names(Vec::new());
    found.visit_pat(p);
    found.0
}

/// What a statement gives a place.
fn given(s: &Stmt) -> Option<&syn::ExprAssign> {
    match s {
        Stmt::Expr(Expr::Assign(a), Some(_)) => Some(a),
        _ => None,
    }
}

/// Whether a closure can work out the expression: nothing in it leaves the function.
pub fn fits_closure(e: &Expr) -> bool {
    struct Leaves(bool);
    impl<'a> Visit<'a> for Leaves {
        fn visit_expr(&mut self, e: &'a Expr) {
            self.0 |= matches!(
                e,
                Expr::Try(_) | Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) | Expr::Macro(_)
            );
            visit::visit_expr(self, e);
        }
    }
    let mut leaves = Leaves(false);
    leaves.visit_expr(e);
    !leaves.0
}

/// Whether the pattern is the name, for a value of its own.
fn is_named(p: &Pat, name: &syn::Ident) -> bool {
    match p {
        Pat::Ident(p) => p.ident == *name && p.by_ref.is_none(),
        Pat::Type(t) => is_named(&t.pat, name),
        _ => false,
    }
}

/// `found.map(|part| part.as_str())`
fn is_shown(m: &syn::ExprMethodCall) -> bool {
    m.method == "map"
        && matches!(m.args.first(), Some(Expr::Closure(c))
            if matches!((&*c.body, c.inputs.first()), (Expr::MethodCall(text), Some(Pat::Ident(p)))
                if text.method == "as_str" && is_name(&text.receiver, &p.ident.to_string())))
}

/// `at` for `at.map_or(-1, |i| i as i32)`: nothing is less than the first position, as -1 is.
fn position(e: &Expr) -> Option<&Expr> {
    let Expr::MethodCall(m) = bare(e) else { return None };
    let [none, Expr::Closure(c)] = &m.args.iter().collect::<Vec<_>>()[..] else { return None };
    let none = none.to_token_stream().to_string().replace(' ', "") == "-1";
    let (Pat::Ident(i), Expr::Cast(cast)) = (c.inputs.first()?, &*c.body) else { return None };
    let kept = is_name(&cast.expr, &i.ident.to_string()) && c.inputs.len() == 1;
    (m.method == "map_or" && none && kept).then_some(&*m.receiver)
}

/// Whether the pattern is for numbers from 0 on, whatever their type.
fn is_count(p: &Pat) -> bool {
    match p {
        Pat::Wild(_) => true,
        Pat::Lit(l) => matches!(l.lit, syn::Lit::Int(_)),
        Pat::Or(o) => o.cases.iter().all(is_count),
        _ => false,
    }
}

/// Whether the expression is a place that is the same each time.
pub fn is_steady(e: &Expr) -> bool {
    match e {
        Expr::Path(_) | Expr::Lit(_) => true,
        Expr::Field(f) => is_steady(&f.base),
        Expr::Index(i) => is_steady(&i.expr) && is_steady(&i.index),
        _ => false,
    }
}

/// The places where the program asks for what is at `place`.
struct Taken<'t> {
    of: &'t str,
    place: &'t str,
    /// The methods that lead to it.
    by: &'t [&'t str],
    found: Vec<At>,
}

impl<'a> Visit<'a> for Taken<'_> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        if m.method == "unwrap"
            && let Expr::MethodCall(way) = &*m.receiver
            && self.by.iter().any(|by| way.method == by)
            && &self.of[at(&*way.receiver)] == self.place
        {
            self.found.push(at(m));
            return;
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let new = match e {
            Expr::If(i) => self.or_else(i).or_else(|| self.same(i)),
            Expr::Match(m) => self.or_arm(m),
            _ => None,
        };
        if let Some(new) = new {
            self.found.push((at(e), new));
            return;
        }
        // `match text.len() as i32 { 0 => .. }`
        if let Expr::Match(m) = e
            && let Expr::Cast(c) = &*m.expr
            && matches!(&*c.expr, Expr::MethodCall(m) if m.method == "len" && m.args.is_empty())
            && m.arms.iter().all(|a| is_count(&a.pat))
        {
            self.found.push((at(c), self.at(&*c.expr).to_string()));
        }
        // `a.map_or(-1, |i| i as i32) < b.map_or(-1, |i| i as i32)`
        if let Expr::Binary(b) = e
            && matches!(
                b.op,
                BinOp::Lt(_) | BinOp::Le(_) | BinOp::Gt(_) | BinOp::Ge(_) | BinOp::Eq(_) | BinOp::Ne(_)
            )
            && let (Some(l), Some(r)) = (position(&b.left), position(&b.right))
        {
            self.found.push((at(&*b.left), self.at(l).to_string()));
            self.found.push((at(&*b.right), self.at(r).to_string()));
            return;
        }
        // `for x in all.get(k).unwrap_or(&Vec::new())`
        let (all, whole) = match e {
            Expr::ForLoop(f) => (&*f.expr, at(&*f.expr)),
            Expr::MethodCall(m) if m.method == "iter" || m.method == "into_iter" => (&*m.receiver, at(m)),
            _ => (e, 0..0),
        };
        if !whole.is_empty()
            && let Some(there) = or_nothing(all)
        {
            self.found.push((whole, format!("{}.into_iter().flatten()", self.at(there))));
            if let Expr::ForLoop(f) = e {
                self.visit_block(&f.body);
            }
            return;
        }
        if let Expr::If(i) = e
            && let Some(new) = self.present(i)
        {
            self.found.extend(new);
            return;
        }
        if let Expr::If(i) = e
            && let Some((_, other)) = &i.else_branch
            && let Expr::Block(b) = &**other
            && let Some(inner @ Expr::If(_)) = only_other(i)
        {
            let (all, inner) = (at(&b.block), at(inner));
            self.found.push((all.start..inner.start, String::new()));
            self.found.push((inner.end..all.end, String::new()));
        }
        visit::visit_expr(self, e);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        // `None => { println!("nothing") }`
        if let Expr::Block(b) = &*a.body
            && b.label.is_none()
            && let [Stmt::Expr(inner @ Expr::Macro(m), None)] = &b.block.stmts[..]
            && !m.mac.path.is_ident("matches")
        {
            let comma = if a.comma.is_none() { "," } else { "" };
            self.found.push((at(b), format!("{}{comma}", self.at(inner))));
            return;
        }
        visit::visit_arm(self, a);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        // `let mut sorted: Vec<_> = words.clone();`
        if let Pat::Type(t) = &l.pat
            && self.at(&*t.ty) == "Vec<_>"
            && let Some(init) = &l.init
            && let Expr::MethodCall(m) = &*init.expr
            && (m.method == "clone" || m.method == "to_vec")
        {
            self.found.push((at(t), self.at(&*t.pat).to_string()));
        }
        if let Pat::Ident(name) = &l.pat
            && let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none())
            && l.attrs.is_empty()
            && let Some(new) = self.or_leave(self.at(name), &init.expr)
        {
            self.found.push((at(l), new));
            return;
        }
        match self.expected(l) {
            Some(new) => self.found.extend(new),
            None => visit::visit_local(self, l),
        }
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        // `last: (all.len() - 1)`
        if let Expr::Paren(p) = &f.expr {
            self.found.push((at(p), self.at(&*p.expr).to_string()));
        }
        visit::visit_field_value(self, f);
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        self.unwrapped(&m.receiver);
        if let Expr::MethodCall(shown) = &*m.receiver
            && is_shown(shown)
            && m.args.is_empty()
        {
            // `found.get(1).map(|part| part.as_str()).is_some()`
            if m.method == "is_some" || m.method == "is_none" {
                self.found.push((at(&*shown.receiver).end..at(shown).end, String::new()));
            }
            // `found.get(1).map(|part| part.as_str()).unwrap()`: `&found[1]`
            if m.method == "unwrap"
                && let Expr::MethodCall(get) = &*shown.receiver
                && get.method == "get"
                && let Some(part @ Expr::Lit(_)) = get.args.first()
                && matches!(&*get.receiver, Expr::Path(_))
            {
                self.found.push((at(m), format!("&{}[{}]", self.at(&*get.receiver), self.at(part))));
                return;
            }
        }
        // `letters[..letters.len()].iter()`
        if let Expr::Index(i) = &*m.receiver
            && let Expr::Range(r) = &*i.index
            && r.start.is_none()
            && matches!(r.limits, syn::RangeLimits::HalfOpen(_))
            && let Some(Expr::MethodCall(len)) = r.end.as_deref()
            && len.method == "len"
            && is_steady(&i.expr)
            && self.at(&*len.receiver) == self.at(&*i.expr)
        {
            self.found.push((at(&*i.expr).end..at(i).end, String::new()));
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_index(&mut self, i: &'a syn::ExprIndex) {
        self.unwrapped(&i.expr);
        // `(&text)[0..n]`
        if let Expr::Paren(p) = &*i.expr
            && let Expr::Reference(r) = &*p.expr
            && r.mutability.is_none()
            && matches!(&*r.expr, Expr::Path(_) | Expr::Field(_))
        {
            self.found.push((at(p), self.at(&*r.expr).to_string()));
        }
        if let Expr::Range(r) = &*i.index
            && let (Some(from), Some(_)) = (&r.start, &r.end)
            && matches!(&**from, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Int(n) if n.base10_digits() == "0"))
        {
            self.found.push((at(&**from), String::new()));
        }
        visit::visit_expr_index(self, i);
    }

    fn visit_block(&mut self, b: &'a Block) {
        for pair in b.stmts.windows(2) {
            if let Some(new) =
                self.first_made(pair).or_else(|| self.taken(pair)).or_else(|| self.or_other(pair))
            {
                self.found.extend(new);
                return;
            }
        }
        // `let x = f(); x`
        if let [.., Stmt::Local(l), Stmt::Expr(last, None)] = &b.stmts[..]
            && let Pat::Ident(name) = &l.pat
            && let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none())
            && l.attrs.is_empty()
            && is_name(last, &name.ident.to_string())
            && is_atom(&init.expr)
        {
            self.found.push((at(l).start..at(&*init.expr).start, String::new()));
            self.found.push((at(&*init.expr).end..at(last).end, String::new()));
        }
        // `x = f(); x`, where nothing else ever sees what `x` gets.
        if let [before @ .., Stmt::Expr(Expr::Assign(a), Some(_)), Stmt::Expr(last, None)] = &b.stmts[..]
            && let Expr::Path(p) = &*a.left
            && let Some(name) = p.path.get_ident()
            && is_name(last, &name.to_string())
            && before.iter().any(|s| matches!(s, Stmt::Local(l) if is_named(&l.pat, name)))
        {
            self.found.push((at(a).start..at(&*a.right).start, String::new()));
            self.found.push((at(&*a.right).end..at(last).end, String::new()));
        }
        // `Some(if let Ok(v) = f() { v } else { return None })`
        if let Some(Stmt::Expr(Expr::Call(some), None)) = b.stmts.last()
            && matches!(&*some.func, Expr::Path(p) if p.path.is_ident("Some") || p.path.is_ident("Ok"))
            && let [value @ (Expr::If(_) | Expr::Match(_))] = &some.args.iter().collect::<Vec<_>>()[..]
            && let Some(new) = self.or_leave("value", value)
        {
            self.found.push((at(some), format!("{new}\n{}(value)", self.at(&*some.func))));
        }
        for s in &b.stmts {
            // `found.is_some();`
            if let Stmt::Expr(Expr::MethodCall(m), Some(_)) = s
                && ["is_some", "is_none", "is_ok", "is_err"].iter().any(|t| m.method == t)
            {
                self.found.push((at(&*m.receiver).end..at(m).end, String::new()));
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

impl Look<'_> {
    /// `(a.b()).c()`: the parentheses hold nothing together.
    fn unwrapped(&mut self, e: &Expr) {
        if let Expr::Paren(p) = e
            && is_atom(&p.expr)
        {
            let (all, inner) = (at(p), at(&*p.expr));
            self.found.push((all.start..inner.start, String::new()));
            self.found.push((inner.end..all.end, String::new()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_has_another_value() {
        let text = "fn f(x: Option<i32>, y: &Option<i32>) -> i32 {\nlet a = if let Some(n) = x { n } else { 0 };\na + 1\n}\n";
        let new = "fn f(x: Option<i32>, y: &Option<i32>) -> i32 {\nlet a = x.unwrap_or(0);\na + 1\n}\n";
        assert_eq!(shorter(text).as_deref(), Some(new));
        assert_eq!(shorter(&text.replace("= x ", "= y ")), None);
        assert_eq!(shorter(&text.replace("{ n }", "{ n + 1 }")), None);
    }

    #[test]
    fn what_can_be_missing_is_walked_as_it_is() {
        let text = "fn f(&self) -> i32 {\nfor x in self.all.get(1).unwrap_or(&Vec::new()) {\ng(x);\n}\n\
                    self.all.get(2).map(Vec::as_slice).unwrap_or(&[]).iter().sum()\n}\n";
        let new = "fn f(&self) -> i32 {\nfor x in self.all.get(1).into_iter().flatten() {\ng(x);\n}\n\
                   self.all.get(2).into_iter().flatten().sum()\n}\n";
        let whole = |f: &str| format!("impl A {{\n{f}}}\n");
        assert_eq!(shorter(&whole(text)), Some(whole(new)));
    }

    #[test]
    fn what_has_to_be_there_is_expected() {
        let text = "fn f(&self) -> i32 {\nlet Some(x) = self.next() else {\npanic!(\"no more\");\n};\nx\n}\n";
        let new = "fn f(&self) -> i32 {\nself.next().expect(\"no more\")\n}\n";
        let whole = |f: &str| format!("impl A {{\n{f}}}\n");
        assert_eq!(shorter(&whole(text)), Some(whole(new)));
        assert_eq!(shorter(&whole(&text.replace("no more", "no {y}"))), None);
    }

    #[test]
    fn what_is_given_at_the_end_has_no_name() {
        let whole = |f: &str| format!("fn f(a: &[i32]) -> String {{\nlet mut s = g(a);\n{f}\n}}\n");
        assert_eq!(
            shorter(&whole("s = s.chars().rev().collect();\ns")),
            Some(whole("s.chars().rev().collect()"))
        );
        let position = |x: &str| format!("a.iter().position(|i| *i == {x})");
        let number = |x: &str| format!("{}.map_or(-1, |i| i as i32)", position(x));
        assert_eq!(
            shorter(&whole(&format!("h({} < {})", number("1"), number("2")))),
            Some(whole(&format!("h({} < {})", position("1"), position("2"))))
        );
    }

    #[test]
    fn what_is_there_has_a_name() {
        let whole = |f: &str| format!("fn f(&mut self) {{\n{f}\n}}\n");
        let text =
            whole("if self.text.is_some() {\nlet text = self.text.take().unwrap();\nself.give(text);\n}");
        let new = whole("if let Some(text) = self.text.take() {\n\nself.give(text);\n}");
        assert_eq!(shorter(&text), Some(new));
        assert_eq!(shorter(&text.replace("= self.text.", "= self.other.")), None);
    }

    #[test]
    fn parts_that_a_pattern_finds() {
        let whole = |f: &str| format!("fn f(found: Captures, all: &[char]) {{\n{f}\n}}\n");
        let part = "found.get(1).map(|part| part.as_str())";
        let new = whole("g(found.get(1).is_some(), &found[1], all.iter())");
        let text = whole(&format!("g({part}.is_some(), {part}.unwrap(), all[..all.len()].iter())"));
        assert_eq!(shorter(&text), Some(new));
    }

    #[test]
    fn what_fails_has_another_value() {
        let text = "fn f(x: Result<i32, E>) -> i32 {\nmatch x { Ok(n) => n, Err(e) => e.code(3) }\n}\n";
        let new = "fn f(x: Result<i32, E>) -> i32 {\nx.unwrap_or_else(|e| e.code(3))\n}\n";
        assert_eq!(shorter(text).as_deref(), Some(new));
        assert_eq!(shorter(&text.replace("e.code(3)", "return 3")), None);
    }

    #[test]
    fn what_leaves_where_nothing_is_there_says_so() {
        let whole = |f: &str| format!("fn f(x: Result<i32, E>) -> Option<i32> {{\n{f}\n}}\n");
        let text = whole("let a = if let Ok(n) = x { n } else { return None; };\nSome(a + 1)");
        assert_eq!(shorter(&text), Some(whole("let Ok(a) = x else { return None; };\nSome(a + 1)")));
        assert_eq!(shorter(&text.replace("{ n }", "{ n + 1 }")), None);
        assert_eq!(shorter(&text.replace("return None;", "0")), None);
        let text = whole("Some(match x { Ok(n) => n, Err(_) => { return None; } })");
        assert_eq!(shorter(&text), Some(whole("let Ok(value) = x else { return None; };\nSome(value)")));
        assert_eq!(shorter(&text.replace("Err(_)", "Err(e)")), None);
    }

    #[test]
    fn what_is_taken_is_taken_at_once() {
        let whole = |f: &str| format!("fn f(q: &mut Q) {{\n{f}\ng(x);\n}}\n");
        let text = whole("let mut x = q.next;\nq.next = None;\nif x.is_none() {\nx = q.more(1);\n}");
        assert_eq!(shorter(&text), Some(whole("let mut x = q.next.take().or_else(|| q.more(1));")));
        assert_eq!(
            shorter(&text.replace("(1)", "(1)?")),
            Some(whole("let mut x = q.next.take();\nif x.is_none() {\nx = q.more(1)?;\n}"))
        );
    }

    #[test]
    fn an_else_with_only_an_if_is_an_else_if() {
        let text =
            "fn f(a: bool, b: bool) {\nif a {\ng();\n} else { if b {\nh();\n} else { if a { g() } } }\n}\n";
        let new = "fn f(a: bool, b: bool) {\nif a {\ng();\n} else if b {\nh();\n} else if a { g() }\n}\n";
        assert_eq!(shorter(text).as_deref(), Some(new));
    }

    #[test]
    fn a_function_that_can_be_missing_is_called_if_it_is_there() {
        let text = "fn f(&mut self, t: usize) {\nif self.states[t].on_done.is_some() {\nself.states[t].on_done.clone().unwrap()(t, self);\n}\n}\n";
        let new = "fn f(&mut self, t: usize) {\nif let Some(on_done) = self.states[t].on_done.clone() {\non_done(t, self);\n}\n}\n";
        assert_eq!(shorter(text).as_deref(), Some(new));
        assert_eq!(shorter(&text.replace("(t, self)", "(on_done, self)")), None);
    }

    #[test]
    fn what_is_made_when_it_is_needed_is_made_there() {
        let text = "fn f(&mut self) {\nif self.names.is_none() {\nself.names = Some(Vec::new());\n}\nself.names.as_mut().unwrap().push(1);\n}\n";
        let new = "fn f(&mut self) {\nself.names.get_or_insert_with(Vec::new).push(1);\n}\n";
        let head = "impl A {\n";
        assert_eq!(shorter(&format!("{head}{text}}}\n")), Some(format!("{head}{new}}}\n")));
        assert_eq!(
            shorter(&format!("{head}{}}}\n", text.replace("push(1)", "push(self.names.len())"))),
            None
        );
        let text = "fn f(&mut self) -> &T {\nif self.t.is_none() {\nself.t = Some(T::of(1));\n}\nlet t = self.t.as_ref().unwrap();\nt\n}\n";
        let new = "fn f(&mut self) -> &T {\nself.t.get_or_insert_with(|| T::of(1))\n}\n";
        assert_eq!(shorter(&format!("{head}{text}}}\n")), Some(format!("{head}{new}}}\n")));
    }
}
