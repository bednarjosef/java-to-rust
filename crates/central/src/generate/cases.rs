//! One name for the case of an enum that an object is. Where all that a function does with
//! `let value = &mut values[id];` is to ask for `value.object()` and `value.object_mut()` again and
//! again, `let object = values[id].object_mut();` is what it needs.

use super::arms::Functions;
use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_name, names_in, parsed, times};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, ExprMethodCall, Local, Pat, Stmt};

const CHANGING: &str = "_mut";

/// The program with such names, but in the functions that are `refused`.
pub fn cases(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let kinds: HashSet<String> =
        all_functions(&file).filter(|f| gives_case(f.3)).map(|f| f.2.ident.to_string()).collect();
    if kinds.is_empty() {
        return None;
    }
    let named = Functions::of(text);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        if named.at(at(sig).start).is_some_and(|f| refused.contains(&f)) {
            continue;
        }
        let mut look = Look { kinds: &kinds, lets: Vec::new(), asked: HashMap::new(), counts: Vec::new() };
        look.visit_block(block);
        let mut names = HashSet::new();
        names_in(sig.to_token_stream(), &mut names);
        names_in(block.to_token_stream(), &mut names);
        for l in &look.lets {
            let Some((name, init)) = lent(l) else { continue };
            let asked = look.asked.get(&name.to_string()).map(Vec::as_slice).unwrap_or_default();
            let Some(first) = asked.first() else { continue };
            let case = first.kind.strip_suffix(CHANGING).unwrap_or(&first.kind).to_string();
            let other = |a: &&Asked| a.kind.strip_suffix(CHANGING).unwrap_or(&a.kind) != case;
            // Its own name once, and nothing else is done with it.
            if asked.len() < 2
                || asked.iter().any(|a| other(&a))
                || times(block.to_token_stream(), name) != asked.len() + 1
                || times(sig.to_token_stream(), name) > 0
                || *name != case && names.contains(&case)
            {
                continue;
            }
            let kind = asked.iter().find(|a| a.kind != case).map_or(&case, |a| &a.kind);
            edits.put(at(name), case.clone());
            edits.put(at(init), format!("{}.{kind}()", &text[at(&*init.expr)]));
            asked.iter().for_each(|a| edits.put(a.at.clone(), case.clone()));
            for (count, part, arg, length) in look.counts.iter().filter(|c| *c.3.0 == *name) {
                // What was asked before the case was lent to change is asked where it is needed.
                if times(block.to_token_stream(), count) == 2 {
                    edits.without(part.clone());
                    edits.put(arg.clone(), format!("{case}.{}.len()", length.1));
                }
            }
            names.insert(case);
            found = true;
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

fn gives_case(block: &syn::Block) -> bool {
    kind_given(block).is_some()
}

/// `Object` for `match self { Self::Object(object) => object, _ => unreachable!() }`.
pub fn kind_given(block: &syn::Block) -> Option<String> {
    let [Stmt::Expr(Expr::Match(m), None)] = &block.stmts[..] else { return None };
    let [one, other] = &m.arms[..] else { return None };
    let Pat::TupleStruct(p) = &one.pat else { return None };
    let bound = match p.elems.first() {
        Some(Pat::Ident(i)) if p.elems.len() == 1 => i.ident.to_string(),
        _ => return None,
    };
    let is = is_name(&m.expr, "self")
        && is_name(&one.body, &bound)
        && matches!(other.pat, Pat::Wild(_))
        && matches!(&*other.body, Expr::Macro(m) if m.mac.path.is_ident("unreachable"));
    is.then(|| p.path.segments.last().map(|s| s.ident.to_string())).flatten()
}

/// `let value = &mut values[id];`
fn lent(l: &Local) -> Option<(&syn::Ident, &syn::ExprReference)> {
    let Pat::Ident(name) = &l.pat else { return None };
    let Expr::Reference(init) = &*l.init.as_ref().filter(|i| i.diverge.is_none())?.expr else { return None };
    let place = matches!(&*init.expr, Expr::Index(_) | Expr::Field(_));
    (place && name.by_ref.is_none() && name.mutability.is_none()).then_some((&name.ident, init))
}

/// A question for the case that an object is.
struct Asked {
    kind: String,
    at: At,
}

struct Look<'a> {
    kinds: &'a HashSet<String>,
    lets: Vec<&'a Local>,
    asked: HashMap<String, Vec<Asked>>,
    /// How many there are of something, asked just for the next statement: the name and the place of
    /// that, where it is given to something, and the object and the field that are asked.
    counts: Vec<(&'a syn::Ident, At, At, (&'a syn::Ident, String))>,
}

