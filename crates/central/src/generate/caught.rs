//! A failure is taken apart where it is caught: `Err(Error::Parse { pos, message }) => ..` for
//! `Err(e @ Error::Parse { .. }) => ..` that then asks for `e.pos()` and `e.message()`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_name, times_alone};
use hashbrown::HashMap;
use quote::ToTokens;
use std::collections::BTreeSet;
use syn::visit::{self, Visit};
use syn::{Expr, Pat};

/// How a function of the failures gives a part of one.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Copied,
    Lent,
}

/// The program with its failures taken apart.
pub fn caught(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let errors = Errors::find(&file)?;
    let mut look = Look { errors: &errors, edits: Edits::new(text), found: false };
    all_functions(&file).for_each(|f| look.visit_block(f.3));
    look.found.then(|| look.edits.rendered(&(0..text.len())))
}

/// The kinds of failures that have named parts.
struct Errors {
    /// How many parts each has.
    kinds: HashMap<String, usize>,
    /// The functions that give a part of a kind, by the kind and the name of both.
    parts: HashMap<(String, String), Part>,
}

impl Errors {
    fn find(file: &syn::File) -> Option<Errors> {
        let mut kinds = HashMap::new();
        let mut parts = HashMap::new();
        for item in &file.items {
            match item {
                syn::Item::Enum(e) if e.ident == "Error" => {
                    for v in e.variants.iter() {
                        if let syn::Fields::Named(f) = &v.fields {
                            kinds.insert(v.ident.to_string(), f.named.len());
                        }
                    }
                }
                syn::Item::Impl(i)
                    if i.trait_.is_none() && i.self_ty.to_token_stream().to_string() == "Error" =>
                {
                    for f in &i.items {
                        let syn::ImplItem::Fn(f) = f else { continue };
                        let name = f.sig.ident.to_string();
                        let [syn::Stmt::Expr(Expr::Match(m), None)] = &f.block.stmts[..] else { continue };
                        if f.sig.inputs.len() != 1 || !is_name(&m.expr, "self") {
                            continue;
                        }
                        for a in m.arms.iter().filter(|a| a.guard.is_none()) {
                            let part = match &*a.body {
                                Expr::Unary(u) if is_name(&u.expr, &name) => Part::Copied,
                                e if is_name(e, &name) => Part::Lent,
                                _ => continue,
                            };
                            for kind in with(&a.pat, &name) {
                                parts.insert((kind, name.clone()), part);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        (!kinds.is_empty() && !parts.is_empty()).then_some(Errors { kinds, parts })
    }
}

/// The kinds in the pattern whose part of the name has that name: `Self::Parse { pos, .. }`.
fn with(p: &Pat, name: &str) -> Vec<String> {
    match p {
        Pat::Or(o) => o.cases.iter().flat_map(|p| with(p, name)).collect(),
        Pat::Struct(s) => {
            let own = |f: &syn::FieldPat| {
                f.colon_token.is_none()
                    && matches!(&f.member, syn::Member::Named(n) if n == name)
                    && matches!(&*f.pat, Pat::Ident(p) if p.by_ref.is_none())
            };
            let kind = s.path.segments.last().map(|s| s.ident.to_string());
            kind.filter(|_| s.fields.iter().any(own)).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

struct Look<'e, 't> {
    errors: &'e Errors,
    edits: Edits<'t>,
    found: bool,
}

/// `e @ Error::Parse { .. }` within the pattern: the name, the kind, and where it stands.
fn whole(p: &Pat) -> Option<(&syn::Ident, String, At)> {
    let Pat::TupleStruct(t) = p else { return None };
    let [Pat::Ident(name)] = &t.elems.iter().collect::<Vec<_>>()[..] else { return None };
    let (_, sub) = name.subpat.as_ref()?;
    let Pat::Struct(s) = &**sub else { return None };
    let mut path = s.path.segments.iter();
    let is = path.next().is_some_and(|s| s.ident == "Error") && s.fields.is_empty() && s.rest.is_some();
    let kind = path.next()?.ident.to_string();
    (is && name.by_ref.is_none() && name.mutability.is_none()).then(|| (&name.ident, kind, at(name)))
}

impl Look<'_, '_> {
    fn arm<'a>(
        &mut self,
        p: &'a Pat,
        all: usize,
        body: impl Fn(&mut Uses<'a, '_>),
        in_body: impl Fn(&syn::Ident) -> usize,
    ) {
        let Some((name, kind, place)) = whole(p) else { return };
        let Some(&fields) = self.errors.kinds.get(&kind) else { return };
        let mut uses = Uses { name, kind: &kind, errors: self.errors, found: Vec::new(), said: false };
        body(&mut uses);
        let parts: BTreeSet<&str> = uses.found.iter().map(|u| u.1.as_str()).collect();
        let free = |n: &&str| syn::parse_str::<syn::Ident>(n).is_ok_and(|n| in_body(&n) == 0);
        if uses.found.len() != in_body(name) || all == 0 || !parts.iter().all(free) {
            return;
        }
        let mut code = format!("Error::{kind} {{ {}", parts.iter().copied().collect::<Vec<_>>().join(", "));
        code.push_str(if parts.len() < fields { ", .. }" } else { " }" });
        self.edits.put(place, code);
        for (part, name, lent) in uses.found {
            self.edits.put(part, if lent { format!("&{name}") } else { name });
        }
        self.found = true;
    }
}

/// How a failure is used: which parts are asked for, and where a loan of one is wanted.
struct Uses<'a, 'e> {
    name: &'a syn::Ident,
    kind: &'e str,
    errors: &'e Errors,
    found: Vec<(At, String, bool)>,
    /// Whether what comes next is only written out.
    said: bool,
}

impl<'a> Visit<'a> for Uses<'a, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let said = std::mem::take(&mut self.said);
        if let Expr::MethodCall(m) = e {
            if m.args.is_empty() && is_name(&m.receiver, &self.name.to_string()) {
                let part = m.method.to_string();
                if let Some(how) = self.errors.parts.get(&(self.kind.to_string(), part.clone())) {
                    self.found.push((at(e), part, *how == Part::Lent && !said));
                }
                return;
            }
            // `e.message().len()`
            self.said = matches!(&*m.receiver, Expr::MethodCall(_));
            self.visit_expr(&m.receiver);
            m.args.iter().for_each(|a| self.visit_expr(a));
            return;
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for a in arguments(m).into_iter().flatten() {
            self.said = true;
            self.visit_expr(a);
            self.said = false;
        }
    }
}

impl<'a> Visit<'a> for Look<'_, '_> {
    fn visit_arm(&mut self, a: &'a syn::Arm) {
        if a.guard.is_none() {
            let count = |n: &syn::Ident| times_alone(a.body.to_token_stream(), n);
            let all = whole(&a.pat).map_or(0, |(n, ..)| count(n));
            self.arm(&a.pat, all, |uses| uses.visit_expr(&a.body), count);
        }
        visit::visit_arm(self, a);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Expr::Let(l) = &*i.cond {
            let count = |n: &syn::Ident| times_alone(i.then_branch.to_token_stream(), n);
            let all = whole(&l.pat).map_or(0, |(n, ..)| count(n));
            self.arm(&l.pat, all, |uses| uses.visit_block(&i.then_branch), count);
        }
        visit::visit_expr_if(self, i);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERRORS: &str = "enum Error {\nParse { pos: usize, message: String },\nOther(String),\n}\nimpl Error {\nfn pos(&self) -> usize {\nmatch self {\nSelf::Parse { pos, .. } => *pos,\n_ => unreachable!(),\n}\n}\nfn message(&self) -> &str {\nmatch self {\nSelf::Parse { message, .. } | Self::Other(message) => message,\n}\n}\n}\n";

    #[test]
    fn what_is_asked_of_a_failure_is_taken_out_of_it() {
        let text = "fn f() {\nmatch g() {\nOk(()) => {}\nErr(e @ Error::Parse { .. }) => println!(\"{} {}\", e.pos(), e.message()),\nErr(e) => h(&e),\n}\n}\n";
        let new = "fn f() {\nmatch g() {\nOk(()) => {}\nErr(Error::Parse { message, pos }) => println!(\"{} {}\", pos, message),\nErr(e) => h(&e),\n}\n}\n";
        assert_eq!(caught(&format!("{ERRORS}{text}")), Some(format!("{ERRORS}{new}")));
        let text = "fn f() {\nif let Err(e @ Error::Parse { .. }) = g() {\nh(e.message());\n}\n}\n";
        let new = "fn f() {\nif let Err(Error::Parse { message, .. }) = g() {\nh(&message);\n}\n}\n";
        assert_eq!(caught(&format!("{ERRORS}{text}")), Some(format!("{ERRORS}{new}")));
        assert_eq!(caught(&format!("{ERRORS}{}", text.replace("e.message()", "e"))), None);
    }
}
