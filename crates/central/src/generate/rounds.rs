//! Steps that look at a function again for as long as they change it. All of the program is read once
//! for that, and then only the functions that changed.

use super::edits::{Edits, at};
use super::syntax::{all_functions, parsed};

/// A function of the program's, as it is in the text.
pub struct Function<'a> {
    /// The type that it is of, or nothing.
    pub of: &'a str,
    pub text: &'a str,
    pub sig: &'a syn::Signature,
    pub block: &'a syn::Block,
}

/// The program after a step was taken with each function, once for each of the kinds that the step has,
/// one after the other. The step gives what it changes: if that is nothing, it does not do so again.
pub fn each_function<K: Copy + PartialEq>(
    text: &str,
    kinds: &[K],
    step: &mut dyn for<'t> FnMut(&Function<'t>, K) -> Option<Edits<'t>>,
) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut any = false;
    for (of, _, sig, block) in all_functions(&file) {
        let whole = at(sig).start..at(block).end;
        // The function by itself, once it has changed.
        let mut now: Option<String> = None;
        let mut nothing = None;
        for kind in kinds {
            if nothing == Some(*kind) {
                continue;
            }
            let own = now.as_deref().map(syn::parse_str::<syn::ImplItemFn>).transpose();
            // It is for rustc to say what is wrong with it.
            let Ok(own) = own else { break };
            let own = own.as_ref().zip(now.as_deref());
            let f = match own {
                Some((f, text)) => Function { of: &of, text, sig: &f.sig, block: &f.block },
                None => Function { of: &of, text, sig, block },
            };
            if let Some(edits) = step(&f, *kind) {
                let part = if own.is_some() { 0..f.text.len() } else { whole.clone() };
                (now, nothing) = (Some(edits.rendered(&part)), None);
            } else {
                nothing = Some(*kind);
            }
        }
        if let Some(new) = now {
            any = true;
            edits.put(whole, new);
        }
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_is_looked_at_for_as_long_as_it_changes() {
        let text = "fn one() {\n    3;\n}\n\nimpl Two {\n    pub fn two(&self) {\n        1;\n    }\n}\n";
        let mut looks = 0;
        let new = each_function(text, &[1, 1, 1, 1, 2, 2], &mut |f, by| {
            looks += 1;
            let first = at(&f.block.stmts[0]);
            let n = f.text[first.start..first.end - 1].parse::<usize>().ok().filter(|n| *n >= by)?;
            let mut edits = Edits::new(f.text);
            edits.put(first, if n == by { "none;".to_string() } else { format!("{};", n - by) });
            Some(edits)
        });
        assert_eq!(new, Some(text.replace("3;", "none;").replace("1;", "none;")));
        // Four and one, and two and one.
        assert_eq!(looks, 8);
    }
}
