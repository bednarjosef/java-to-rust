//! Types whose `next` says when there is nothing left are iterators of Rust's, and a loop over one that
//! nothing else has is a `for`.

use super::edits::{Edits, at};
use super::syntax::{all_functions, is_name, times, type_name};
use hashbrown::HashSet;
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use quote::ToTokens;
use std::ops::Range;
use syn::visit::{self, Visit};
use syn::{Expr, ImplItem, ImplItemFn, Item, Stmt};

/// The program with `impl Iterator` for such types, but for those of the `refused` functions, and
/// which functions are others now.
pub fn iterated(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = syn::parse_file(text).ok()?;
    let mut borrow: HashSet<String> = HashSet::new();
    let mut taken = false;
    for i in &file.items {
        let (name, generics) = match i {
            Item::Struct(s) => (&s.ident, &s.generics),
            Item::Enum(e) => (&e.ident, &e.generics),
            Item::Trait(t) => (&t.ident, &t.generics),
            _ => continue,
        };
        taken |= name == "Iterator";
        if generics.lifetimes().next().is_some() {
            borrow.insert(name.to_string());
        }
    }
    let mut edits = Edits::new(text);
    let mut changed: HashSet<String> = HashSet::new();
    for i in &file.items {
        let Item::Impl(i) = i else { continue };
        let (None, Some(of)) = (&i.trait_, type_name(&i.self_ty)) else { continue };
        let name = format!("{of}::next");
        let found = i.items.iter().find_map(|f| match f {
            ImplItem::Fn(f) if f.sig.ident == "next" => Some((f, gives(f, &borrow)?)),
            _ => None,
        });
        let Some((f, item)) = found.filter(|_| !refused.contains(&name)) else { continue };
        let known = if taken { "std::iter::Iterator" } else { "Iterator" };
        let own = |part: Range<usize>| text[part].to_string();
        let generics = if i.generics.params.is_empty() { String::new() } else { own(at(&i.generics)) };
        let fits = i.generics.where_clause.as_ref().map_or(String::new(), |w| format!(" {}", own(at(w))));
        let mut inner = Edits::new(text);
        iter(&file, &mut inner);
        let new = format!(
            "impl{generics} {known} for {}{fits} {{\ntype Item = {};\n\n{}\n}}",
            own(at(&*i.self_ty)),
            own(at(item)),
            inner.rendered(&(at(&f.sig).start..at(&f.block).end))
        );
        if i.items.len() == 1 {
            edits.instead(at(i), new);
        } else {
            edits.without(at(f));
            edits.put(at(i).end..at(i).end, format!("\n\n{new}"));
        }
        changed.insert(name);
    }
    let named = iter(&file, &mut edits);
    if changed.is_empty() && !named {
        return None;
    }
    for (of, _, sig, block) in all_functions(&file) {
        let name = format!("{of}::{}", sig.ident);
        if !refused.contains(&name) && !changed.contains(&name) {
            let mut look = Loops { edits: &mut edits, found: false };
            look.visit_block(block);
            if look.found {
                changed.insert(name);
            }
        }
    }
    Some((edits.rendered(&(0..text.len())), changed))
}

/// Calls the methods `iterator` as Rust's own do, if none has the name already; says whether there are any.
fn iter(file: &syn::File, edits: &mut Edits) -> bool {
    fn look(code: TokenStream, found: &mut Vec<Range<usize>>, taken: &mut bool) {
        let all: Vec<TokenTree> = code.into_iter().collect();
        for (i, t) in all.iter().enumerate() {
            match t {
                TokenTree::Group(g) => look(g.stream(), found, taken),
                TokenTree::Ident(name) if name == "iterator" || name == "iter" => {
                    let is_new =
                        matches!(i.checked_sub(1).map(|i| &all[i]), Some(TokenTree::Ident(f)) if f == "fn");
                    let of = matches!(i.checked_sub(1).map(|i| &all[i]), Some(TokenTree::Punct(p)) if ".:".contains(p.as_char()));
                    let called = matches!(all.get(i + 1), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis);
                    if name == "iterator" && (is_new || of && called) {
                        found.push(name.span().byte_range());
                    }
                    *taken |= name == "iter" && is_new;
                }
                _ => {}
            }
        }
    }
    let (mut found, mut taken) = (Vec::new(), false);
    look(file.to_token_stream(), &mut found, &mut taken);
    if taken {
        return false;
    }
    let any = !found.is_empty();
    found.into_iter().for_each(|at| edits.put(at, "iter"));
    any
}

