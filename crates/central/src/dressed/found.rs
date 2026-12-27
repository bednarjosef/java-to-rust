//! What a function looks up and then leaves without, it asks for in one statement:
//! `let Some(address) = order.address.as_ref() else { return };` for `let address = order.address.as_ref();`
//! and `let Some(address) = address else { return };`.

use crate::generate::edits::{At, Edits, at};
use crate::generate::expr::mentions;
use crate::generate::syntax::parsed;
use crate::visit::{self, Visit};
use syn::{Block, Expr, Pat, Stmt};

/// The program with one statement for each two of them.
pub fn at_once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut blocks = Blocks { edits: Edits::new(text), found: false };
    blocks.visit_file(&file);
    blocks.found.then(|| blocks.edits.rendered(&(0..text.len())))
}

struct Blocks<'t> {
    edits: Edits<'t>,
    found: bool,
}

impl Blocks<'_> {
    /// Where the statement takes what has the name apart, or leaves, if neither the way out nor what comes
    /// after it needs the name any more.
    fn asked<'a>(&self, s: &'a Stmt, name: &syn::Ident, rest: &[Stmt]) -> Option<&'a Expr> {
        let Stmt::Local(syn::Local { pat, init: Some(init), .. }) = s else { return None };
        let (_, way_out) = init.diverge.as_ref()?;
        let Pat::TupleStruct(some) = pat else { return None };
        // In what is printed, too.
        let names = |part: At| mentions(self.edits.text(&part), &name.to_string());
        let bound = names(at(pat));
        if !some.path.is_ident("Some") || names(at(way_out)) || !bound && rest.iter().any(|s| names(at(s))) {
            return None;
        }
        let mut place = &*init.expr;
        while let Expr::MethodCall(m) = place
            && m.args.is_empty()
        {
            place = &m.receiver;
        }
        matches!(place, Expr::Path(p) if p.path.is_ident(name)).then_some(place)
    }
}

impl<'a> Visit<'a> for Blocks<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        for (i, two) in b.stmts.windows(2).enumerate() {
            if let Some((name, value)) = looked_up(&two[0])
                && let Some(place) = self.asked(&two[1], name, &b.stmts[i + 2..])
            {
                let value = self.edits.text(&at(value));
                self.edits.put(at(&two[0]).start..at(&two[1]).start, "");
                self.edits.put(at(place), value);
                self.found = true;
            }
        }
        visit::visit_block(self, b);
    }
}

/// The name and the value of `let address = order.address.as_ref();`.
fn looked_up(s: &Stmt) -> Option<(&syn::Ident, &Expr)> {
    let Stmt::Local(syn::Local { pat: Pat::Ident(name), init: Some(init), .. }) = s else { return None };
    let plain = name.by_ref.is_none() && name.mutability.is_none() && init.diverge.is_none();
    // Braces would end what is asked.
    let whole = matches!(
        &*init.expr,
        Expr::Call(_) | Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_) | Expr::Path(_)
    );
    (plain && whole).then_some((&name.ident, &*init.expr))
}

#[cfg(test)]
mod tests {
    use super::at_once;

    #[test]
    fn what_is_looked_up_and_left_without() {
        let new = at_once(
            "fn run(o: &Order) { let a = o.address.as_ref(); let Some(a) = a else { return }; use_it(a); }",
        );
        assert_eq!(
            new.as_deref(),
            Some("fn run(o: &Order) { let Some(a) = o.address.as_ref() else { return }; use_it(a); }")
        );
        let new = at_once(
            "fn run() { let row = find(1); let Some(name) = row.as_deref() else { return }; say(name); }",
        );
        assert_eq!(
            new.as_deref(),
            Some("fn run() { let Some(name) = find(1).as_deref() else { return }; say(name); }")
        );
        for text in [
            "fn run() { let row = find(1); let Some(name) = row else { return }; println!(\"{row}\"); }",
            // Something needs it later, or on the way out.
            "fn run() { let row = find(1); let Some(name) = row.as_deref() else { return }; say(name, row); }",
            "fn run() { let row = find(1); let Some(row) = row else { return say(row) }; say(row); }",
            "fn run() { let row = if x { a() } else { b() }; let Some(row) = row else { return }; say(row); }",
        ] {
            assert_eq!(at_once(text), None, "{text}");
        }
    }
}
