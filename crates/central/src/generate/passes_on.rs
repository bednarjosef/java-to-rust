//! Who calls a function that only passes on what it gets asks the one that does the work:
//! `cells.len()` for `count(&cells)` with `fn count(cells: &[Cell]) -> usize { cells.len() }`, and
//! `find(text, mark, 0)` for `search(text, mark, 0)`, if that calls `find` with the same three. One that
//! only makes something empty says no more than `Vec::new()` does.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, bare, is_name, parsed};
use crate::visit::{self, Visit};
use hashbrown::HashMap;
use syn::{Expr, Pat, Stmt};

/// How often a function that is only passed on to can be one itself.
const ROUNDS: usize = 5;

/// Questions of the library that say what they ask as well as any name.
const PLAIN: [&str; 7] = ["len", "is_empty", "to_vec", "clone", "to_string", "is_none", "is_some"];

/// The program whose functions ask the ones that do the work. The others nobody calls any more.
pub fn passed_on(text: &str) -> Option<String> {
    let mut out: Option<String> = None;
    for _ in 0..ROUNDS {
        let Some(new) = once(out.as_deref().unwrap_or(text)) else { break };
        out = Some(new);
    }
    out
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut names: HashMap<String, usize> = HashMap::new();
    for (_, _, sig, _) in all_functions(&file) {
        *names.entry(sig.ident.to_string()).or_default() += 1;
    }
    let mut short: HashMap<String, Short> = HashMap::new();
    for item in &file.items {
        if let syn::Item::Fn(f) = item
            && names[&f.sig.ident.to_string()] == 1
            && let Some(one) = Short::of(text, &f.sig, &f.block)
        {
            short.insert(f.sig.ident.to_string(), one);
        }
    }
    let mut calls = Calls { short: &short, found: Vec::new() };
    calls.visit_file(&file);
    let found = calls.found;
    if found.is_empty() {
        return None;
    }
    let mut edits = Edits::new(text);
    // One in the values of another is said first.
    for (name, call) in found.iter().rev() {
        let given: Vec<(&Expr, String)> = call.args.iter().map(|a| (a, edits.rendered(&at(a)))).collect();
        if let Some(new) = short[*name].with(&given) {
            let place = at(*call);
            // `!full(x)` asks the whole of `!x.is_empty()`.
            let part = text[..place.start].ends_with(['!', '&', '*', '-'])
                || [".", "?", " as "].iter().any(|s| text[place.end..].starts_with(s));
            let new = if part && new.starts_with('!') { format!("({new})") } else { new };
            edits.instead(place, new);
        }
    }
    let new = edits.rendered(&(0..text.len()));
    (new != text).then_some(new)
}

/// What a function does with one of its parameters.
enum Use {
    /// It asks it something.
    Asked,
    /// It hands it on.
    Given,
    /// It hands it on as a number of another type.
    As(String),
}

/// A function that does one thing with its parameters, each of which it uses once, in their order.
struct Short {
    /// What is written before the first parameter, between them, and after the last.
    around: Vec<String>,
    uses: Vec<Use>,
}

impl Short {
    fn of(text: &str, sig: &syn::Signature, block: &syn::Block) -> Option<Short> {
        let [Stmt::Expr(e, None)] = &block.stmts[..] else { return None };
        if sig.asyncness.is_some() || sig.unsafety.is_some() || sig.ident == "main" {
            return None;
        }
        let params: Option<Vec<String>> = sig.inputs.iter().map(name_of).collect();
        let params = params?;
        let mut parts: Vec<(&Expr, Use)> = Vec::new();
        let e = bare(e);
        // `Vec::new()`
        let new = matches!(e, Expr::Call(c) if c.args.is_empty()
            && matches!(&*c.func, Expr::Path(p) if p.path.segments.len() == 2 && p.path.segments[1].ident == "new"));
        if params.is_empty() != new {
            return None;
        }
        // `x.len() == 0`
        let empty = matches!(e, Expr::Binary(b) if matches!(b.op, syn::BinOp::Eq(_))
            && text[at(&*b.left)].ends_with(".len()")
            && text[at(&*b.right)] == *"0");
        match e {
            _ if new => {}
            Expr::Path(_) => parts.push((e, Use::Given)),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => asked(&u.expr, &mut parts)?,
            Expr::Binary(b) if empty => asked(&b.left, &mut parts)?,
            _ => asked(e, &mut parts)?,
        }
        let in_order = parts.len() == params.len()
            && parts.iter().zip(&params).all(|((part, _), name)| is_name(part, name));
        if !in_order {
            return None;
        }
        let whole = at(e);
        let mut around = Vec::new();
        let mut from = whole.start;
        let mut uses = Vec::new();
        for (part, how) in parts {
            around.push(text[from..at(part).start].to_string());
            from = at(part).end;
            if let Use::As(ty) = &how {
                from += text[from..].find(ty.as_str())? + ty.len();
            }
            uses.push(how);
        }
        around.push(if empty { ".is_empty()".to_string() } else { text[from..whole.end].to_string() });
        Some(Short { around, uses })
    }

