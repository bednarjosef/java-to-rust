//! The short way to say what the parts of an expression say one by one: `x.unwrap_or(0)` for
//! `if let Some(n) = x { n } else { 0 }`, `else if` for an `else` that holds only an `if`, and
//! `if a && let Some(x) = f()` for `if let Some(x) = if a { f() } else { None }`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, goes_first, is_name, times};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Pat, Stmt};

/// How often what is shorter can make something else shorter.
const ROUNDS: usize = 6;

/// The program with what can be said shorter, but in the functions of `refused`.
pub fn shorter(text: &str, refused: &HashSet<String>) -> Option<String> {
    let mut now = None;
    for _ in 0..ROUNDS {
        let Some(next) = once(now.as_deref().unwrap_or(text), refused) else { break };
        now = Some(next);
    }
    now
}

fn once(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut look = Look { text, lent: HashSet::new(), found: Vec::new() };
    for (of, _, sig, block) in all_functions(&file) {
        if refused.contains(&format!("{of}::{}", sig.ident)) {
            continue;
        }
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
fn only(b: &Block) -> Option<&Expr> {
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
fn some_name(p: &Pat) -> Option<String> {
    let Pat::TupleStruct(t) = p else { return None };
    match t.elems.first() {
        Some(Pat::Ident(name))
            if t.path.is_ident("Some")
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
    const OF: [&str; 9] =
        ["Vec", "String", "VecDeque", "BTreeMap", "BTreeSet", "FxHashMap", "FxHashSet", "HashMap", "HashSet"];
    let Some(Expr::Path(p)) = maker(e) else { return false };
    p.path.segments.first().is_some_and(|s| OF.iter().any(|o| s.ident == o))
}

impl Look<'_> {
    fn at(&self, e: &impl syn::spanned::Spanned) -> &str {
        &self.text[at(e)]
    }

    /// `if let Some(n) = x { n } else { 0 }`: `x.unwrap_or(0)`.
    fn or_else(&self, i: &syn::ExprIf) -> Option<String> {
        let Expr::Let(l) = &*i.cond else { return None };
        let name = some_name(&l.pat)?;
        self.or(&l.expr, &name, only(&i.then_branch)?, only_other(i)?)
    }

    /// `match x { Some(n) => n, None => 0 }`
    fn or_arm(&self, m: &syn::ExprMatch) -> Option<String> {
        let [a, b] = &m.arms[..] else { return None };
        let none = matches!(&b.pat, Pat::Wild(_))
            || matches!(&b.pat, Pat::Ident(i) if i.ident == "None" && i.subpat.is_none());
        if !none || a.guard.is_some() || b.guard.is_some() {
            return None;
        }
        self.or(&m.expr, &some_name(&a.pat)?, &a.body, &b.body)
    }

    fn or(&self, x: &Expr, name: &str, there: &Expr, other: &Expr) -> Option<String> {
        let x = bare(x);
        // What a loan of it gives is a loan.
        let is_lent = matches!(x, Expr::Path(p) if p.path.get_ident().is_none_or(|n| self.lent.contains(&n.to_string())));
        if !is_name(there, name) || !is_atom(x) || is_lent {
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

    /// `let Some(x) = if a { f() } else { None }`, in a condition: `a && let Some(x) = f()`.
    fn chained(&self, l: &syn::ExprLet) -> Option<String> {
        some_name(&l.pat)?;
        let Expr::If(i) = bare(&l.expr) else { return None };
        let value = only(&i.then_branch)?;
        if !is_name(only_other(i)?, "None") || !is_atom(value) {
            return None;
        }
        let test = match &*i.cond {
            Expr::Binary(b) if matches!(b.op, syn::BinOp::Or(_)) => format!("({})", self.at(&*i.cond)),
            c => self.at(c).to_string(),
        };
        Some(format!("{test} && let {} = {}", self.at(&*l.pat), self.at(value)))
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
        let mut uses = Taken { of: self.text, place, found: Vec::new() };
        uses.visit_stmt(next);
        let [found] = &uses.found[..] else { return None };
        // Nothing else has to do with it there.
        let (last, code) = (place.rsplit('.').next()?, next.to_token_stream());
        let last = syn::parse_str::<syn::Ident>(last).ok()?;
        if times(code, &last) != 1 || !goes_first(next, found) {
            return None;
        }
        let made = maker(value).map_or_else(|| format!("|| {}", self.at(value)), |m| self.at(m).to_string());
        let line = usize::from(self.text[at(&pair[0]).end..].starts_with('\n'));
        let gone = at(&pair[0]).start..at(&pair[0]).end + line;
        Some(vec![(gone, String::new()), (found.clone(), format!("{place}.get_or_insert_with({made})"))])
    }
}

/// The places where what is at `place` is taken out to be changed.
struct Taken<'t> {
    of: &'t str,
    place: &'t str,
    found: Vec<At>,
}

impl<'a> Visit<'a> for Taken<'_> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        if m.method == "unwrap"
            && let Expr::MethodCall(way) = &*m.receiver
            && way.method == "as_mut"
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
            Expr::If(i) => self.or_else(i),
            Expr::Match(m) => self.or_arm(m),
            Expr::Let(l) => self.chained(l),
            _ => None,
        };
        if let Some(new) = new {
            self.found.push((at(e), new));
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

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        self.unwrapped(&m.receiver);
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
            if let Some(new) = self.first_made(pair) {
                self.found.extend(new);
                return;
            }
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

    fn short(text: &str) -> Option<String> {
        shorter(text, &HashSet::new())
    }

    #[test]
    fn what_is_missing_has_another_value() {
        let text = "fn f(x: Option<i32>, y: &Option<i32>) -> i32 {\nlet a = if let Some(n) = x { n } else { 0 };\na\n}\n";
        let new = "fn f(x: Option<i32>, y: &Option<i32>) -> i32 {\nlet a = x.unwrap_or(0);\na\n}\n";
        assert_eq!(short(text).as_deref(), Some(new));
        assert_eq!(short(&text.replace("= x ", "= y ")), None);
        assert_eq!(short(&text.replace("{ n }", "{ n + 1 }")), None);
    }

    #[test]
    fn an_else_with_only_an_if_is_an_else_if() {
        let text =
            "fn f(a: bool, b: bool) {\nif a {\ng();\n} else { if b {\nh();\n} else { if a { g() } } }\n}\n";
        let new = "fn f(a: bool, b: bool) {\nif a {\ng();\n} else if b {\nh();\n} else if a { g() }\n}\n";
        assert_eq!(short(text).as_deref(), Some(new));
    }

    #[test]
    fn a_condition_is_not_in_a_condition() {
        let text =
            "fn f(a: bool, b: bool) {\nif let Some(x) = if a || b { find(1) } else { None } {\ng(x);\n}\n}\n";
        let new = "fn f(a: bool, b: bool) {\nif (a || b) && let Some(x) = find(1) {\ng(x);\n}\n}\n";
        assert_eq!(short(text).as_deref(), Some(new));
    }

    #[test]
    fn what_is_made_when_it_is_needed_is_made_there() {
        let text = "fn f(&mut self) {\nif self.names.is_none() {\nself.names = Some(Vec::new());\n}\nself.names.as_mut().unwrap().push(1);\n}\n";
        let new = "fn f(&mut self) {\nself.names.get_or_insert_with(Vec::new).push(1);\n}\n";
        let head = "impl A {\n";
        assert_eq!(short(&format!("{head}{text}}}\n")), Some(format!("{head}{new}}}\n")));
        assert_eq!(short(&format!("{head}{}}}\n", text.replace("push(1)", "push(self.names.len())"))), None);
    }
}
