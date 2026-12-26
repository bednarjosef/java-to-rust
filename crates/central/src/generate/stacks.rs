//! A queue that only one end of is used is a stack, and a stack is a `Vec`: `stack.push(x)` and
//! `stack.pop()` for `stack.push_front(x)` and `stack.pop_front()`.

use super::edits::{At, Edits, at};
use super::syntax::{
    all_fields, all_functions, all_times, arguments, bare, is_name, parsed, times, type_name,
};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// What a queue's method is for a stack, if it is about the front or about all of it.
const METHODS: [(&str, &str); 8] = [
    ("push_front", "push"),
    ("pop_front", "pop"),
    ("front", "last"),
    ("front_mut", "last_mut"),
    ("is_empty", "is_empty"),
    ("len", "len"),
    ("clear", "clear"),
    ("iter", "iter().rev"),
];

/// The uses of a place that a stack has as well.
struct Uses<'a> {
    is_it: &'a dyn Fn(&Expr) -> bool,
    /// How many there are, and how many of them put something in front.
    found: usize,
    pushed: usize,
    edits: Vec<(At, String)>,
}

impl Uses<'_> {
    /// `VecDeque::new()`, or one with a first element.
    fn made(&mut self, e: &Expr) -> bool {
        let Expr::Call(c) = bare(e) else { return false };
        let Expr::Path(p) = &*c.func else { return false };
        let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
        let first = match c.args.first().map(bare) {
            None => None,
            Some(Expr::Array(a)) if a.elems.len() == 1 => Some(at(&a.elems[0])),
            Some(_) => return false,
        };
        let new = names == ["VecDeque", "new"] && first.is_none();
        if !new && (names != ["VecDeque", "from"] || first.is_none()) {
            return false;
        }
        match first {
            Some(first) => {
                let whole = at(bare(e));
                self.edits.push((whole.start..first.start, "vec![".into()));
                self.edits.push((first.end..whole.end, "]".into()));
            }
            None => self.edits.push((at(&p.path.segments[0].ident), "Vec".into())),
        }
        true
    }

    /// `VecDeque<T>`.
    fn typed(&mut self, ty: &syn::Type) -> bool {
        let syn::Type::Path(p) = ty else { return false };
        let queue = p.path.segments.len() == 1 && p.path.segments[0].ident == "VecDeque";
        if queue {
            self.edits.push((at(&p.path.segments[0].ident), "Vec".into()));
        }
        queue
    }
}

impl<'ast> Visit<'ast> for Uses<'_> {
    fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
        if (self.is_it)(bare(&m.receiver))
            && let Some((name, other)) = METHODS.iter().find(|(name, _)| m.method == name)
        {
            self.found += 1;
            self.pushed += usize::from(*name == "push_front");
            self.edits.push((at(&m.method), other.to_string()));
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_for_loop(&mut self, l: &'ast syn::ExprForLoop) {
        if let Expr::Reference(r) = bare(&l.expr)
            && r.mutability.is_none()
            && (self.is_it)(bare(&r.expr))
        {
            self.found += 1;
            let (whole, place) = (at(bare(&l.expr)), at(&r.expr));
            self.edits.push((whole.start..place.start, String::new()));
            self.edits.push((place.end..place.end, ".iter().rev()".into()));
        }
        visit::visit_expr_for_loop(self, l);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        for e in arguments(m).into_iter().flatten() {
            self.visit_expr(e);
        }
    }
}

