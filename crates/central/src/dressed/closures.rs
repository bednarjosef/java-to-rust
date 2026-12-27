//! What a closure gets is called after what it is, `units.iter().find(|unit| unit.id == id)`, or
//! has one letter where nothing tells. Up to here it is `it`.

use crate::generate::edits::{Edits, at};
use crate::generate::named::is_keyword;
use crate::generate::snake;
use crate::generate::syntax::{arguments, bare, names_in, parsed, renamed};
use crate::unions::singular;
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, ExprClosure, ExprMethodCall, Pat};

/// What such a parameter is called at first.
const ANY: &str = "it";

/// A name with more letters than that says more with its last word alone.
const LONG: usize = 12;

/// Closures in closures: each time, the innermost ones get their names.
const DEEP: usize = 6;

/// The program with names for what its closures get, if it has any without.
pub fn named(text: &str) -> Option<String> {
    let mut now: Option<String> = None;
    for _ in 0..DEEP {
        let text = now.as_deref().unwrap_or(text);
        if !text.contains("it|") {
            break;
        }
        let file = parsed(text)?;
        let mut names = Names { edits: Edits::new(text), looked: HashSet::new(), found: false };
        names.visit_file(&file);
        if !names.found {
            break;
        }
        now = Some(names.edits.rendered(&(0..text.len())));
    }
    now
}

struct Names<'t> {
    edits: Edits<'t>,
    /// Where the closures start that a method gets, which are looked at together with it.
    looked: HashSet<usize>,
    found: bool,
}

/// The name in a pattern such as `it`, `&it` or `&&it`.
fn alone(p: &Pat) -> Option<&syn::PatIdent> {
    match p {
        Pat::Ident(i) if i.subpat.is_none() => Some(i),
        Pat::Reference(r) => alone(&r.pat),
        _ => None,
    }
}

/// The closure's one parameter, if that has no name of its own.
fn unnamed(c: &ExprClosure) -> Option<&syn::PatIdent> {
    let [input] = &c.inputs.iter().collect::<Vec<_>>()[..] else { return None };
    alone(input).filter(|i| i.ident == ANY)
}

struct Others(bool);

