//! Who looks at the bytes of a text at several places has them as `bytes`.

use crate::generate::edits::{Edits, at};
use crate::generate::syntax::{all_functions, arguments, is_name, names_in, parsed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, FnArg, Pat, Type};

/// The program with a name for the bytes of the texts that its functions get, where they ask for one of
/// them at two places or more.
pub fn bytes(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        let mut taken = HashSet::new();
        names_in(sig.to_token_stream(), &mut taken);
        names_in(block.to_token_stream(), &mut taken);
        if taken.contains("bytes") {
            continue;
        }
        let lent = |i: &FnArg| match i {
            FnArg::Typed(t) if is_text(&t.ty) => match &*t.pat {
                Pat::Ident(p) if p.mutability.is_none() => Some(p.ident.to_string()),
                _ => None,
            },
            _ => None,
        };
        let texts = sig.inputs.iter().filter_map(lent).map(|name| {
            let mut asked = Asked { name, places: Vec::new(), other: false };
            asked.visit_block(block);
            asked
        });
        let texts: Vec<Asked> = texts.filter(|t| !t.places.is_empty()).collect();
        // Of two texts, neither has the better claim to the name.
        let [one] = &texts[..] else { continue };
        if one.places.len() < 2 || one.other {
            continue;
        }
        for place in &one.places {
            edits.put(at(*place), "bytes");
        }
        let start = at(&block.stmts[0]).start;
        edits.put(start..start, format!("let bytes = {}.as_bytes();\n", one.name));
        found = true;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

fn is_text(ty: &Type) -> bool {
    matches!(ty, Type::Reference(r) if r.mutability.is_none() && matches!(&*r.elem, Type::Path(p) if p.path.is_ident("str")))
}

/// Where the bytes of a text are asked for by their places.
struct Asked<'a> {
    name: String,
    places: Vec<&'a Expr>,
    /// Whether the name is given to something else.
    other: bool,
}

impl<'a> Visit<'a> for Asked<'a> {
    fn visit_expr_index(&mut self, i: &'a syn::ExprIndex) {
        if let Expr::MethodCall(m) = &*i.expr
            && m.method == "as_bytes"
            && is_name(&m.receiver, &self.name)
        {
            self.places.push(&i.expr);
        }
        visit::visit_expr_index(self, i);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.other |= p.ident == self.name;
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_of_a_text_have_a_name() {
        let text = "fn f(text: &str, at: usize) -> bool {\n    let a = text.as_bytes()[at];\n    text.as_bytes()[a as usize] == b'x'\n}\n";
        let new = "fn f(text: &str, at: usize) -> bool {\n    let bytes = text.as_bytes();\nlet a = bytes[at];\n    bytes[a as usize] == b'x'\n}\n";
        assert_eq!(bytes(text).as_deref(), Some(new));
        assert_eq!(bytes(&text.replace("text.as_bytes()[a as usize]", "b'a'")), None);
    }
}
