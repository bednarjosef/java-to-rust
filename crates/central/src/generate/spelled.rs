//! The bytes of a row of characters are a text: `*b"ABCD"` for `[b'A', b'B', b'C', b'D']`, and
//! `b"ABCD"` for a loan of it.

use super::edits::{Edits, at};
use super::syntax::{arguments, parsed};
use crate::visit::{self, Visit};
use syn::punctuated::Punctuated;
use syn::{Expr, Lit, Token};

/// How many bytes a row has at least that reads better as a text.
const LEAST: usize = 3;

/// The program with such rows as texts.
pub fn spelled(text: &str) -> Option<String> {
    if !text.contains("b'") {
        return None;
    }
    let file = parsed(text)?;
    let mut look = Look { edits: Edits::new(text), found: false };
    look.visit_file(&file);
    look.found.then(|| look.edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    edits: Edits<'t>,
    found: bool,
}

/// The literal with these bytes.
fn word<'a>(parts: impl Iterator<Item = &'a Expr>) -> Option<String> {
    let mut out = String::new();
    let mut n = 0;
    for part in parts {
        let Expr::Lit(syn::ExprLit { lit: Lit::Byte(byte), .. }) = part else { return None };
        match byte.value() {
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            c @ (b'"' | b'\\') => out.extend(['\\', c as char]),
            c @ b' '..=b'~' => out.push(c as char),
            c => out.push_str(&format!("\\x{c:02x}")),
        }
        n += 1;
    }
    (n >= LEAST).then(|| format!("b\"{out}\""))
}

fn row(all: &Punctuated<Expr, Token![,]>) -> Option<String> {
    word(all.iter())
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let new = match e {
            Expr::Array(a) => row(&a.elems).map(|word| format!("*{word}")),
            Expr::Reference(r) if r.mutability.is_none() => match &*r.expr {
                Expr::Array(a) => row(&a.elems),
                _ => None,
            },
            Expr::Macro(m) if m.mac.path.is_ident("vec") => {
                arguments(&m.mac).and_then(|all| word(all.into_iter())).map(|word| format!("{word}.to_vec()"))
            }
            _ => None,
        };
        match new {
            Some(new) => {
                self.found = true;
                self.edits.put(at(e), new);
            }
            None => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::spelled;

    #[test]
    fn a_row_of_letters_is_a_text() {
        let of = |s: &str| spelled(&format!("const A: X = {s};\n")).map(|t| t[13..t.len() - 2].to_string());
        assert_eq!(of("[b'a', b'\"', b'\\n']").as_deref(), Some("*b\"a\\\"\\n\""));
        assert_eq!(of("&[b'a', b'b', b'\\'']").as_deref(), Some("b\"ab'\""));
        assert_eq!(of("vec![b'a', b'b', b'c']").as_deref(), Some("b\"abc\".to_vec()"));
        assert_eq!(of("[b'a', 3, b'c']"), None);
        assert_eq!(of("[b'a', b'b']"), None);
    }
}
