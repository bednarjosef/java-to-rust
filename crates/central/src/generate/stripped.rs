//! What stands behind the start of a text, or before its end, comes with the question whether the text
//! starts or ends like that.
//!
//! ```text
//! if part.starts_with("cost=") {                 if let Some(cost) = part.strip_prefix("cost=") {
//!     let cost = &part[5..];
//! ```
//!
//! What stands before a mark and behind it are what the text splits into there:
//!
//! ```text
//! if let Some(at) = line.find(':') {             if let Some((key, value)) = line.split_once(':') {
//!     add(&line[..at], &line[at + 1..]);             add(key, value);
//! ```

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, is_assignment, names_in, parsed, times};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{BinOp, Block, Expr, Pat, Stmt};

/// What the rest of a text is called, where the program has no name for it, and the two parts of one.
const NAMES: [&str; 3] = ["rest", "remaining", "inner"];
const PARTS: [&str; 2] = ["before", "after"];

/// How often the program is looked at again: one such question can stand behind another one.
const ROUNDS: usize = 3;

pub fn stripped(text: &str) -> Option<String> {
    let mut now = None;
    for _ in 0..ROUNDS {
        let Some(next) = once(now.as_deref().unwrap_or(text)) else { break };
        now = Some(next);
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut any = false;
    for (_, _, _, block) in all_functions(&file) {
        let mut names = HashSet::new();
        names_in(block.to_token_stream(), &mut names);
        let free = NAMES.into_iter().find(|n| !names.contains(*n));
        let both = PARTS.iter().all(|n| !names.contains(*n));
        let mut look = Look { text, free, both, found: Vec::new() };
        look.visit_block(block);
        any |= !look.found.is_empty();
        look.found
            .into_iter()
            .for_each(|(at, new)| if new.is_empty() { edits.without(at) } else { edits.instead(at, new) });
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

struct Look<'t> {
    text: &'t str,
    free: Option<&'static str>,
    /// Whether the names for two parts are free.
    both: bool,
    found: Vec<(At, String)>,
}

/// A question whether a text starts, or ends, with something.
struct Asked<'a> {
    /// The text that is asked about.
    of: &'a Expr,
    end: bool,
    with: &'a Expr,
}

fn asked(e: &Expr) -> Option<Asked<'_>> {
    let Expr::MethodCall(m) = bare(e) else { return None };
    let end = match m.method.to_string().as_str() {
        "starts_with" => false,
        "ends_with" => true,
        _ => return None,
    };
    let with = m.args.first().filter(|w| matches!(w, Expr::Lit(_) | Expr::Path(_)))?;
    is_place(&m.receiver).then_some(Asked { of: &m.receiver, end, with })
}

fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p.path.get_ident().is_some(),
        Expr::Field(f) => is_place(&f.base),
        _ => false,
    }
}

fn all<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, BinOp::And(_)) => {
            all(&b.left, out);
            all(&b.right, out);
        }
        _ => out.push(e),
    }
}

