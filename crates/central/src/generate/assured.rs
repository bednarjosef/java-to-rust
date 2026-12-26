//! What was there once is there from then on: where several `target.unwrap()` come one after the other,
//! the first of them that is worked out in any case is `let target = target.unwrap();`.

use super::edits::{At, Edits, at};
use super::shorter::{only, some_name};
use super::steady::each_function;
use super::syntax::{arguments, goes_first, is_name, names_in, parsed, renamed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Block, Expr, Pat, Stmt};

/// How often a value has to be asked for like that.
const OFTEN: usize = 2;

/// How many names a function gets like that at most.
const MOST: usize = 12;

/// The program with such names.
pub fn assured(text: &str) -> Option<String> {
    let file = parsed(text)?;
    each_function(text, &file, &HashSet::new(), |_, text| {
        let mut now = text.to_string();
        for _ in 0..MOST {
            let Some(new) = one(&now) else { break };
            now = new;
        }
        (now != text).then_some(now)
    })
}

/// The function with one more name.
fn one(text: &str) -> Option<String> {
    let f: syn::ImplItemFn = syn::parse_str(text).ok()?;
    let mut all = Blocks::default();
    all.visit_impl_item_fn(&f);
    all.blocks.iter().find_map(|b| {
        let mut tried = HashSet::new();
        b.stmts.iter().enumerate().find_map(|(i, s)| {
            let mut asked = Asked(Vec::new());
            asked.visit_stmt(s);
            let first = |(name, part): &(String, At)| {
                !all.changing.contains(name) && goes_first(s, part) && tried.insert(name.clone())
            };
            let names: Vec<String> = asked.0.into_iter().filter(first).map(|(name, _)| name).collect();
            names.into_iter().find_map(|name| from_here(text, b, i, &name))
        })
    })
}

/// The function with the name from a statement of the block on.
fn from_here(text: &str, b: &Block, i: usize, name: &str) -> Option<String> {
    let mut rest = Rest { text, name, edits: Edits::new(text), times: 0, whole: 0, fine: true };
    rest.list(&b.stmts[i..]);
    if !rest.fine || rest.times < OFTEN || rest.whole >= rest.times {
        return None;
    }
    let mut edits = rest.edits;
    // It can be so from the start, if that is right before.
    let made = i.checked_sub(1).and_then(|i| match &b.stmts[i] {
        Stmt::Local(l) if matches!(&l.pat, Pat::Ident(p) if p.ident == name) => l.init.as_ref(),
        _ => None,
    });
    let made = made.filter(|m| m.diverge.is_none()).map(|m| &*m.expr);
    match made {
        Some(e @ (Expr::Field(_) | Expr::Index(_) | Expr::MethodCall(_) | Expr::Call(_))) => {
            edits.put(at(e).end..at(e).end, ".unwrap()");
        }
        _ => {
            let start = at(&b.stmts[i]).start;
            edits.put(start..start, format!("let {name} = {name}.unwrap();\n"));
        }
    }
    Some(edits.rendered(&(0..text.len())))
}

/// The blocks of a function, the outer ones first, and the names of what can get another value.
#[derive(Default)]
struct Blocks<'a> {
    blocks: Vec<&'a Block>,
    changing: HashSet<String>,
}

impl<'a> Visit<'a> for Blocks<'a> {
    fn visit_block(&mut self, b: &'a Block) {
        self.blocks.push(b);
        visit::visit_block(self, b);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        if p.mutability.is_some() || p.by_ref.is_some() {
            self.changing.insert(p.ident.to_string());
        }
        visit::visit_pat_ident(self, p);
    }
}

/// `name.unwrap()`, and the name.
fn unwrapped(e: &Expr) -> Option<String> {
    let Expr::MethodCall(m) = e else { return None };
    let Expr::Path(p) = &*m.receiver else { return None };
    (m.method == "unwrap").then(|| p.path.get_ident().map(ToString::to_string)).flatten()
}

/// The names that are asked for what they have, each with its place.
struct Asked(Vec<(String, At)>);

