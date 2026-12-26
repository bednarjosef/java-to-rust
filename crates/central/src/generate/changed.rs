//! A loop over the positions of a list that changes the list's elements, and nothing else about it,
//! goes over the elements: `for item in items.iter_mut() { *item += n; }` for
//! `for i in 0..items.len() { items[i] += n; }`, with `enumerate` where it asks for the position.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, is_name, times};
use super::typed::{Locals, Types, element};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Expr, ExprForLoop, Member, Pat, Type};

pub fn changed(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let mut taken = Vec::new();
        let code = block.to_token_stream();
        let free = |name: &str| {
            let name = syn::Ident::new(name, proc_macro2::Span::call_site());
            times(sig.to_token_stream(), &name) + times(code.clone(), &name) == 0
        };
        let mut look =
            Loops { types: &types, locals: &locals, free: &free, taken: &mut taken, edits: &mut edits };
        look.visit_block(block);
        found |= !taken.is_empty();
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

struct Loops<'a, 't> {
    types: &'a Types,
    locals: &'a Locals<'a>,
    free: &'a dyn Fn(&str) -> bool,
    /// The names that were given to elements.
    taken: &'a mut Vec<String>,
    edits: &'a mut Edits<'t>,
}

impl Loops<'_, '_> {
    fn turned(&mut self, l: &ExprForLoop) -> Option<()> {
        let Pat::Ident(i) = &*l.pat else { return None };
        let list = whole(&l.expr)?;
        let (root, name) = place(list)?;
        let mut uses = Uses {
            list: list.to_token_stream().to_string(),
            root: &root,
            at: &i.ident,
            places: Vec::new(),
            written: false,
            fine: true,
        };
        uses.visit_block(&l.body);
        let position = times(l.body.to_token_stream(), &i.ident);
        let mentions = syn::Ident::new(&root, proc_macro2::Span::call_site());
        if !uses.fine
            || !uses.written
            || is_name(list, &root) && times(l.body.to_token_stream(), &mentions) != uses.places.len()
        {
            return None;
        }
        let ty = self.types.of(list, self.locals)?;
        let part = element(&ty)?;
        let own = one(&name);
        let one =
            [own.as_deref().unwrap_or("item"), if is_plain(&part) { "x" } else { "item" }, "item", "it"]
                .into_iter()
                .find(|n| (self.free)(n) && !self.taken.iter().any(|t| t == n))?
                .to_string();
        for (index, bare) in &uses.places {
            self.edits.put(index.clone(), if *bare { format!("*{one}") } else { one.clone() });
        }
        let code = self.edits.text(&at(list)).to_string();
        let numbered = position > uses.places.len();
        self.edits.put(at(&*l.pat), if numbered { format!("({}, {one})", i.ident) } else { one.clone() });
        let numbers = if numbered { ".enumerate()" } else { "" };
        self.edits.put(at(&*l.expr), format!("{code}.iter_mut(){numbers}"));
        self.taken.push(one);
        Some(())
    }
}

impl<'a> Visit<'a> for Loops<'_, '_> {
    fn visit_expr_for_loop(&mut self, l: &'a ExprForLoop) {
        if self.turned(l).is_none() {
            visit::visit_expr_for_loop(self, l);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// The list whose positions `0..list.len()` are.
fn whole(e: &Expr) -> Option<&Expr> {
    let Expr::Range(r) = e else { return None };
    let (Some(from), Some(to), syn::RangeLimits::HalfOpen(_)) = (&r.start, &r.end, &r.limits) else {
        return None;
    };
    let Expr::MethodCall(len) = &**to else { return None };
    let zero =
        matches!(&**from, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Int(n) if n.base10_digits() == "0"));
    (zero && len.method == "len" && len.args.is_empty()).then_some(&*len.receiver)
}

/// The name that a place starts with, and the one that it ends with.
fn place(e: &Expr) -> Option<(String, String)> {
    match e {
        Expr::Path(p) => {
            let name = p.path.get_ident()?.to_string();
            Some((name.clone(), name))
        }
        Expr::Field(f) => {
            let Member::Named(name) = &f.member else { return None };
            Some((place(&f.base)?.0, name.to_string()))
        }
        _ => None,
    }
}

/// What one of `things` is called.
fn one(list: &str) -> Option<String> {
    let one = match list.strip_suffix("ies") {
        Some(stem) if stem.len() > 1 => format!("{stem}y"),
        _ => {
            list.strip_suffix('s').filter(|s| s.len() > 2 && !s.ends_with(['a', 'i', 's', 'u']))?.to_string()
        }
    };
    (!one.contains('_') && one != "char" && syn::parse_str::<syn::Ident>(&one).is_ok()).then_some(one)
}

fn is_plain(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.path.get_ident().is_some_and(|n| {
        ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64", "bool", "char"].iter().any(|k| n == k)
    }))
}

/// How the body of a loop uses the list.
struct Uses<'a> {
    /// The list, as its tokens show it.
    list: String,
    root: &'a str,
    /// The position that the loop has come to.
    at: &'a syn::Ident,
    /// The element, wherever the body names it, and whether as a value.
    places: Vec<(At, bool)>,
    written: bool,
    /// Whether it uses the list for its elements only.
    fine: bool,
}

impl Uses<'_> {
    fn is_element(&self, e: &Expr) -> bool {
        matches!(e, Expr::Index(i) if i.expr.to_token_stream().to_string() == self.list && is_name(&i.index, &self.at.to_string()))
    }

    /// The element that the place is, or is in.
    fn reaches(&self, e: &Expr) -> bool {
        self.is_element(e)
            || match e {
                Expr::Field(f) => self.reaches(&f.base),
                Expr::Index(i) => self.reaches(&i.expr),
                _ => false,
            }
    }

    /// What looks through a loan of an element: a field, a method, or an index.
    fn through(&mut self, e: &Expr) {
        match self.is_element(e) {
            true => self.places.push((at(e), false)),
            false => self.visit_expr(e),
        }
    }
}