    fn with(&self, given: &[(&Expr, String)]) -> Option<String> {
        if given.len() != self.uses.len() {
            return None;
        }
        let mut out = self.around[0].clone();
        for (i, ((e, code), how)) in given.iter().zip(&self.uses).enumerate() {
            match how {
                Use::Given => out.push_str(code),
                Use::As(ty) if is_simple(bare(e)) => out.push_str(&format!("{code} as {ty}")),
                Use::As(ty) => out.push_str(&format!("({code}) as {ty}")),
                Use::Asked => {
                    // Asking takes a loan by itself.
                    let of = if let Expr::Reference(r) = e { bare(&r.expr) } else { bare(e) };
                    if matches!(of, Expr::Lit(_)) {
                        return None;
                    }
                    let code = code.trim_start_matches('&');
                    let code = code.strip_prefix("mut ").unwrap_or(code);
                    if is_simple(of) {
                        out.push_str(
                            code.strip_prefix('(')
                                .and_then(|c| c.strip_suffix(')'))
                                .filter(|_| matches!(e, Expr::Paren(_)))
                                .unwrap_or(code),
                        );
                    } else {
                        out.push_str(&format!("({code})"));
                    }
                }
            }
            out.push_str(&self.around[i + 1]);
        }
        Some(out)
    }
}

fn name_of(p: &syn::FnArg) -> Option<String> {
    let syn::FnArg::Typed(p) = p else { return None };
    let Pat::Ident(name) = &*p.pat else { return None };
    (name.mutability.is_none() && name.by_ref.is_none()).then(|| name.ident.to_string())
}

/// Whether something can be asked of the expression as it is written.
fn is_simple(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Path(_)
            | Expr::Field(_)
            | Expr::MethodCall(_)
            | Expr::Call(_)
            | Expr::Index(_)
            | Expr::Macro(_)
            | Expr::Lit(_)
    )
}

/// What the call does with each value that it is given, if that is all.
fn asked<'a>(e: &'a Expr, out: &mut Vec<(&'a Expr, Use)>) -> Option<()> {
    match e {
        Expr::MethodCall(m) if m.args.is_empty() && m.turbofish.is_none() => {
            PLAIN.iter().any(|name| m.method == name).then_some(())?;
            matches!(&*m.receiver, Expr::Path(_)).then_some(())?;
            out.push((&m.receiver, Use::Asked));
            Some(())
        }
        Expr::Call(c) if matches!(&*c.func, Expr::Path(p) if p.path.get_ident().is_some()) => {
            let one = |a: &'a Expr| match a {
                Expr::Path(_) => Some((a, Use::Given)),
                Expr::Cast(c) if matches!(&*c.expr, Expr::Path(_)) => {
                    let syn::Type::Path(ty) = &*c.ty else { return None };
                    Some((&*c.expr, Use::As(ty.path.get_ident()?.to_string())))
                }
                _ => None,
            };
            for a in &c.args {
                out.push(one(a)?);
            }
            Some(())
        }
        _ => None,
    }
}

/// The calls of such functions, by name.
struct Calls<'a> {
    short: &'a HashMap<String, Short>,
    found: Vec<(&'a str, &'a syn::ExprCall)>,
}

impl<'a> Visit<'a> for Calls<'a> {
    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        if let Expr::Path(p) = &*c.func
            && let Some(name) = p.path.get_ident()
            && let Some((name, _)) = self.short.get_key_value(&name.to_string())
        {
            self.found.push((name, c));
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::passed_on;

    fn main_of(functions: &str, does: &str) -> Option<String> {
        let new = passed_on(&format!("{functions}\nfn main() {{\n{does}\n}}\n"))?;
        let (_, main) = new.split_once("fn main() {\n")?;
        Some(main.strip_suffix("\n}\n")?.to_string())
    }

    #[test]
    fn who_works_is_asked() {
        let count = "fn count(a: &[i32]) -> usize {\na.len()\n}\nfn is_none(a: &[i32]) -> bool {\ncount(a) == 0\n}\n\
             fn some(a: &[i32]) -> bool {\n!is_none(a)\n}";
        assert_eq!(
            main_of(count, "f(count(&cells), count(row));").as_deref(),
            Some("f(cells.len(), row.len());")
        );
        assert_eq!(main_of(count, "f(is_none(&x[1..]));").as_deref(), Some("f(x[1..].is_empty());"));
        assert_eq!(
            main_of(count, "f(!some(x), some(y));").as_deref(),
            Some("f(!(!x.is_empty()), !y.is_empty());")
        );
        assert_eq!(
            main_of(count, "f(count(if s { a } else { b }));").as_deref(),
            Some("f((if s { a } else { b }).len());")
        );
        let on = "fn on(a: &str, i: i32) -> i32 {\nfind(a, i as usize)\n}";
        assert_eq!(main_of(on, "on(&s, 2 + n);").as_deref(), Some("find(&s, (2 + n) as usize);"));
        assert_eq!(
            main_of(on, "on(&s, on(&t, n));").as_deref(),
            Some("find(&s, find(&t, n as usize) as usize);")
        );
        let none = "fn none() -> Vec<i32> {\nVec::new()\n}\nfn seven() -> i32 {\n7\n}";
        assert_eq!(main_of(none, "f(&none(), seven());").as_deref(), Some("f(&Vec::new(), seven());"));
        assert_eq!(main_of("fn same(a: &str) -> &str {\na\n}", "f(same(x));").as_deref(), Some("f(x);"));
    }

    #[test]
    fn what_says_more_has_a_name() {
        for f in [
            "fn first(a: &str) -> i32 {\nfind(a, 0)\n}",
            "fn turned(a: i32, b: i32) -> i32 {\nadd(b, a)\n}",
            "fn twice(a: i32) -> i32 {\nadd(a, a)\n}",
            "fn trimmed(a: &str) -> &str {\na.trim()\n}",
        ] {
            assert_eq!(main_of(f, "f(first(x), turned(1, 2), twice(3), trimmed(y));"), None, "{f}");
        }
    }
}
