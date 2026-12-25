//! A test that leaves where something is missing, as the pattern for what is there:
//! `let Some(target) = self.target(id) else { return };` for `let target = self.target(id);` and
//! `if target.is_none() { return; }`, where all that follows asks for `target.unwrap()`.

use super::arms::Functions;
use super::certain::copied;
use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, is_name, times_alone, type_name};
use super::typed::{Locals, Types, element};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{BinOp, Block, Expr, Pat, Stmt};

/// The longest text that is written twice where one of several tests becomes a pattern.
const SHORT: usize = 40;

/// The program with such patterns, but in the functions that are `refused`.
pub fn guarded(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let types = Types::new(&file);
    let copied = copied(&file);
    let named = Functions::of(text);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        if named.at(at(sig).start).is_some_and(|f| refused.contains(&f)) {
            continue;
        }
        let locals = Locals::new(&of, sig, block);
        let mut guards =
            Guards { types: &types, locals: &locals, copied: &copied, text, edits: &mut edits, found: false };
        guards.visit_block(block);
        found |= guards.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

struct Guards<'a, 't> {
    types: &'a Types,
    locals: &'a Locals<'a>,
    copied: &'a HashSet<String>,
    text: &'t str,
    edits: &'a mut Edits<'t>,
    found: bool,
}

/// A test that leaves: its parts, any of which does, and the block that does.
fn leaves(s: &Stmt) -> Option<(Vec<&Expr>, &Block)> {
    let Stmt::Expr(Expr::If(i), _) = s else { return None };
    let last = match i.then_branch.stmts.last()? {
        Stmt::Expr(e, _) => e,
        _ => return None,
    };
    let leaves = matches!(last, Expr::Return(_) | Expr::Break(_) | Expr::Continue(_));
    let mut parts = Vec::new();
    either(&i.cond, &mut parts);
    (leaves && i.else_branch.is_none()).then_some((parts, &i.then_branch))
}

fn either<'a>(e: &'a Expr, parts: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, BinOp::Or(_)) => {
            either(&b.left, parts);
            either(&b.right, parts);
        }
        _ => parts.push(e),
    }
}

/// Where `name.unwrap()` is asked for.
struct Asked<'a> {
    name: &'a str,
    found: Vec<At>,
}

impl<'e> Visit<'e> for Asked<'_> {
    fn visit_expr_method_call(&mut self, m: &'e syn::ExprMethodCall) {
        if m.method == "unwrap" && is_name(bare(&m.receiver), self.name) {
            self.found.push(at(m));
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'e syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

impl Guards<'_, '_> {
    /// The statements at `i` and after it, if they are the local and such a test.
    fn pattern(&mut self, body: &[Stmt], i: usize) -> Option<()> {
        let [Stmt::Local(l), test, rest @ ..] = &body[i..] else { return None };
        let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return None };
        if p.mutability.is_some() || p.by_ref.is_some() || init.diverge.is_some() {
            return None;
        }
        let (name, value) = (p.ident.to_string(), &*init.expr);
        let (parts, block) = leaves(test)?;
        let is_missing = |e: &Expr| matches!(bare(e), Expr::MethodCall(m) if m.method == "is_none" && is_name(&m.receiver, &name));
        let count = |code: &dyn ToTokens| times_alone(code.to_token_stream(), &p.ident);
        let which = parts.iter().position(|e| is_missing(e))?;
        let (before, after) = (&parts[..which], &parts[which + 1..]);
        let short = at(block).len() <= SHORT;
        let early = before.iter().any(|e| count(e) > 0);
        if early || parts.len() > 1 && !short || count(block) > 0 {
            return None;
        }
        let mut asked = Asked { name: &name, found: Vec::new() };
        after.iter().for_each(|e| asked.visit_expr(e));
        rest.iter().for_each(|s| asked.visit_stmt(s));
        let all = after.iter().map(|e| count(e)).chain(rest.iter().map(|s| count(s))).sum::<usize>();
        // What is behind a loan is not taken out of it, and what is not copied only once.
        let ty = self.types.of(value, self.locals)?;
        let is_copy = element(&ty).and_then(|t| type_name(&t)).is_some_and(|t| self.copied.contains(&t));
        let fits = type_name(&ty).is_some_and(|t| t == "Option")
            && !matches!(value, Expr::Reference(_))
            && (is_copy || matches!(value, Expr::Call(_) | Expr::MethodCall(_)) && all == 1);
        let blocks = matches!(value, Expr::If(_) | Expr::Match(_) | Expr::Block(_) | Expr::Struct(_));
        if !fits || blocks || all == 0 || asked.found.len() != all {
            return None;
        }
        let text = |of: At| &self.text[of];
        let tests = |parts: &[&Expr], edits: &Edits| {
            let (from, to) = (at(parts[0]).start, at(parts[parts.len() - 1]).end);
            format!("if {} {}\n", edits.rendered(&(from..to)), text(at(block)))
        };
        for place in &asked.found {
            self.edits.put(place.clone(), name.clone());
        }
        let first = if before.is_empty() { String::new() } else { tests(before, self.edits) };
        let last = if after.is_empty() { String::new() } else { tests(after, self.edits) };
        let value = self.edits.rendered(&at(value));
        let code = format!("{first}let Some({name}) = {value} else {};\n{last}", text(at(block)));
        self.edits.instead(at(l).start..at(test).end, code.trim_end());
        self.found = true;
        Some(())
    }
}

impl<'a> Visit<'a> for Guards<'_, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        // What is inside of a statement comes first: the text around it is made of it.
        visit::visit_block(self, b);
        for i in (0..b.stmts.len()).rev() {
            self.pattern(&b.stmts, i);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "struct Unit {\ntarget: Option<usize>,\nname: Option<String>,\n}\n\n";

    fn check(body: &str, new: Option<&str>) {
        let whole = |body: &str| format!("{HEAD}fn aim(units: &[Unit], id: usize) {{\n{body}\n}}\n");
        let found = guarded(&whole(body), &HashSet::new());
        assert_eq!(found, new.map(whole));
    }

    #[test]
    fn what_is_asked_for_after_a_test_gets_its_name() {
        check(
            "let target = units[id].target;\nif target.is_none() {\nreturn;\n}\nunits[target.unwrap()].target();",
            Some("let Some(target) = units[id].target else {\nreturn;\n};\nunits[target].target();"),
        );
        // Something else is done with it.
        check(
            "let target = units[id].target;\nif target.is_none() {\nreturn;\n}\nshoot(target.unwrap(), target);",
            None,
        );
        check("let target = units[id].target;\nif target.is_none() {\nreturn;\n}\nshoot(id);", None);
    }

    #[test]
    fn other_tests_stay_where_they_are() {
        check(
            "let target = units[id].target;\nif id > 3 || target.is_none() || target.unwrap() == id {\nreturn;\n}\nshoot(target.unwrap());",
            Some(
                "if id > 3 {\nreturn;\n}\nlet Some(target) = units[id].target else {\nreturn;\n};\nif target == id {\nreturn;\n}\nshoot(target);",
            ),
        );
    }

    #[test]
    fn what_is_not_copied_stays() {
        check(
            "let name = units[id].name;\nif name.is_none() {\nreturn;\n}\nshow(name.unwrap());\nshow(name.unwrap());",
            None,
        );
    }
}