impl<'a> Visit<'a> for Asked {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some(name) = unwrapped(e) {
            self.0.push((name, at(e)));
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// What the name is used for from a place on, where it stands for what is there.
struct Rest<'t> {
    text: &'t str,
    name: &'t str,
    edits: Edits<'t>,
    /// How often it is asked for what it has, and how often it is used as something that can be missing.
    times: usize,
    whole: usize,
    /// Whether all of it can be said of what is there.
    fine: bool,
}

/// Whether the pattern gives something the name.
fn binds(pat: &Pat, name: &str) -> bool {
    struct Binds<'n>(&'n str, bool);
    impl<'a> Visit<'a> for Binds<'_> {
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            self.1 |= p.ident == self.0;
            visit::visit_pat_ident(self, p);
        }
    }
    let mut all = Binds(name, false);
    all.visit_pat(pat);
    all.1
}

/// The conditions that have to hold, one after the other.
fn all_of(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => [all_of(&b.left), all_of(&b.right)].concat(),
        e => vec![e],
    }
}

/// `y` of `Some(y)`.
fn there(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Call(c) if is_name(&c.func, "Some") && c.args.len() == 1 => c.args.first(),
        _ => None,
    }
}

impl<'t> Rest<'t> {
    fn is(&self, e: &Expr) -> bool {
        is_name(e, self.name)
    }

    /// Statements, up to one that gives something else the name.
    fn list(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            if let Stmt::Local(l) = s
                && self.says_again(l)
            {
                self.edits.without(at(s));
                self.times += 1;
                break;
            }
            self.visit_stmt(s);
            if matches!(s, Stmt::Local(l) if binds(&l.pat, self.name)) {
                break;
            }
        }
    }

    /// `let target = target.unwrap();`, and `let Some(target) = target else { .. };`
    fn says_again(&self, l: &syn::Local) -> bool {
        let Some(i) = &l.init else { return false };
        match &l.pat {
            Pat::Ident(p) if p.mutability.is_none() && p.ident == self.name => {
                unwrapped(&i.expr).is_some_and(|n| n == self.name)
            }
            p => some_name(p).is_some_and(|n| n == self.name) && i.diverge.is_some() && self.is(&i.expr),
        }
    }

    /// `if let Some(target) = target && near`, which is only `if near` then. Says whether it was that.
    fn condition(&mut self, i: &syn::ExprIf) -> bool {
        let all = all_of(&i.cond);
        let known = |e: &Expr| matches!(e, Expr::Let(l) if self.is(&l.expr));
        let Some(n) = all.iter().position(|e| known(e)) else { return false };
        let Expr::Let(l) = all[n] else { return false };
        if all.len() == 1 || some_name(&l.pat).is_none_or(|n| n != self.name) {
            self.fine = false;
            return true;
        }
        all[..n].iter().for_each(|e| self.visit_expr(e));
        let part = match n {
            0 => at(all[0]).start..at(all[1]).start,
            n => at(all[n - 1]).end..at(all[n]).end,
        };
        self.edits.put(part, "");
        if let Some((_, other)) = &i.else_branch {
            self.visit_expr(other);
        }
        true
    }

    /// `near(target)` for `target.is_some_and(|it| near(it))`.
    fn asks(&mut self, m: &syn::ExprMethodCall) -> Option<String> {
        let Some(Expr::Closure(f)) = m.args.first() else { return None };
        let [Pat::Ident(it)] = &f.inputs.iter().collect::<Vec<_>>()[..] else { return None };
        let body = match &*f.body {
            Expr::Block(b) => only(&b.block)?,
            body => body,
        };
        if m.method != "is_some_and" {
            return None;
        }
        let of = it.ident.to_string();
        let mut edits = Edits::new(self.text);
        if of != self.name {
            let mut words = HashSet::new();
            names_in(body.to_token_stream(), &mut words);
            if words.contains(self.name) {
                return None;
            }
            renamed(body.to_token_stream(), &of, self.name, &mut edits);
        }
        let new = edits.rendered(&at(body));
        Some(if matches!(body, Expr::Binary(_)) { format!("({new})") } else { new })
    }
}

