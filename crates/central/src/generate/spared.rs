//! What every call of a function gives it is not asked for: `self.add_node(value)`, and the function
//! has the `None`s that a new node begins with, or asks for `WIDTH` itself.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, all_times, arguments, is_name, parsed, renamed, times_alone};
use crate::visit::{self, Visit};
use hashbrown::HashMap;
use quote::ToTokens;
use syn::{Expr, Pat};

/// The program without the parameters that are always the same constant, or that are fields of a new
/// object and always the same.
pub fn spared(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut calls = Calls(HashMap::new());
    calls.visit_file(&file);
    let mut count: HashMap<String, usize> = HashMap::new();
    for (_, _, sig, _) in all_functions(&file) {
        *count.entry(sig.ident.to_string()).or_default() += 1;
    }
    let named = all_times(file.to_token_stream());
    let mut edits = Edits::new(text);
    let mut shorter: Vec<(&Call, Vec<usize>)> = Vec::new();
    for (_, of_trait, sig, body) in all_functions(&file) {
        let name = sig.ident.to_string();
        let Some(calls) = calls.0.get(&name) else { continue };
        // Each of them is called, and not used in any other way.
        if of_trait || count[&name] != 1 || named[&name] != calls.len() + 1 {
            continue;
        }
        let on = usize::from(sig.receiver().is_some());
        let params: Vec<&syn::FnArg> = sig.inputs.iter().skip(on).collect();
        if calls.iter().any(|c| c.args.len() != params.len()) {
            continue;
        }
        let mut kept: Vec<usize> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let given = calls[0].args[i];
            let value = &text[at(given)];
            if calls.iter().any(|c| text[at(c.args[i])] != *value) {
                kept.push(i);
                continue;
            }
            if is_name(given, "None")
                && let Some(places) = put_only(body, p)
            {
                places.into_iter().for_each(|at| edits.put(at, value));
                continue;
            }
            if is_constant(given)
                && let Some(name) = stays(body, p)
            {
                renamed(body.to_token_stream(), &name, value, &mut edits);
                continue;
            }
            match only_field(body, p).filter(|_| is_said(given)) {
                // `Node { left }`
                Some((field, true)) => edits.put(field.end..field.end, format!(": {value}")),
                Some((field, false)) => edits.put(field, value),
                None => kept.push(i),
            }
        }
        if kept.len() < params.len() {
            let left = sig.inputs.iter().take(on).chain(kept.iter().map(|i| params[*i]));
            let left: Vec<&str> = left.map(|p| &text[at(p)]).collect();
            edits.instead(inside(&sig.paren_token.span), left.join(", "));
            shorter.extend(calls.iter().map(|c| (c, kept.clone())));
        }
    }
    if shorter.is_empty() {
        return None;
    }
    // One in the values of another is shorter first.
    shorter.sort_by_key(|(c, _)| std::cmp::Reverse(c.whole.start));
    for (call, kept) in shorter {
        let args: Vec<String> = kept.iter().map(|i| edits.rendered(&at(call.args[*i]))).collect();
        edits.instead(call.whole.clone(), args.join(", "));
    }
    Some(edits.rendered(&(0..text.len())))
}

/// What is between the brackets.
fn inside(brackets: &proc_macro2::extra::DelimSpan) -> At {
    brackets.open().byte_range().end..brackets.close().byte_range().start
}

/// Whether it is a value that says itself what it is.
fn is_said(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) => true,
        Expr::Path(_) => is_name(e, "None"),
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_)) && matches!(&*u.expr, Expr::Lit(_)),
        Expr::Call(c) => {
            let parts = matches!(&*c.func, Expr::Path(p) if p.path.segments.len() == 2 && p.path.segments[1].ident == "new");
            c.args.is_empty() && parts
        }
        _ => false,
    }
}

/// Whether it is a constant of the program.
pub fn is_constant(e: &Expr) -> bool {
    let Expr::Path(p) = e else { return false };
    let is = |i: &syn::Ident| {
        i.to_string().chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    };
    p.path.get_ident().is_some_and(|i| is(i) && i.to_string().len() > 1)
}

/// The name of a parameter that is nothing else in the function, and never changes.
fn stays(body: &syn::Block, p: &syn::FnArg) -> Option<String> {
    let syn::FnArg::Typed(p) = p else { return None };
    let Pat::Ident(name) = &*p.pat else { return None };
    (name.mutability.is_none() && is_one(&body.stmts, &name.ident)).then(|| name.ident.to_string())
}