impl<'t> Look<'t> {
    fn at(&self, e: &(impl syn::spanned::Spanned + 'static)) -> &'t str {
        &self.text[at(e)]
    }

    /// Whether the number is as long as the text is.
    fn as_long(&self, n: &Expr, with: &Expr) -> bool {
        match (bare(n), with) {
            (Expr::Lit(n), Expr::Lit(with)) => {
                let syn::Lit::Int(n) = &n.lit else { return false };
                let long = match &with.lit {
                    syn::Lit::Str(s) => s.value().len(),
                    syn::Lit::Char(c) => c.value().len_utf8(),
                    _ => return false,
                };
                n.base10_parse::<usize>().is_ok_and(|n| n == long)
            }
            (Expr::MethodCall(m), with) => m.method == "len" && self.at(&*m.receiver) == self.at(with),
            _ => false,
        }
    }

    /// Whether the expression is what is left of the text: `part[5..]`.
    fn is_rest(&self, e: &Expr, asked: &Asked) -> bool {
        let Expr::Index(i) = e else { return false };
        let Expr::Range(r) = bare(&i.index) else { return false };
        if self.at(&*i.expr) != self.at(asked.of) || !matches!(r.limits, syn::RangeLimits::HalfOpen(_)) {
            return false;
        }
        match (&r.start, &r.end) {
            (Some(n), None) => !asked.end && self.as_long(n, asked.with),
            (None, Some(n)) if asked.end => {
                let Expr::Binary(b) = bare(n) else { return false };
                matches!(b.op, BinOp::Sub(_))
                    && matches!(bare(&b.left), Expr::MethodCall(m)
                        if m.method == "len" && self.at(&*m.receiver) == self.at(asked.of))
                    && self.as_long(&b.right, asked.with)
            }
            _ => false,
        }
    }

    /// `Some(rest) = part.strip_prefix("cost=")`, with what comes after it said with that name. The
    /// first statement can be one that gives it its name.
    fn taken(&self, asked: &Asked, after: &[&Expr], body: &[Stmt]) -> Option<(String, Vec<(At, String)>)> {
        if self.changes(asked.of, body) {
            return None;
        }
        let mut found = Vec::new();
        let named = body.first().and_then(names_part).filter(|(_, part)| self.is_rest(part, asked));
        let name = match named {
            Some((name, _)) => {
                found.push((at(&body[0]), String::new()));
                name
            }
            None => self.free?.to_string(),
        };
        let mut uses = Uses { look: self, asked, name: &name, found: Vec::new() };
        after.iter().for_each(|e| uses.visit_expr(e));
        body.iter().skip(found.len()).for_each(|s| uses.visit_stmt(s));
        found.extend(uses.found);
        let how = if asked.end { "strip_suffix" } else { "strip_prefix" };
        let question = format!("Some({name}) = {}.{how}({})", self.at(asked.of), self.at(asked.with));
        (!found.is_empty()).then_some((question, found))
    }

    fn changes(&self, of: &Expr, body: &[Stmt]) -> bool {
        let mut later = Later { look: self, of: self.at(of), changed: false };
        body.iter().for_each(|s| later.visit_stmt(s));
        later.changed
    }

    /// `(key, value) = line.split_once(':')`, for `at = line.find(':')` where nothing but the parts
    /// before and behind that place are of use.
    fn split(&self, place: &Pat, search: &Expr, body: &[Stmt]) -> Option<(String, Vec<(At, String)>)> {
        let Pat::Ident(place) = place else { return None };
        let Expr::MethodCall(m) = search else { return None };
        let how = match m.method.to_string().as_str() {
            "find" => "split_once",
            "rfind" => "rsplit_once",
            _ => return None,
        };
        let with = m.args.first().filter(|w| matches!(w, Expr::Lit(_) | Expr::Path(_)))?;
        if !is_place(&m.receiver) || self.changes(&m.receiver, body) {
            return None;
        }
        let mut halves =
            Halves { look: self, of: self.at(&*m.receiver), with, place: &place.ident, found: Vec::new() };
        body.iter().for_each(|s| halves.visit_stmt(s));
        let all: usize = body.iter().map(|s| times(s.to_token_stream(), &place.ident)).sum();
        let halves = halves.found;
        if halves.len() != all || !halves.iter().any(|h| h.1) {
            return None;
        }
        // Statements that only give the parts their names say what they are called.
        let mut found = Vec::new();
        let mut names = [None, None];
        for s in body.iter().take(2) {
            let Some((name, part)) = names_part(s) else { break };
            let Some((_, behind, _)) = halves.iter().find(|h| h.0 == at(part)) else { break };
            let slot = &mut names[usize::from(*behind)];
            if slot.is_some() {
                break;
            }
            *slot = Some(name);
            found.push((at(s), String::new()));
        }
        let said = found.clone();
        for (i, slot) in names.iter_mut().enumerate() {
            let own = |h: &&(At, bool, At)| {
                usize::from(h.1) == i && !said.iter().any(|(s, _)| s.start <= h.0.start && h.0.end <= s.end)
            };
            if slot.is_none() && halves.iter().any(|h| own(&h)) {
                *slot = self.both.then(|| PARTS[i].to_string());
                slot.as_ref()?;
            }
            for (_, _, whole) in halves.iter().filter(own) {
                found.push((whole.clone(), slot.clone().unwrap_or_default()));
            }
        }
        let [before, after] = names.map(|n| n.unwrap_or_else(|| "_".to_string()));
        let question = format!("({before}, {after}) = {}.{how}({})", self.at(&*m.receiver), self.at(with));
        Some((question, found))
    }

    /// The same for `let at = line.find(':').unwrap();`, and for `let Some(at) = .. else { return };`
    fn split_from(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Local(l) = &b.stmts[n] else { return None };
        let init = l.init.as_ref()?;
        let rest = &b.stmts[n + 1..];
        let (place, search) = match (&l.pat, &*init.expr, &init.diverge) {
            (Pat::TupleStruct(p), search, Some(_)) if p.path.is_ident("Some") => (p.elems.first()?, search),
            (place, Expr::MethodCall(m), None) if m.method == "unwrap" => (place, &*m.receiver),
            _ => return None,
        };
        let (question, mut found) = self.split(place, search, rest)?;
        let (names, search_new) = question.split_once(" = ")?;
        found.push((at(place), names.to_string()));
        found.push((at(search), search_new.to_string()));
        Some(found)
    }

    fn split_here(&self, i: &syn::ExprIf) -> Option<Vec<(At, String)>> {
        let Expr::Let(l) = &*i.cond else { return None };
        let Pat::TupleStruct(p) = &*l.pat else { return None };
        if !p.path.is_ident("Some") {
            return None;
        }
        let place = p.elems.first()?;
        let (question, mut found) = self.split(place, &l.expr, &i.then_branch.stmts)?;
        let (names, search) = question.split_once(" = ")?;
        found.push((at(place), names.to_string()));
        found.push((at(&*l.expr), search.to_string()));
        Some(found)
    }

    fn question(&self, i: &syn::ExprIf) -> Option<Vec<(At, String)>> {
        let mut parts = Vec::new();
        all(&i.cond, &mut parts);
        parts.iter().enumerate().find_map(|(n, part)| {
            let asked = asked(part)?;
            let (question, mut found) = self.taken(&asked, &parts[n + 1..], &i.then_branch.stmts)?;
            found.push((at(*part), format!("let {question}")));
            Some(found)
        })
    }

    /// `let Some(rest) = line.strip_prefix("#") else { return };`
    fn or_leaves(&self, b: &Block, n: usize) -> Option<Vec<(At, String)>> {
        let Stmt::Expr(Expr::If(i), _) = &b.stmts[n] else { return None };
        let Expr::Unary(not) = &*i.cond else { return None };
        let leaves = matches!(
            i.then_branch.stmts.last()?,
            Stmt::Expr(Expr::Return(_) | Expr::Break(_) | Expr::Continue(_), _)
        );
        if !leaves || i.else_branch.is_some() || !matches!(not.op, syn::UnOp::Not(_)) {
            return None;
        }
        let (question, mut found) = self.taken(&asked(&not.expr)?, &[], &b.stmts[n + 1..])?;
        let start = at(i).start..at(&i.then_branch).start;
        let end = at(&b.stmts[n]).end;
        found.push((start, format!("let {question} else ")));
        found.push((end..end, ";".to_string()));
        Some(found)
    }
}

/// The statement that only gives a part of something its name.
fn names_part(s: &Stmt) -> Option<(String, &Expr)> {
    let Stmt::Local(l) = s else { return None };
    let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
    let Expr::Reference(r) = &*init.expr else { return None };
    let pat = match &l.pat {
        Pat::Type(t) => &*t.pat,
        pat => pat,
    };
    let Pat::Ident(p) = pat else { return None };
    (p.by_ref.is_none() && p.mutability.is_none()).then(|| (p.ident.to_string(), &*r.expr))
}

/// The places that have what is before the mark, or behind it: the part, whether it is the one behind,
/// and the part with the `&` before it.
struct Halves<'a, 't> {
    look: &'a Look<'t>,
    of: &'a str,
    with: &'a Expr,
    place: &'a syn::Ident,
    found: Vec<(At, bool, At)>,
}

impl Halves<'_, '_> {
    fn half(&self, e: &Expr) -> Option<bool> {
        let Expr::Index(i) = e else { return None };
        let Expr::Range(r) = bare(&i.index) else { return None };
        if self.look.at(&*i.expr) != self.of || !matches!(r.limits, syn::RangeLimits::HalfOpen(_)) {
            return None;
        }
        let is_it = |e: &Expr| matches!(bare(e), Expr::Path(p) if p.path.is_ident(self.place));
        match (&r.start, &r.end) {
            (None, Some(n)) if is_it(n) => Some(false),
            (Some(n), None) => match bare(n) {
                Expr::Binary(b) if matches!(b.op, BinOp::Add(_)) => {
                    (is_it(&b.left) && self.look.as_long(&b.right, self.with)).then_some(true)
                }
                _ => None,
            },
            _ => None,
        }
    }
}

impl<'a> Visit<'a> for Halves<'_, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        let part = match e {
            Expr::Paren(p) if matches!(&*p.expr, Expr::Reference(_)) => &*p.expr,
            e => e,
        };
        let inner = match part {
            Expr::Reference(r) => &*r.expr,
            e => e,
        };
        match self.half(inner) {
            Some(behind) => self.found.push((at(inner), behind, at(e))),
            None => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// Whether the text becomes another one.
struct Later<'a, 't> {
    look: &'a Look<'t>,
    of: &'a str,
    changed: bool,
}

impl<'a> Visit<'a> for Later<'_, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        const CHANGES: [&str; 9] =
            ["clear", "insert", "insert_str", "pop", "push", "push_str", "remove", "take", "truncate"];
        // `row = next` changes `row.name` as well.
        let is = |e: &Expr| {
            let part = self.look.at(e);
            self.of.strip_prefix(part).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        self.changed |= match e {
            Expr::Assign(a) => is(&a.left),
            Expr::Binary(b) => is_assignment(&b.op) && is(&b.left),
            Expr::Reference(r) => r.mutability.is_some() && is(&r.expr),
            Expr::MethodCall(m) => is(&m.receiver) && CHANGES.iter().any(|c| m.method == c),
            _ => false,
        };
        visit::visit_expr(self, e);
    }
}

/// The places that say again what is left of the text.
struct Uses<'a, 't> {
    look: &'a Look<'t>,
    asked: &'a Asked<'a>,
    name: &'a str,
    found: Vec<(At, String)>,
}

impl<'a> Visit<'a> for Uses<'_, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Reference(r) if self.look.is_rest(&r.expr, self.asked) => {
                self.found.push((at(e), self.name.to_string()));
            }
            // `(&part[5..]).trim()`
            Expr::Paren(p) if matches!(&*p.expr, Expr::Reference(r) if self.look.is_rest(&r.expr, self.asked)) =>
            {
                self.found.push((at(e), self.name.to_string()));
            }
            Expr::Binary(b) => {
                for side in [&b.left, &b.right] {
                    match self.look.is_rest(side, self.asked) {
                        true => self.found.push((at(&**side), format!("*{}", self.name))),
                        false => self.visit_expr(side),
                    }
                }
            }
            e if self.look.is_rest(e, self.asked) => self.found.push((at(e), self.name.to_string())),
            e => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        match self.split_here(i).or_else(|| self.question(i)) {
            Some(found) => {
                self.found.extend(found);
                i.else_branch.iter().for_each(|(_, e)| self.visit_expr(e));
            }
            None => visit::visit_expr_if(self, i),
        }
    }

    fn visit_block(&mut self, b: &'a Block) {
        for (n, s) in b.stmts.iter().enumerate() {
            if let Some(found) = self.or_leaves(b, n).or_else(|| self.split_from(b, n)) {
                self.found.extend(found);
                return;
            }
            self.visit_stmt(s);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn becomes(text: &str, new: &str) {
        let program = |body: &str| format!("fn f(part: &str) {{\n{body}\n}}\n");
        assert_eq!(stripped(&program(text)), Some(program(new)));
    }

    #[test]
    fn what_is_behind_the_start_comes_with_the_question() {
        becomes(
            "if part.starts_with(\"cost=\") {\nset(part[5..].parse().unwrap());\n} else if part.ends_with('x') {\nlet n = &part[..part.len() - 1];\nshow(n);\n}",
            "if let Some(rest) = part.strip_prefix(\"cost=\") {\nset(rest.parse().unwrap());\n} else if let Some(n) = part.strip_suffix('x') {\nshow(n);\n}",
        );
        becomes(
            "if near && part.starts_with(NAME) && &part[NAME.len()..] != \"\" {\nshow(&part[NAME.len()..]);\n}",
            "if near && let Some(rest) = part.strip_prefix(NAME) && rest != \"\" {\nshow(rest);\n}",
        );
        becomes(
            "if !part.starts_with(\"#\") {\nreturn;\n}\nlet name = &part[1..];\nshow(name);",
            "let Some(name) = part.strip_prefix(\"#\") else {\nreturn;\n};\nshow(name);",
        );
    }

    #[test]
    fn a_text_splits_at_a_mark() {
        becomes(
            "if let Some(at) = part.find(':') {\nadd(&part[..at], part[at + 1..].trim());\n}",
            "if let Some((before, after)) = part.split_once(':') {\nadd(before, after.trim());\n}",
        );
        becomes(
            "let Some(at) = part.rfind(\" = \") else {\nreturn;\n};\nlet key = &part[..at];\nlet value = &part[at + 3..];\nadd(key, value);",
            "let Some((key, value)) = part.rsplit_once(\" = \") else {\nreturn;\n};\nadd(key, value);",
        );
        becomes(
            "let at = part.find('.').unwrap();\nlet name = &part[at + 1..];\nadd(name);",
            "let (_, name) = part.split_once('.').unwrap();\nadd(name);",
        );
        let program =
            "fn f(part: &str) {\nif let Some(at) = part.find(':') {\nadd(&part[at + 1..], at);\n}\n}\n";
        assert_eq!(stripped(program), None);
    }

    #[test]
    fn other_parts_are_as_they_were() {
        let program = |body: &str| format!("fn f(part: &str) {{\n{body}\n}}\n");
        assert_eq!(stripped(&program("if part.starts_with(\"cost=\") {\nshow(&part[4..]);\n}")), None);
        assert_eq!(stripped(&program("if part.starts_with(\"a\") {\npart = b;\nshow(&part[1..]);\n}")), None);
        assert_eq!(stripped(&program("if part.starts_with(\"a\") {\nshow(part);\n}")), None);
    }
}
