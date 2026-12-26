//! A loop over a list that nobody needs after it takes the list: `for word in words` and
//! `for n in [1, 2, 3]`.

use crate::generate::edits::{Edits, at};
use crate::generate::syntax::{all_functions, bare, parsed, times_alone, type_name};
use crate::generate::typed::{Locals, Types};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Pat, Stmt, Type};

/// How long a list may be to stand in the line of its loop.
const LINE: usize = 60;

/// The program with such loops, but for those in the `refused` functions, and which functions have some.
pub fn taking(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        let function = format!("{of}::{}", sig.ident);
        if refused.contains(&function) {
            continue;
        }
        let locals = Locals::new(&of, sig, block);
        let mut blocks = Blocks::default();
        crate::visit::Visit::visit_block(&mut blocks, block);
        for stmts in blocks.all {
            for (i, s) in stmts.iter().enumerate() {
                let Stmt::Expr(Expr::ForLoop(f), _) = s else { continue };
                let Expr::Reference(r) = &*f.expr else { continue };
                let Expr::Path(list) = &*r.expr else { continue };
                let (Some(name), None) = (list.path.get_ident(), r.mutability) else { continue };
                let made = stmts[..i].iter().rposition(
                    |s| matches!(s, Stmt::Local(l) if pattern_name(&l.pat).is_some_and(|n| n == name)),
                );
                let Some(made) = made else { continue };
                let after =
                    stmts[i + 1..].iter().map(|s| times_alone(s.to_token_stream(), name)).sum::<usize>();
                if after + times_alone(f.body.to_token_stream(), name) > 0 {
                    continue;
                }
                let Stmt::Local(l) = &stmts[made] else { continue };
                let Some(init) = l.init.as_ref().filter(|i| i.diverge.is_none()) else { continue };
                let between: usize =
                    stmts[made + 1..i].iter().map(|s| times_alone(s.to_token_stream(), name)).sum();
                let element = match &*f.pat {
                    Pat::Reference(p) => Some(at(&p.pat)),
                    _ => None,
                };
                if let (Expr::Array(_), Some(element)) = (&*init.expr, &element) {
                    let list = edits.text(&at(&init.expr)).to_string();
                    let mutable = matches!(&l.pat, Pat::Ident(p) if p.mutability.is_some());
                    if between == 0 && !mutable && list.len() < LINE && !list.contains('\n') {
                        let part = at(&stmts[made]);
                        let line = text[..part.start].rfind('\n').map_or(0, |n| n + 1);
                        edits.without(line..part.end);
                        edits.put(at(&f.expr), list);
                    } else {
                        edits.put(at(&f.expr), name.to_string());
                    }
                    edits.put(at(&f.pat), edits.text(element).to_string());
                    changed.insert(function.clone());
                    continue;
                }
                let ty = types.of(&r.expr, &locals);
                let is_list = |ty: &Type| type_name(ty).is_some_and(|t| t == "Vec");
                if !(ty.as_ref().is_some_and(is_list) || is_made(&init.expr)) {
                    continue;
                }
                let Some(element) = element else { continue };
                edits.put(at(&f.expr), name.to_string());
                edits.put(at(&f.pat), edits.text(&element).to_string());
                changed.insert(function.clone());
            }
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

fn pattern_name(p: &Pat) -> Option<&syn::Ident> {
    match p {
        Pat::Ident(i) if i.by_ref.is_none() => Some(&i.ident),
        Pat::Type(t) => pattern_name(&t.pat),
        _ => None,
    }
}

/// Whether it makes a list, and is not a loan of one.
fn is_made(e: &Expr) -> bool {
    match bare(e) {
        Expr::Macro(m) => m.mac.path.is_ident("vec"),
        Expr::Call(c) => c.func.to_token_stream().to_string().starts_with("Vec :: "),
        Expr::MethodCall(m) => m.method == "to_vec",
        _ => false,
    }
}

#[derive(Default)]
struct Blocks<'a> {
    all: Vec<&'a [Stmt]>,
}

impl<'a> crate::visit::Visit<'a> for Blocks<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.all.push(&b.stmts);
        crate::visit::visit_block(self, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_takes_the_list_that_nobody_needs_after_it() {
        let text = "fn f(all: &A, more: &[i32]) -> i32 {
    let sizes = [1, 2, 3];
    let mut words: Vec<&str> = all.words();
    words.sort();
    for &size in &sizes {
        g(size);
    }
    for &word in &words {
        g(word.len());
    }
    let last = vec![1, 2];
    for &x in &last {
        g(x);
    }
    let of = more;
    for &x in of {
        g(x);
    }
    last.len()
}
";
        let new = text
            .replace("    let sizes = [1, 2, 3];\n", "")
            .replace("for &size in &sizes", "for size in [1, 2, 3]")
            .replace("for &word in &words", "for word in words");
        assert_eq!(taking(text, &HashSet::new()).map(|(new, _)| new), Some(new));
    }
}