/// Whether the name is for one thing only in the statements, which is never lent to be changed, and
/// something else can be written wherever it is.
pub fn is_one(stmts: &[syn::Stmt], name: &syn::Ident) -> bool {
    struct Names<'a> {
        name: &'a syn::Ident,
        other: bool,
    }
    impl<'a> Visit<'a> for Names<'_> {
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            self.other |= p.ident == *self.name;
            visit::visit_pat_ident(self, p);
        }

        // `Node { width }`
        fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
            self.other |= f.colon_token.is_none() && is_name(&f.expr, &self.name.to_string());
            visit::visit_field_value(self, f);
        }

        fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
            self.other |= r.mutability.is_some() && is_name(&r.expr, &self.name.to_string());
            visit::visit_expr_reference(self, r);
        }

        fn visit_macro(&mut self, m: &'a syn::Macro) {
            arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
        }
    }
    let mut names = Names { name, other: false };
    stmts.iter().for_each(|s| names.visit_stmt(s));
    !names.other
}

/// Where the parameter is put somewhere, if that is all that is done with it.
fn put_only(body: &syn::Block, p: &syn::FnArg) -> Option<Vec<At>> {
    struct Puts<'a>(&'a str, Vec<At>);
    impl<'a> Visit<'a> for Puts<'_> {
        fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
            if is_name(&a.right, self.0) {
                self.1.push(at(&*a.right));
            }
            visit::visit_expr_assign(self, a);
        }
    }
    let syn::FnArg::Typed(p) = p else { return None };
    let Pat::Ident(name) = &*p.pat else { return None };
    let own = name.ident.to_string();
    let mut puts = Puts(&own, Vec::new());
    puts.visit_block(body);
    let all = times_alone(body.to_token_stream(), &name.ident);
    (all > 0 && all == puts.1.len()).then_some(puts.1)
}

/// The value of the one field that the parameter is for, and whether it is the field's name as well.
fn only_field(body: &syn::Block, p: &syn::FnArg) -> Option<(At, bool)> {
    struct Fields<'a>(&'a syn::Ident, Option<(At, bool)>);
    impl<'a> Visit<'a> for Fields<'_> {
        fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
            if is_name(&f.expr, &self.0.to_string()) {
                self.1 = Some((at(&f.expr), f.colon_token.is_none()));
            }
            visit::visit_field_value(self, f);
        }
    }
    let syn::FnArg::Typed(p) = p else { return None };
    let Pat::Ident(name) = &*p.pat else { return None };
    if times_alone(body.to_token_stream(), &name.ident) != 1 {
        return None;
    }
    let mut fields = Fields(&name.ident, None);
    fields.visit_block(body);
    fields.1
}

struct Call<'a> {
    whole: At,
    args: Vec<&'a Expr>,
}

/// The calls by the name of the function.
struct Calls<'a>(HashMap<String, Vec<Call<'a>>>);

impl<'a> Visit<'a> for Calls<'a> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        let call = Call { whole: inside(&m.paren_token.span), args: m.args.iter().collect() };
        self.0.entry(m.method.to_string()).or_default().push(call);
        visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        if let Expr::Path(p) = &*c.func
            && let Some(last) = p.path.segments.last()
        {
            let call = Call { whole: inside(&c.paren_token.span), args: c.args.iter().collect() };
            self.0.entry(last.ident.to_string()).or_default().push(call);
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::spared;

    #[test]
    fn a_constant_is_not_handed_over() {
        let text = "fn at(x: usize, width: usize) -> usize {\nx % width\n}\n\n\
             fn main() {\nprintln!(\"{}\", at(9, WIDTH) + at(3, WIDTH));\n}\n";
        let new = spared(text).unwrap();
        assert!(new.contains("fn at(x: usize) -> usize {\nx % WIDTH\n}"), "{new}");
        assert!(new.contains("at(9) + at(3)"), "{new}");
        assert_eq!(spared(&text.replace("3, WIDTH", "3, HEIGHT")), None);
        assert_eq!(spared(&text.replace("width: usize", "mut width: usize")), None);
        let text = "impl Room {\nfn empty(&mut self, a: Option<i32>) {\nself.a = a;\n}\n\
             fn new(&mut self) {\nself.empty(None);\n}\n}\n";
        let new = spared(text).unwrap();
        assert!(new.contains("fn empty(&mut self) {\nself.a = None;\n}"), "{new}");
        assert!(new.contains("self.empty();"), "{new}");
    }

    #[test]
    fn what_is_always_the_same_is_not_asked_for() {
        let made = "self.nodes.push(Node { data, left, next: right, depth });\n";
        let text = format!(
            "impl Tree {{\nfn add_node(&mut self, data: i32, left: Option<usize>, right: Option<usize>, depth: i32) {{\n\
             {made}}}\nfn fill(&mut self) {{\nself.add_node(1, None, None, 0);\nself.add_node(2, None, None, 1);\n}}\n}}\n"
        );
        let new = spared(&text).unwrap();
        assert!(new.contains("add_node(&mut self, data: i32, depth: i32)"), "{new}");
        assert!(new.contains("Node { data, left: None, next: None, depth }"), "{new}");
        assert!(new.contains("self.add_node(1, 0);\nself.add_node(2, 1);"), "{new}");
        assert_eq!(spared(&text.replace("None, None, 1", "Some(0), Some(1), 1")), None);
    }
}
