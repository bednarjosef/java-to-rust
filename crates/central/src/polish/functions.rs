//! A function that only calls a function that it is given takes one of any kind, `impl Fn(i32) -> i32`:
//! the compiler writes it out for each, as it does for the functions of its library. One that hands
//! it on to others stays with `&dyn Fn`: it could be handed on for ever.

use super::{Change, Part, Texts, tried};
use crate::visit::{self, Visit};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;

/// A parameter that is a function: which one, its name, and the places of `&dyn ` in its type.
struct Taken {
    which: usize,
    name: String,
    /// Where `mut` goes, for one that changes what it holds.
    word: Option<usize>,
    lent: Range<usize>,
    /// What its result is, as text.
    gives: String,
}

/// How often the program is built for those that it does not build with.
const TRIES: usize = 8;

/// The program with all such functions that it builds with.
pub fn written_out(directory: &Path, mut texts: Texts, externs: &[String]) -> Texts {
    let all: Vec<String> = generic(&texts.main).into_iter().map(|f| f.0).collect();
    let mut work = if all.is_empty() { Vec::new() } else { vec![all] };
    for _ in 0..TRIES {
        let Some(names) = work.pop() else { break };
        let mine = generic(&texts.main).into_iter().filter(|f| names.contains(&f.0));
        let change = Change(mine.flat_map(|f| f.1).collect());
        match tried(directory, &texts, externs, &[change]) {
            Some(better) => texts = better,
            None if names.len() == 1 => {}
            None => {
                let (a, b) = names.split_at(names.len() / 2);
                work.extend([a.to_vec(), b.to_vec()]);
            }
        }
    }
    texts
}

/// The functions, by name, and what changes for each.
fn generic(main: &str) -> Vec<(String, Vec<Part>)> {
    if !main.contains(": &dyn Fn(") && !main.contains(": &mut dyn FnMut(") {
        return Vec::new();
    }
    let (Ok(file), Ok(tokens)) = (syn::parse_file(main), main.parse::<TokenStream>()) else {
        return Vec::new();
    };
    let mut heads = Heads::default();
    heads.visit_file(&file);
    let mut calls = HashMap::new();
    let names: Vec<&String> = heads.found.keys().filter(|n| heads.times[*n] == 1).collect();
    uses(tokens, &names, &mut calls);
    let mut out = Vec::new();
    for name in names {
        let taken = &heads.found[name];
        let Some(calls) = calls.get(name.as_str()) else { continue };
        let mut change = Vec::new();
        for t in taken {
            change.push((true, t.lent.start, t.lent.end, "impl ".to_string()));
            change.extend(t.word.map(|at| (true, at, at, "mut ".to_string())));
            for args in calls {
                let Some(syn::Expr::Reference(r)) = args.get(t.which) else { continue };
                let start = r.span().byte_range().start;
                if let syn::Expr::Path(p) = &*r.expr
                    && let Some(name) = p.path.get_ident()
                    && heads.known.contains_key(&(String::new(), name.to_string()))
                {
                    change.push((true, start, p.span().byte_range().start, String::new()));
                }
                let syn::Expr::Closure(c) = &*r.expr else { continue };
                if let Some(path) = heads.path(c, &t.gives) {
                    change.push((true, start, r.span().byte_range().end, path));
                    continue;
                }
                change.push((true, start, c.span().byte_range().start, String::new()));
                for input in &c.inputs {
                    let syn::Pat::Type(p) = input else { continue };
                    let end = p.pat.span().byte_range().end;
                    change.push((true, end, p.ty.span().byte_range().end, String::new()));
                }
            }
        }
        out.push((name.clone(), change));
    }
    out.sort_by_key(|f| f.1[0].1);
    out
}

/// The functions that take others only to call them, by name, and how many have each name.
#[derive(Default)]
struct Heads {
    found: HashMap<String, Vec<Taken>>,
    times: HashMap<String, usize>,
    /// Those of each type, and of none, with the types of what they take and give.
    known: HashMap<(String, String), (Vec<String>, String)>,
    /// The type whose methods these are.
    of: String,
}

/// The type of a result, as text.
fn result(ty: &syn::ReturnType) -> String {
    match ty {
        syn::ReturnType::Default => String::new(),
        syn::ReturnType::Type(_, ty) => text(ty),
    }
}

fn text(of: &impl quote::ToTokens) -> String {
    of.to_token_stream().to_string()
}

