//! `each(&mut numbers, swap)` for `each(&mut numbers, |a, i| swap(a, i))`.

use super::edits::{At, Edits, at};
use super::syntax::is_name;
use hashbrown::HashSet;
use syn::visit::{self, Visit};
use syn::{Expr, Item, Pat};

/// The program with the names of functions where closures only call them, or `None` if there are
/// none.
pub fn function_names(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let function = |i: &Item| match i {
        Item::Fn(f) => Some(f.sig.ident.to_string()),
        _ => None,
    };
    let mut look = Look { known: file.items.iter().filter_map(function).collect(), found: Vec::new() };
    look.visit_file(&file);
    let mut edits = Edits::new(text);
    let any = !look.found.is_empty();
    look.found.into_iter().for_each(|(at, name)| edits.instead(at, name));
    any.then(|| edits.rendered(&(0..text.len())))
}

struct Look {
    known: HashSet<String>,
    found: Vec<(At, String)>,
}

impl<'a> Visit<'a> for Look {
    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        visit::visit_expr_closure(self, c);
        let Expr::Call(call) = &*c.body else { return };
        let Expr::Path(p) = &*call.func else { return };
        let Some(name) = p.path.get_ident().map(ToString::to_string) else { return };
        let given = |(i, a): (&Pat, &Expr)| {
            let i = if let Pat::Type(t) = i { &*t.pat } else { i };
            matches!(i, Pat::Ident(i) if is_name(a, &i.ident.to_string()) && i.ident != name.as_str())
        };
        if self.known.contains(&name)
            && c.inputs.len() == call.args.len()
            && c.inputs.iter().zip(&call.args).all(given)
        {
            self.found.push((at(c), name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::function_names;

    #[test]
    fn a_closure_that_only_calls_a_function_is_its_name() {
        let before = "fn f(a: i32, b: i32) {}\nfn main() { g(|a, b| f(a, b)); g(|a, b| f(b, a)); }";
        let after = "fn f(a: i32, b: i32) {}\nfn main() { g(f); g(|a, b| f(b, a)); }";
        assert_eq!(function_names(before).as_deref(), Some(after));
    }
}