impl Look<'_> {
    /// `names` of `value.object().names`
    fn part<'e>(&self, e: &'e Expr) -> Option<(&'e syn::Ident, String)> {
        let Expr::Field(f) = e else { return None };
        let Expr::MethodCall(m) = &*f.base else { return None };
        let Expr::Path(p) = &*m.receiver else { return None };
        let own = m.args.is_empty() && self.kinds.contains(&m.method.to_string());
        own.then_some(())?;
        Some((p.path.get_ident()?, f.member.to_token_stream().to_string()))
    }
}

impl<'a> Visit<'a> for Look<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for pair in b.stmts.windows(2) {
            if let [Stmt::Local(l), Stmt::Expr(Expr::MethodCall(m), _)] = pair
                && let (Pat::Ident(count), Some(init)) = (&l.pat, &l.init)
                && let Expr::MethodCall(len) = &*init.expr
                && len.method == "len"
                && let Some(asked) = self.part(&len.receiver)
                && let Some(changed) = self.part(&m.receiver)
                && asked.0 == changed.0
                && asked.1 != changed.1
                && m.args.iter().all(super::syntax::still)
                && let Some(arg) = m.args.iter().find(|a| is_name(a, &count.ident.to_string()))
            {
                self.counts.push((&count.ident, at(l), at(arg), asked));
            }
        }
        visit::visit_block(self, b);
    }

    fn visit_local(&mut self, l: &'a Local) {
        self.lets.push(l);
        visit::visit_local(self, l);
    }

    fn visit_expr_method_call(&mut self, m: &'a ExprMethodCall) {
        if let Expr::Path(p) = &*m.receiver
            && let Some(name) = p.path.get_ident()
            && let kind = m.method.to_string()
            && m.args.is_empty()
            && self.kinds.contains(&kind)
        {
            self.asked.entry(name.to_string()).or_default().push(Asked { kind, at: at(m) });
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for e in arguments(m).into_iter().flatten() {
            self.visit_expr(e);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_case_has_a_name() {
        let kinds = "impl Value {\nfn object(&self) -> &Object {\nmatch self {\nSelf::Object(object) => object,\n_ => unreachable!(),\n}\n}\n\nfn object_mut(&mut self) -> &mut Object {\nmatch self {\nSelf::Object(object) => object,\n_ => unreachable!(),\n}\n}\n}\n\n";
        let text = format!(
            "{kinds}fn add(id: usize, n: i32, values: &mut [Value]) {{\nlet value = &mut values[id];\nlet count = value.object().names.len();\nvalue.object_mut().table.add(n, count);\nvalue.object_mut().names.push(n);\nvalue.object_mut().last = n;\n}}\n"
        );
        let new = format!(
            "{kinds}fn add(id: usize, n: i32, values: &mut [Value]) {{\nlet object = values[id].object_mut();\nobject.table.add(n, object.names.len());\nobject.names.push(n);\nobject.last = n;\n}}\n"
        );
        assert_eq!(cases(&text, &HashSet::new()).as_deref(), Some(&*new));
        // Something else is done with it, too.
        let other = text.replace("let count", "value.seen();\nlet count");
        assert_eq!(cases(&other, &HashSet::new()), None);
    }
}