impl Heads {
    /// `Bag::add` for `|b: &mut Bag, n: i32| b.add(n)`, where that takes and gives just the same.
    fn path(&self, c: &syn::ExprClosure, gives: &str) -> Option<String> {
        let mut names = Vec::new();
        let mut types = Vec::new();
        for input in &c.inputs {
            let syn::Pat::Type(p) = input else { return None };
            let syn::Pat::Ident(name) = &*p.pat else { return None };
            names.push(name.ident.to_string());
            types.push(text(&p.ty));
        }
        let body = match &*c.body {
            syn::Expr::Block(b) => match &b.block.stmts[..] {
                [syn::Stmt::Expr(e, _)] => e,
                _ => return None,
            },
            e => e,
        };
        let (owner, name, args) = match body {
            syn::Expr::MethodCall(m) if m.turbofish.is_none() => {
                let of = types.first()?.trim_start_matches("& ").trim_start_matches("mut ").to_string();
                (of, m.method.to_string(), std::iter::once(&*m.receiver).chain(&m.args).collect::<Vec<_>>())
            }
            syn::Expr::Call(call) => {
                let path = text(&call.func).replace(' ', "");
                let (of, name) = path.rsplit_once("::").unwrap_or(("", &path));
                (of.to_string(), name.to_string(), call.args.iter().collect())
            }
            _ => return None,
        };
        let same = args.len() == names.len() && args.iter().zip(&names).all(|(a, n)| text(a) == *n);
        let (takes, given) = self.known.get(&(owner.clone(), name.clone()))?;
        (same && *takes == types && given == gives)
            .then(|| if owner.is_empty() { name } else { format!("{owner}::{name}") })
    }

    fn function(&mut self, sig: &syn::Signature, body: Option<&syn::Block>) {
        *self.times.entry(sig.ident.to_string()).or_default() += 1;
        let Some(body) = body else { return };
        if sig.generics.params.is_empty() {
            let own = |t: String| t.replace("Self", &self.of);
            let takes = sig.inputs.iter().map(|input| match input {
                syn::FnArg::Receiver(r) => own(text(&r.ty)),
                syn::FnArg::Typed(p) => own(text(&p.ty)),
            });
            let known = (takes.collect(), own(result(&sig.output)));
            self.known.insert((self.of.clone(), sig.ident.to_string()), known);
        }
        let mut taken = Vec::new();
        let receiver = usize::from(sig.receiver().is_some());
        for (i, input) in sig.inputs.iter().enumerate() {
            let syn::FnArg::Typed(p) = input else { continue };
            let (syn::Pat::Ident(name), syn::Type::Reference(r)) = (&*p.pat, &*p.ty) else { continue };
            let syn::Type::TraitObject(of) = &*r.elem else { continue };
            let plain = r.lifetime.is_none() && of.bounds.len() == 1;
            if !plain || !Calls::only(&name.ident, body) {
                continue;
            }
            let gives = match &of.bounds[0] {
                syn::TypeParamBound::Trait(t) => match &t.path.segments[0].arguments {
                    syn::PathArguments::Parenthesized(p) => result(&p.output),
                    _ => continue,
                },
                _ => continue,
            };
            let bound = of.bounds[0].span().byte_range().start;
            taken.push(Taken {
                which: i - receiver,
                name: name.ident.to_string(),
                word: r.mutability.is_some().then(|| name.span().byte_range().start),
                lent: r.span().byte_range().start..bound,
                gives,
            });
        }
        taken.retain(|t| !t.name.is_empty());
        if !taken.is_empty() {
            self.found.insert(sig.ident.to_string(), taken);
        }
    }
}

impl<'a> Visit<'a> for Heads {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.function(&f.sig, Some(&f.block));
        visit::visit_item_fn(self, f);
    }

    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        self.function(&f.sig, Some(&f.block));
        visit::visit_impl_item_fn(self, f);
    }

    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        // The methods of a trait are as the trait says.
        if i.trait_.is_some() {
            for item in &i.items {
                if let syn::ImplItem::Fn(f) = item {
                    self.function(&f.sig, None);
                }
            }
        } else {
            self.of = text(&i.self_ty);
            visit::visit_item_impl(self, i);
            self.of.clear();
        }
    }

    fn visit_trait_item_fn(&mut self, f: &'a syn::TraitItemFn) {
        self.function(&f.sig, None);
    }
}

/// Whether the name is only called.
struct Calls<'a> {
    name: &'a syn::Ident,
    calls: usize,
}

impl Calls<'_> {
    fn only(name: &syn::Ident, body: &syn::Block) -> bool {
        let mut c = Calls { name, calls: 0 };
        c.count(quote::ToTokens::to_token_stream(body));
        c.calls > 0 && c.calls == crate::generate::syntax::times(quote::ToTokens::to_token_stream(body), name)
    }

    fn count(&mut self, code: TokenStream) {
        let mut before = None;
        for t in code {
            if let TokenTree::Group(g) = &t {
                self.calls += usize::from(before == Some(true) && g.delimiter() == Delimiter::Parenthesis);
                self.count(g.stream());
            }
            before = Some(matches!(&t, TokenTree::Ident(i) if i == self.name));
        }
    }
}