impl<'a> Visit<'a> for Others {
    fn visit_expr_closure(&mut self, c: &'a ExprClosure) {
        self.0 |= unnamed(c).is_some();
        visit::visit_expr_closure(self, c);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

impl Names<'_> {
    /// Gives the closure's parameter a name, if there are no others in it that need one first.
    fn name(&mut self, c: &ExprClosure, called: Option<&ExprMethodCall>) {
        let Some(param) = unnamed(c) else { return };
        let mut others = Others(false);
        others.visit_expr(&c.body);
        if others.0 {
            return;
        }
        let mut taken = HashSet::new();
        names_in(c.body.to_token_stream(), &mut taken);
        let mut ways = Vec::new();
        ways.extend(called.and_then(of_what_it_is));
        let letter = if is_text(&c.body) { "s" } else { "x" };
        ways.extend([letter, "x", "item", "value", "y"].map(str::to_string));
        let fits = |name: &&String| !taken.contains(*name) && !is_keyword(name) && *name != ANY;
        let Some(name) = ways.iter().find(fits) else { return };
        self.edits.put(at(&param.ident), name.clone());
        renamed(c.body.to_token_stream(), ANY, name, &mut self.edits);
        self.found = true;
    }
}

impl<'a> Visit<'a> for Names<'_> {
    fn visit_expr_method_call(&mut self, m: &'a ExprMethodCall) {
        for a in &m.args {
            if let Expr::Closure(c) = a {
                self.looked.insert(at(c).start);
                self.name(c, Some(m));
            }
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_closure(&mut self, c: &'a ExprClosure) {
        if !self.looked.contains(&at(c).start) {
            self.name(c, None);
        }
        visit::visit_expr_closure(self, c);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Whether the code asks a name for what only a text has.
fn is_text(body: &Expr) -> bool {
    const ASKED: [&str; 10] = [
        "as_str",
        "chars",
        "ends_with",
        "parse",
        "split",
        "starts_with",
        "strip_prefix",
        "to_lowercase",
        "to_uppercase",
        "trim",
    ];
    struct Asks(bool);
    impl<'a> Visit<'a> for Asks {
        fn visit_expr_method_call(&mut self, m: &'a ExprMethodCall) {
            let own = crate::generate::syntax::is_name(bare(&m.receiver), ANY);
            self.0 |= own && ASKED.contains(&m.method.to_string().as_str());
            visit::visit_expr_method_call(self, m);
        }
    }
    let mut asks = Asks(false);
    asks.visit_expr(body);
    asks.0
}

/// What the closure of a method gets, by what the method is called on.
fn of_what_it_is(m: &ExprMethodCall) -> Option<String> {
    let name = of(&m.receiver, false)?;
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
    let short = match name.rsplit_once('_') {
        Some((_, last)) if name.len() > LONG => last,
        _ => name,
    };
    (!short.is_empty() && !is_keyword(short)).then(|| short.to_string())
}

/// What the value is called, or `each` thing in it.
fn of(e: &Expr, each: bool) -> Option<String> {
    let one = |name: String| match name.as_str() {
        "all" | "list" | "values" if each => Some("item".to_string()),
        // One of a `grid` is not a grid.
        _ if each => Some(singular(&name)).filter(|one| *one != name),
        _ => Some(name),
    };
    match e {
        Expr::Paren(p) => of(&p.expr, each),
        Expr::Reference(r) => of(&r.expr, each),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => of(&u.expr, each),
        Expr::Try(t) => of(&t.expr, each),
        Expr::Index(i) => of(&i.expr, true),
        Expr::Range(_) => Some("i".to_string()),
        Expr::Field(f) => match &f.member {
            syn::Member::Named(name) => one(name.to_string()),
            syn::Member::Unnamed(_) => None,
        },
        Expr::Path(p) => {
            let mut parts = p.path.segments.iter().rev();
            let last = parts.next()?.ident.to_string();
            let all = last == "ALL" && each;
            let name = if all { snake(&parts.next()?.ident.to_string()) } else { last };
            if [ANY, "self"].contains(&name.as_str()) || name.starts_with(char::is_uppercase) {
                return None;
            }
            if all { Some(name) } else { one(name) }
        }
        Expr::MethodCall(m) => {
            let method = m.method.to_string();
            match method.as_str() {
                "as_deref" | "as_deref_mut" | "as_mut" | "as_ref" | "borrow" | "borrow_mut" | "by_ref"
                | "clone" | "cloned" | "copied" | "filter" | "inspect" | "ok" | "or" | "or_else" | "take"
                | "to_vec" | "unwrap" => of(&m.receiver, each),
                "iter" | "iter_mut" | "into_iter" | "drain" | "values" | "values_mut" | "into_values" => {
                    of(&m.receiver, true)
                }
                "chain" | "chunks" | "find" | "first" | "first_mut" | "get" | "get_mut" | "last"
                | "last_mut" | "max" | "min" | "next" | "next_back" | "nth" | "peek" | "peekable" | "pop"
                | "pop_back" | "pop_front" | "remove" | "rev" | "skip" | "skip_while" | "step_by"
                | "take_while" => of(&m.receiver, true),
                "keys" | "into_keys" => Some("key".into()),
                "chars" => Some("c".into()),
                "bytes" => Some("b".into()),
                "lines" => Some("line".into()),
                "split_whitespace" => Some("word".into()),
                "split" | "splitn" | "rsplit" => Some("part".into()),
                "position" | "rposition" => Some("i".into()),
                "strip_prefix" | "strip_suffix" => Some("rest".into()),
                _ => {
                    let name = ["get_", "find_"].iter().find_map(|v| method.strip_prefix(v));
                    name.filter(|n| !n.contains("by_")).and_then(|n| one(n.to_string()))
                }
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_closure_gets_is_called_after_what_it_is_of() {
        let text = "fn f(a: &A, x: Option<i32>) {\n    a.units.iter().any(|it| it.near);\n    x.map(|it| it + 1);\n    a.all.get(3).map(|it| g(x, it));\n    (0..3).filter(|it| it % 2 == 0);\n    println!(\"{}\", a.words.iter().map(|it| it.iter().filter(|it| **it > 0)));\n    Side::ALL.into_iter().find(|it| it.name() == \"a\");\n    h(a.view).is_some_and(|it| it.trim().is_empty());\n    a.grid.iter().all(|it| it.0);\n    let made = |it| A::new(it);\n}\n";
        let new = "fn f(a: &A, x: Option<i32>) {\n    a.units.iter().any(|unit| unit.near);\n    x.map(|x| x + 1);\n    a.all.get(3).map(|item| g(x, item));\n    (0..3).filter(|i| i % 2 == 0);\n    println!(\"{}\", a.words.iter().map(|word| word.iter().filter(|x| **x > 0)));\n    Side::ALL.into_iter().find(|side| side.name() == \"a\");\n    h(a.view).is_some_and(|s| s.trim().is_empty());\n    a.grid.iter().all(|x| x.0);\n    let made = |x| A::new(x);\n}\n";
        assert_eq!(named(text).as_deref(), Some(new));
    }
}