impl<'a> Visit<'a> for Rest<'_> {
    fn visit_block(&mut self, b: &'a Block) {
        self.list(&b.stmts);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        if unwrapped(e).is_some_and(|n| n == self.name) {
            self.edits.put(at(e), self.name);
            self.times += 1;
            return;
        }
        match e {
            e if self.is(e) => {
                self.edits.put(at(e), format!("Some({})", self.name));
                self.whole += 1;
            }
            Expr::MethodCall(m) if self.is(&m.receiver) => match self.asks(m) {
                Some(new) => self.edits.put(at(e), new),
                None => self.fine = false,
            },
            Expr::If(i) if self.condition(i) => {}
            Expr::Let(l) if self.is(&l.expr) => self.fine = false,
            Expr::Match(m) if self.is(&m.expr) => self.fine = false,
            Expr::Reference(r) if self.is(&r.expr) => self.fine = false,
            Expr::Binary(b) if self.is(&b.left) && there(&b.right).is_some() => {
                self.edits.put(at(&b.left), self.name);
                let other = there(&b.right).expect("it is one");
                self.edits.put(at(&b.right), &self.text[at(other)]);
            }
            Expr::Closure(c) if c.inputs.iter().any(|p| binds(p, self.name)) => {}
            Expr::ForLoop(l) if binds(&l.pat, self.name) => self.visit_expr(&l.expr),
            e => visit::visit_expr(self, e),
        }
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        if !binds(&a.pat, self.name) {
            visit::visit_arm(self, a);
        }
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        // `let Some(target) = target else { .. }`
        if l.init.as_ref().is_some_and(|i| i.diverge.is_some() && self.is(&i.expr)) {
            self.fine = false;
        }
        visit::visit_local(self, l);
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        if f.colon_token.is_none() && self.is(&f.expr) {
            self.edits.put(at(f), format!("{0}: Some({0})", self.name));
            self.whole += 1;
            return;
        }
        visit::visit_field_value(self, f);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        // A text can have the name in it.
        self.fine &= !self.text[at(m)].contains(&format!("{{{}", self.name));
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(body: &str) -> String {
        let text = format!("fn f(target: Option<Id>, units: &[Unit]) -> i32 {{\n{body}\n}}\n");
        assured(&text).map_or("the same".to_string(), |new| {
            let new = new.strip_prefix("fn f(target: Option<Id>, units: &[Unit]) -> i32 {\n");
            new.and_then(|n| n.strip_suffix("\n}\n")).expect("the function").to_string()
        })
    }

    #[test]
    fn what_was_there_is_there_from_then_on() {
        assert_eq!(
            of("if units.len() > 2 && hit(target.unwrap()) { return 1; }\n\
                let id = units[target.unwrap()].id;\n\
                if id > 2 && let Some(target) = target && units[target].far { return 2; }\n\
                if target.is_some_and(|it| { units[it].near }) { show(target); }\n\
                let Some(target) = target else { return 3; };\n\
                units[target].x"),
            "if units.len() > 2 && hit(target.unwrap()) { return 1; }\n\
             let target = target.unwrap();\n\
             let id = units[target].id;\n\
             if id > 2 && units[target].far { return 2; }\n\
             if units[target].near { show(Some(target)); }\n\
             units[target].x"
        );
    }

    #[test]
    fn it_can_be_there_from_the_start() {
        assert_eq!(
            of("let next = units[0].next;\nlet a = units[next.unwrap()].x;\na + units[next.unwrap()].y"),
            "let next = units[0].next.unwrap();\nlet a = units[next].x;\na + units[next].y"
        );
    }

    #[test]
    fn what_can_be_missing_stays() {
        for body in [
            // Only one of the ways needs it.
            "if units.is_empty() { hit(target.unwrap()) } else { hit(target.unwrap()) }",
            // Something asks whether it is there.
            "hit(target.unwrap());\nif target.is_none() { return 1; }\nhit(target.unwrap())",
            // It gets another value.
            "let mut a = target;\nhit(a.unwrap());\na = next(a);\nhit(a.unwrap())",
            "show(target);\nhit(target.unwrap())",
        ] {
            assert_eq!(of(body), "the same", "{body}");
        }
    }
}