type Args = Punctuated<syn::Expr, syn::Token![,]>;

/// The arguments of all calls of the functions.
fn uses(code: TokenStream, names: &[&String], out: &mut HashMap<String, Vec<Args>>) {
    let tokens: Vec<TokenTree> = code.into_iter().collect();
    for (i, t) in tokens.iter().enumerate() {
        match t {
            TokenTree::Group(g) => uses(g.stream(), names, out),
            TokenTree::Ident(name) if names.iter().any(|n| name == *n) => {
                let defined = i > 0 && matches!(&tokens[i - 1], TokenTree::Ident(w) if w == "fn");
                if defined {
                    continue;
                }
                if let Some(TokenTree::Group(g)) = tokens.get(i + 1)
                    && g.delimiter() == Delimiter::Parenthesis
                    && let Ok(args) = Args::parse_terminated.parse2(g.stream())
                {
                    out.entry(name.to_string()).or_default().push(args);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polish::changed;

    fn of(text: &str) -> String {
        let change = Change(generic(text).into_iter().flat_map(|f| f.1).collect());
        changed(&Texts { main: text.into(), support: None }, &[change]).main
    }

    #[test]
    fn one_that_is_called() {
        assert_eq!(
            of("fn twice(f: &dyn Fn(i32) -> i32, n: i32) -> i32 {\n    f(f(n))\n}\n\
                fn main() {\n    println!(\"{}\", twice(&|x: i32| x + 1, 3));\n    twice(&add, 1);\n}\n"),
            "fn twice(f: impl Fn(i32) -> i32, n: i32) -> i32 {\n    f(f(n))\n}\n\
             fn main() {\n    println!(\"{}\", twice(|x| x + 1, 3));\n    twice(&add, 1);\n}\n"
        );
    }

    #[test]
    fn one_that_gets_a_function_by_its_name() {
        assert_eq!(
            of("fn twice(f: &dyn Fn(i32) -> i32) -> i32 {\n    f(f(1))\n}\n\
                fn add(n: i32) -> i32 {\n    n + 1\n}\nfn main() {\n    twice(&add);\n}\n"),
            "fn twice(f: impl Fn(i32) -> i32) -> i32 {\n    f(f(1))\n}\n\
             fn add(n: i32) -> i32 {\n    n + 1\n}\nfn main() {\n    twice(add);\n}\n"
        );
    }

    #[test]
    fn one_that_changes_something() {
        assert_eq!(
            of("impl A {\n    fn each(&self, f: &mut dyn FnMut(&str)) {\n        f(\"a\");\n    }\n}\n\
                fn main() {\n    a.each(&mut |s: &str| n += s.len());\n}\n"),
            "impl A {\n    fn each(&self, mut f: impl FnMut(&str)) {\n        f(\"a\");\n    }\n}\n\
             fn main() {\n    a.each(|s| n += s.len());\n}\n"
        );
    }

    #[test]
    fn one_that_has_a_name() {
        assert_eq!(
            of(
                "impl Bag {\n    fn add(&mut self, n: i32) {}\n    fn sum(&self) -> i32 {\n        0\n    }\n}\n\
                fn fold(add: &dyn Fn(&mut Bag, i32), done: &dyn Fn(&Bag) -> i32) {\n    done(add(b, 1));\n}\n\
                fn main() {\n    fold(&|b: &mut Bag, n: i32| { b.add(n); }, &|b: &Bag| b.sum());\n    \
                fold(&|b: &mut Bag, n: i32| b.add(n + 1), &|b: &Bag| b.sum());\n}\n"
            ),
            "impl Bag {\n    fn add(&mut self, n: i32) {}\n    fn sum(&self) -> i32 {\n        0\n    }\n}\n\
             fn fold(add: impl Fn(&mut Bag, i32), done: impl Fn(&Bag) -> i32) {\n    done(add(b, 1));\n}\n\
             fn main() {\n    fold(Bag::add, Bag::sum);\n    \
             fold(|b, n| b.add(n + 1), Bag::sum);\n}\n"
        );
    }

    #[test]
    fn one_that_is_handed_on() {
        let text = "fn walk(n: i32, f: &dyn Fn(i32)) {\n    f(n);\n    walk(n - 1, f);\n}\n";
        assert_eq!(of(text), text);
    }
}
