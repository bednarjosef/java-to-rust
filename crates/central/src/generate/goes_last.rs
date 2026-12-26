//! What a value is asked for comes before it goes where it stays:
//!
//! ```text
//! self.line = line.clone();            self.length = line.len();
//! self.length = line.len();            self.line = line;
//! ```
//!
//! In a language where every object is a reference, the order says nothing.

use super::edits::{Edits, at};
use super::rounds::each_function;
use super::syntax::{bare, times_alone};
use quote::ToTokens;
use syn::{Block, Expr, Stmt};

/// The program with such values given away last.
pub fn goes_last(text: &str) -> Option<String> {
    each_function(text, &[true], &mut |f, _| {
        let mut edits = Edits::new(f.text);
        let mut found = false;
        // Nothing comes after the end of the function that could still ask it.
        let all = &f.block.stmts;
        for (i, s) in all.iter().enumerate() {
            let Some((to, value)) = kept_copy(s) else { continue };
            let rest = &all[i + 1..];
            let asks = |s: &Stmt| times_alone(s.to_token_stream(), value) > 0;
            let Some(last) = rest.iter().rposition(asks) else { continue };
            if !rest[..=last].iter().all(|s| is_apart(s, f.text, &f.text[at(to)])) {
                continue;
            }
            let text = f.text;
            let first = at(s);
            let whole = first.start..at(&rest[last]).end;
            let asked = &text[at(&rest[0]).start..whole.end];
            edits.instead(whole.clone(), format!("{asked}\n{} = {value};", &text[at(to)]));
            found = true;
            break;
        }
        found.then_some(edits)
    })
}

/// `self.line = line.clone();`
fn kept_copy(s: &Stmt) -> Option<(&Expr, &syn::Ident)> {
    let Stmt::Expr(Expr::Assign(a), Some(_)) = s else { return None };
    let Expr::MethodCall(copy) = bare(&a.right) else { return None };
    let Expr::Path(value) = &*copy.receiver else { return None };
    (copy.method == "clone" && is_place(&a.left)).then_some((&*a.left, value.path.get_ident()?))
}

/// `self.view.line`
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Field(f) => matches!(&*f.base, Expr::Path(_)) || is_place(&f.base),
        _ => false,
    }
}

/// Whether the statement gives another place a value that has nothing to do with this one.
fn is_apart(s: &Stmt, text: &str, place: &str) -> bool {
    let Some(base) = place.split('.').next() else { return false };
    let (to, value) = match s {
        Stmt::Expr(Expr::Assign(a), Some(_)) if is_place(&a.left) => (&text[at(&*a.left)], &*a.right),
        Stmt::Local(l) => match &l.init {
            Some(init) if init.diverge.is_none() => ("", &*init.expr),
            _ => return false,
        },
        _ => return false,
    };
    let within = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('.'));
    let code = &text[at(value)];
    let leaves = ["return", "break", "continue"].iter().any(|w| super::expr::mentions(code, w));
    !within(to, place)
        && !within(place, to)
        && !super::expr::mentions(code, base)
        && !code.contains('?')
        && !leaves
}

#[cfg(test)]
mod tests {
    use super::goes_last;

    fn of(body: &str) -> Option<String> {
        let new = goes_last(&format!("fn f(&mut self, line: Line) {{\n{body}\n}}\n"))?;
        Some(new.strip_prefix("fn f(&mut self, line: Line) {\n")?.strip_suffix("\n}\n")?.to_string())
    }

    #[test]
    fn what_is_asked_comes_first() {
        let copy = "self.line = line.clone();\n";
        let length = "self.length = line.text.chars().count();";
        assert_eq!(
            of(&format!("{copy}{length}\nself.at = 0;")),
            Some(format!("{length}\nself.line = line;\nself.at = 0;"))
        );
        let named = "let n = line.len();\nself.length = n + line.start;";
        assert_eq!(of(&format!("{copy}{named}")), Some(format!("{named}\nself.line = line;")));
        for other in [
            "self.length = self.line.len() + line.len();",
            "self.line.length = line.len();",
            "self.measure(&line);",
            "self.length = line.len()?;",
            "self.at = 0;",
        ] {
            assert_eq!(of(&format!("{copy}{other}")), None, "{other}");
        }
    }
}