/// What the function gives one after another, if it is one that an iterator has.
fn gives<'a>(f: &'a ImplItemFn, borrow: &HashSet<String>) -> Option<&'a syn::Type> {
    let sig = &f.sig;
    let lent = sig.receiver().is_some_and(|r| r.reference.is_some() && r.mutability.is_some());
    let syn::ReturnType::Type(_, ty) = &sig.output else { return None };
    let syn::Type::Path(p) = &**ty else { return None };
    let last = p.path.segments.last().filter(|s| s.ident == "Option")?;
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else { return None };
    let Some(syn::GenericArgument::Type(item)) = args.args.first() else { return None };
    // Something borrowed from the iterator itself cannot be given by one of Rust's.
    let mut named = Named { borrow, unnamed: false };
    named.visit_type(item);
    let plain = lent && sig.inputs.len() == 1 && sig.generics.params.is_empty() && !named.unnamed;
    plain.then_some(item)
}

/// Whether a type has borrows that do not say how long they last.
struct Named<'s> {
    borrow: &'s HashSet<String>,
    unnamed: bool,
}

impl<'a> Visit<'a> for Named<'_> {
    fn visit_type_reference(&mut self, r: &'a syn::TypeReference) {
        self.unnamed |= r.lifetime.as_ref().is_none_or(|l| l.ident == "_");
        visit::visit_type_reference(self, r);
    }

    fn visit_path_segment(&mut self, s: &'a syn::PathSegment) {
        let says = matches!(&s.arguments, syn::PathArguments::AngleBracketed(a)
            if a.args.iter().any(|a| matches!(a, syn::GenericArgument::Lifetime(l) if l.ident != "_")));
        self.unnamed |= !says && self.borrow.contains(&s.ident.to_string());
        visit::visit_path_segment(self, s);
    }
}

/// Makes `for x in e` of `let mut it = e;` and `while let Some(x) = it.next()`.
struct Loops<'e, 't> {
    edits: &'e mut Edits<'t>,
    found: bool,
}

impl Loops<'_, '_> {
    fn pair(&mut self, first: &Stmt, second: &Stmt, rest: &[Stmt]) -> Option<()> {
        let Stmt::Local(l) = first else { return None };
        let (syn::Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return None };
        let Stmt::Expr(Expr::While(w), _) = second else { return None };
        let Expr::Let(test) = &*w.cond else { return None };
        let syn::Pat::TupleStruct(some) = &*test.pat else { return None };
        let Expr::MethodCall(call) = &*test.expr else { return None };
        let its = |code: TokenStream| times(code, &name.ident) > 0;
        let used = its(w.body.to_token_stream()) || rest.iter().any(|s| its(s.to_token_stream()));
        if init.diverge.is_some()
            || !some.path.is_ident("Some")
            || some.elems.len() != 1
            || call.method != "next"
            || !call.args.is_empty()
            || !is_name(&call.receiver, &name.ident.to_string())
            || used
        {
            return None;
        }
        // What stands before the body of a loop ends where the body begins.
        let has_body = |t: &TokenTree| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace);
        let over = self.edits.rendered(&at(&*init.expr));
        let over = match init.expr.to_token_stream().into_iter().any(|t| has_body(&t)) {
            true => format!("({over})"),
            false => over,
        };
        let item = self.edits.text(&at(&some.elems[0]));
        self.edits.without(at(first));
        let start = at(&w.while_token).start;
        self.edits.put(start..at(&*w.cond).end, format!("for {item} in {over}"));
        self.found = true;
        Some(())
    }
}

impl<'a> Visit<'a> for Loops<'_, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, pair) in b.stmts.windows(2).enumerate() {
            self.pair(&pair[0], &pair[1], &b.stmts[i + 2..]);
        }
        visit::visit_block(self, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_go_over_what_has_a_next() {
        let text = "struct Steps { at: i32 }\n\nimpl Steps {\nfn next(&mut self) -> Option<i32> {\n\
                    self.at += 1;\n(self.at < 9).then_some(self.at)\n}\n}\n\nfn main() {\n\
                    let mut steps = Steps { at: 1 };\nwhile let Some(at) = steps.next() {\nprintln!(\"{at}\");\n}\n}\n";
        let (new, changed) = iterated(text, &HashSet::new()).expect("there is one");
        assert!(new.contains("impl Iterator for Steps {\ntype Item = i32;\n\nfn next(&mut self)"), "{new}");
        assert!(new.contains("fn main() {\nfor at in (Steps { at: 1 }) {"), "{new}");
        assert_eq!(changed.len(), 2);
    }

    #[test]
    fn what_is_lent_by_the_iterator_stays() {
        let text = "struct Lines { all: String }\n\nimpl Lines {\nfn next(&mut self) -> Option<&str> {\nNone\n}\n}\n";
        assert!(iterated(text, &HashSet::new()).is_none());
    }
}