/// The program with stacks for such queues, if there are some, and the functions that changed.
pub fn stacked(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    if !text.contains("push_front") {
        return None;
    }
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    let called =
        |(of, _, sig, _): (String, bool, &syn::Signature, &syn::Block)| format!("{of}::{}", sig.ident);
    for (of, of_trait, sig, block) in all_functions(&file) {
        let function = called((of, of_trait, sig, block));
        if refused.contains(&function) {
            continue;
        }
        let mut locals = Locals::default();
        locals.visit_block(block);
        for (name, ty, init) in locals.found {
            let is_it = |e: &Expr| is_name(e, &name.to_string());
            let mut uses = Uses { is_it: &is_it, found: 0, pushed: 0, edits: Vec::new() };
            if !uses.made(init) || ty.is_some_and(|ty| !uses.typed(ty)) {
                continue;
            }
            uses.visit_block(block);
            let all = times(block.to_token_stream(), name) + times(sig.to_token_stream(), name);
            if uses.pushed > 0 && uses.found + 1 == all {
                uses.edits.into_iter().for_each(|(at, text)| edits.put(at, text));
                if let Some((first, push)) = first_push(block, init, name) {
                    edits.instead(at(init), format!("vec![{}]", &text[first]));
                    edits.without(push);
                }
                changed.insert(function.clone());
            }
        }
    }
    let mut named: HashMap<String, usize> = HashMap::new();
    for (_, fields) in all_fields(&file) {
        for f in fields.iter().filter_map(|f| f.ident.as_ref()) {
            *named.entry(f.to_string()).or_default() += 1;
        }
    }
    let named_at_all = std::cell::OnceCell::new();
    for (_, fields) in all_fields(&file) {
        for f in fields {
            let Some(name) = f.ident.as_ref().filter(|n| named[&n.to_string()] == 1) else { continue };
            let is_it = |e: &Expr| matches!(e, Expr::Field(x) if matches!(&x.member, syn::Member::Named(n) if n == name));
            let mut uses = Uses { is_it: &is_it, found: 0, pushed: 0, edits: Vec::new() };
            if type_name(&f.ty).is_none_or(|n| n != "VecDeque") || !uses.typed(&f.ty) {
                continue;
            }
            uses.visit_file(&file);
            let mut given = Given { name, found: Vec::new() };
            given.visit_file(&file);
            let refused = all_functions(&file).any(|f| refused.contains(&called(f)));
            let made = !refused && given.found.iter().all(|e| uses.made(e));
            let all = named_at_all.get_or_init(|| all_times(file.to_token_stream()))[&name.to_string()];
            if made && uses.pushed > 0 && uses.found + given.found.len() + 1 == all {
                uses.edits.into_iter().for_each(|(at, text)| edits.put(at, text));
                changed.extend(all_functions(&file).map(called));
            }
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

/// What the statement after the one that makes the queue puts into it, and that statement.
fn first_push(block: &syn::Block, init: &Expr, name: &syn::Ident) -> Option<(At, At)> {
    struct Find<'a> {
        init: At,
        name: &'a syn::Ident,
        found: Option<(At, At)>,
    }
    impl<'a> Visit<'a> for Find<'_> {
        fn visit_block(&mut self, b: &'a syn::Block) {
            for pair in b.stmts.windows(2) {
                if let [Stmt::Local(l), next @ Stmt::Expr(Expr::MethodCall(m), Some(_))] = pair
                    && l.init.as_ref().is_some_and(|i| at(&*i.expr) == self.init)
                    && is_name(&m.receiver, &self.name.to_string())
                    && m.method == "push_front"
                    && times(m.args.to_token_stream(), self.name) == 0
                {
                    self.found = Some((at(&m.args), at(next)));
                }
            }
            visit::visit_block(self, b);
        }
    }
    let mut find = Find { init: at(init), name, found: None };
    find.visit_block(block);
    find.found.filter(|_| matches!(bare(init), Expr::Call(c) if c.args.is_empty()))
}

/// The locals with a value: `let mut stack: VecDeque<T> = VecDeque::new();`.
#[derive(Default)]
struct Locals<'a> {
    found: Vec<(&'a syn::Ident, Option<&'a syn::Type>, &'a Expr)>,
}

impl<'a> Visit<'a> for Locals<'a> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        if let Stmt::Local(l) = s
            && let Some(init) = &l.init
        {
            let (pat, ty) = match &l.pat {
                Pat::Type(t) => (&*t.pat, Some(&*t.ty)),
                pat => (pat, None),
            };
            if let Pat::Ident(name) = pat {
                self.found.push((&name.ident, ty, &init.expr));
            }
        }
        visit::visit_stmt(self, s);
    }
}

/// What new objects have in a field.
struct Given<'a> {
    name: &'a syn::Ident,
    found: Vec<&'a Expr>,
}

impl<'a> Visit<'a> for Given<'a> {
    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        if matches!(&f.member, syn::Member::Named(n) if n == self.name) && f.colon_token.is_some() {
            self.found.push(&f.expr);
        }
        visit::visit_field_value(self, f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(body: &str) -> Option<String> {
        stacked(&format!("fn f() {{\n{body}\n}}\n"), &HashSet::new()).map(|(text, _)| text)
    }

    #[test]
    fn a_queue_with_one_end() {
        let new = after(
            "let mut s: VecDeque<i32> = VecDeque::new();\ns.push_front(1);\nfor x in &s {}\ns.pop_front();",
        );
        let new = new.expect("it is a stack");
        assert!(
            new.contains("let mut s: Vec<i32> = vec![1];\nfor x in s.iter().rev() {}\ns.pop();"),
            "{new}"
        );
    }

    #[test]
    fn a_queue_with_two() {
        assert_eq!(after("let mut s = VecDeque::new();\ns.push_front(1);\ns.push_back(2);"), None);
        assert_eq!(after("let mut s = VecDeque::new();\ns.push_front(1);\ngiven(&s);"), None);
    }
}
