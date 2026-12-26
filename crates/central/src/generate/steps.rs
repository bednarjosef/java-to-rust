//! The functions of a chain that a method gives to its caller: they own what they look at.

use super::edits::{Edits, at};
use syn::Expr;

/// `a.filter(|n| n > least)` with `move` before each function of the chain.
pub fn moving(code: &str) -> String {
    let Ok(e) = syn::parse_str::<Expr>(code) else { return code.to_string() };
    let mut edits = Edits::new(code);
    let mut open = vec![&e];
    while let Some(e) = open.pop() {
        match e {
            Expr::MethodCall(m) => open.extend(std::iter::once(&*m.receiver).chain(&m.args)),
            Expr::Call(c) => open.extend(&c.args),
            Expr::Paren(p) => open.push(&p.expr),
            Expr::Closure(c) if c.capture.is_none() => {
                let start = at(c).start;
                edits.put(start..start, "move ");
            }
            _ => {}
        }
    }
    edits.rendered(&(0..code.len()))
}

#[cfg(test)]
mod tests {
    use super::moving;

    #[test]
    fn each_function_of_a_chain_owns_what_it_looks_at() {
        let text = "std::iter::from_fn(|| walk.next()).filter(|n| n.iter().all(|m| *m > least))";
        let new = "std::iter::from_fn(move || walk.next()).filter(move |n| n.iter().all(|m| *m > least))";
        assert_eq!(moving(text), new);
    }
}