impl<'a> Visit<'a> for Uses<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if self.is_element(e) {
            self.places.push((at(e), true));
            return;
        }
        match e {
            Expr::Assign(a) => self.written |= self.reaches(&a.left),
            Expr::Binary(b) if is_assignment(&b.op) => self.written |= self.reaches(&b.left),
            _ => {}
        }
        match e {
            Expr::Reference(r) if self.is_element(&r.expr) => {
                self.written |= r.mutability.is_some();
                self.places.push((at(e), false));
            }
            Expr::MethodCall(m) => {
                self.through(&m.receiver);
                m.args.iter().for_each(|a| self.visit_expr(a));
            }
            Expr::Field(f) => {
                // Another field of the object that has the list.
                if !matches!(&*f.base, Expr::Path(p) if p.path.is_ident(self.root)) {
                    self.through(&f.base);
                } else if e.to_token_stream().to_string() == self.list {
                    self.fine = false;
                }
            }
            Expr::Index(i) => {
                self.through(&i.expr);
                self.visit_expr(&i.index);
            }
            Expr::Path(p) if p.path.is_ident(self.root) => self.fine = false,
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.fine &= p.ident != *self.at && p.ident != self.root;
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
            None => self.fine = false,
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {
        self.fine = false;
    }
}

#[cfg(test)]
mod tests {
    use super::changed;

    fn body(before: &str, after: &str) {
        let wrap = |body: &str| format!("fn f(items: &mut [i32], from: &[i32], n: i32) {{\n    {body}\n}}\n");
        assert_eq!(changed(&wrap(before)).as_deref(), Some(&*wrap(after)));
    }

    fn left(body: &str) {
        let text = format!("fn f(items: &mut [i32], from: &[i32], n: i32) {{\n    {body}\n}}\n");
        assert_eq!(changed(&text), None);
    }

    #[test]
    fn elements() {
        body("for i in 0..items.len() { items[i] += n; }", "for item in items.iter_mut() { *item += n; }");
        body(
            "for i in 0..items.len() { items[i] = from[i] - items[i].abs(); }",
            "for (i, item) in items.iter_mut().enumerate() { *item = from[i] - item.abs(); }",
        );
    }

    #[test]
    fn the_list() {
        left("for i in 0..items.len() { items[i] = items[0]; }");
        left("for i in 0..items.len() { items.swap(i, 0); }");
        left("for i in 0..items.len() { println!(\"{}\", items[i]); }");
        left("for i in 0..items.len() { items[i] = g(items); }");
    }
}
