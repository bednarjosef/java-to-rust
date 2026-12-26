//! A name for a part of something that only the next statement uses, and once, says no more than the
//! part does: `self.units[id].step()` for `let unit = &self.units[id]; unit.step()`, and
//! `all.entry(key).or_default().push(x)` for `let list = all.entry(key).or_default(); list.push(x)`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, goes_first, is_assignment, is_name, parsed, times};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Member, Pat, Stmt, UnOp};

/// How long the line can get, without what it is indented by.
const WIDTH: usize = 88;
/// How many brackets can be in one another.
const DEPTH: usize = 2;

/// The program without such names.
pub fn lone(text: &str) -> Option<String> {
    let mut now = once(text);
    for _ in 0..2 {
        now = now.as_deref().and_then(once).or(now);
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut names = Names { edits: Edits::new(text), whole: text, found: false };
    all_functions(&file).for_each(|(_, _, _, block)| names.visit_block(block));
    names.found.then(|| names.edits.rendered(&(0..text.len())))
}

struct Names<'t> {
    edits: Edits<'t>,
    whole: &'t str,
    found: bool,
}

impl Names<'_> {
    /// Whether the name that the first statement gives went to where the second one uses it.
    fn moved(&mut self, first: &Stmt, then: &[Stmt]) -> bool {
        let Stmt::Local(l) = first else { return false };
        let (Pat::Ident(name), Some(init), Some(next)) = (&l.pat, &l.init, then.first()) else {
            return false;
        };
        let (lent, entry) = match &*init.expr {
            Expr::Reference(lent) => (&*lent.expr, false),
            Expr::MethodCall(m) if m.method.to_string().starts_with("or_") => (&*init.expr, true),
            _ => return false,
        };
        if name.by_ref.is_some()
            || name.mutability.is_some()
            || name.subpat.is_some()
            || init.diverge.is_some()
            || !l.attrs.is_empty()
        {
            return false;
        }
        let Some(deep) = (if entry { Some(0) } else { depth(lent) }) else { return false };
        // Up to where the name is one of something else.
        let until = then.iter().position(|s| gives(s, &name.ident)).unwrap_or(then.len());
        let uses = |s: &Stmt| times(s.to_token_stream(), &name.ident);
        if until == 0 || uses(next) != 1 || then[1..until].iter().any(|s| uses(s) > 0) {
            return false;
        }
        let word = name.ident.to_string();
        let mut seen = Uses { name: &word, found: None, within: 0, later: false };
        seen.visit_stmt(next);
        let Some(Use { part, whole, within }) = seen.found else { return false };
        if entry && (whole || !goes_first(next, &part)) {
            return false;
        }
        let place = self.edits.text(&at(lent));
        let line = self.whole[..part.start].rfind('\n').map_or(0, |i| i + 1);
        let end = self.whole[part.end..].find('\n').map_or(self.whole.len(), |i| part.end + i);
        let of = if whole { self.edits.text(&at(&*init.expr)) } else { place };
        if within + deep > DEPTH
            || place.contains('\n')
            || end - line + of.len() > WIDTH + word.len()
            || !entry && Changes::finds(next, lent, self.whole)
        {
            return false;
        }
        self.edits.put(part, of);
        self.edits.without(at(l));
        self.found = true;
        true
    }
}

impl<'ast> Visit<'ast> for Names<'_> {
    fn visit_block(&mut self, b: &'ast syn::Block) {
        let mut i = 0;
        while i < b.stmts.len() {
            // What is in the next one has changed then, and has its turn once that is written.
            if self.moved(&b.stmts[i], &b.stmts[i + 1..]) {
                i += 2;
                continue;
            }
            self.visit_stmt(&b.stmts[i]);
            i += 1;
        }
    }
}

/// How many brackets are in one another in a place that is found without calling anything. `None` for
/// any other expression.
fn depth(e: &Expr) -> Option<usize> {
    match e {
        Expr::Path(p) => p.path.get_ident().map(|_| 0),
        Expr::Lit(_) => Some(0),
        Expr::Field(f) => depth(&f.base),
        Expr::Paren(p) => depth(&p.expr),
        Expr::Cast(c) => depth(&c.expr),
        Expr::Binary(b) if !is_assignment(&b.op) => Some(depth(&b.left)?.max(depth(&b.right)?)),
        Expr::Index(i) => Some(depth(&i.expr)?.max(1 + depth(&i.index)?)),
        _ => None,
    }
}

/// Whether the statement gives the name to something that it does not find by that name.
fn gives(s: &Stmt, name: &syn::Ident) -> bool {
    let Stmt::Local(l) = s else { return false };
    matches!(&l.pat, Pat::Ident(p) if p.ident == *name)
        && l.init.as_ref().is_some_and(|i| times(i.expr.to_token_stream(), name) == 0)
}

struct Use {
    part: At,
    /// The loan itself is used, and not only what it leads to.
    whole: bool,
    /// How many brackets are around it.
    within: usize,
}

/// Where a name is used, if that is not in what runs later, or again.
struct Uses<'a> {
    name: &'a str,
    found: Option<Use>,
    within: usize,
    later: bool,
}

impl Uses<'_> {
    fn found(&mut self, part: At, whole: bool) {
        if !self.later {
            self.found = Some(Use { part, whole, within: self.within });
        }
    }

    fn later(&mut self, look: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.later, true);
        look(self);
        self.later = before;
    }
}

impl<'ast> Visit<'ast> for Uses<'_> {
    fn visit_expr(&mut self, e: &'ast Expr) {
        match e {
            _ if is_name(e, self.name) => self.found(at(e), true),
            Expr::Field(f) if is_name(&f.base, self.name) => self.found(at(&*f.base), false),
            Expr::MethodCall(m) if is_name(&m.receiver, self.name) => self.found(at(&*m.receiver), false),
            Expr::Unary(u) if matches!(u.op, UnOp::Deref(_)) && is_name(bare(&u.expr), self.name) => {
                self.found(at(e), false);
            }
            Expr::Index(i) => {
                if is_name(&i.expr, self.name) {
                    return self.found(at(&*i.expr), false);
                }
                self.visit_expr(&i.expr);
                self.within += 1;
                self.visit_expr(&i.index);
                self.within -= 1;
            }
            Expr::ForLoop(l) => {
                self.visit_expr(&l.expr);
                self.later(|s| s.visit_block(&l.body));
            }
            Expr::Closure(_) | Expr::While(_) | Expr::Loop(_) => self.later(|s| visit::visit_expr(s, e)),
            // `Point { x }` names a field with it.
            Expr::Struct(s) => {
                for f in s.fields.iter().filter(|f| f.colon_token.is_some()) {
                    self.visit_expr(&f.expr);
                }
                s.rest.iter().for_each(|r| self.visit_expr(r));
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// Whether a statement gives what finds a place, `id` for `units[id]`, another value, or its name to
/// something else.
struct Changes<'t> {
    text: &'t str,
    by: HashSet<&'t str>,
    /// The objects that the positions in the place are read from, `clock` for `units[clock.at]`: what the
    /// loan leaves free, so that a call can change them.
    objects: HashSet<&'t str>,
    found: bool,
}

impl<'t> Changes<'t> {
    fn finds(s: &Stmt, place: &Expr, text: &'t str) -> bool {
        let mut look = Changes { text, by: HashSet::new(), objects: HashSet::new(), found: false };
        look.found_by(place);
        let mut base = place;
        while let Expr::Index(i) = base {
            base = &i.expr;
        }
        let base = &text[at(base)];
        look.objects
            .retain(|o| !base.strip_prefix(o).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')));
        look.visit_stmt(s);
        look.found
    }

    fn found_by(&mut self, e: &Expr) {
        match e {
            Expr::Path(_) => _ = self.by.insert(&self.text[at(e)]),
            Expr::Field(f) => {
                if matches!(f.member, Member::Named(_)) {
                    self.by.insert(&self.text[at(e)]);
                }
                self.found_by(&f.base);
            }
            Expr::Paren(p) => self.found_by(&p.expr),
            Expr::Cast(c) => self.found_by(&c.expr),
            Expr::Binary(b) => {
                self.found_by(&b.left);
                self.found_by(&b.right);
            }
            Expr::Index(i) => {
                self.found_by(&i.expr);
                self.found_by(&i.index);
                self.read_from(&i.index);
            }
            _ => {}
        }
    }

    fn read_from(&mut self, e: &Expr) {
        match e {
            Expr::Field(f) => {
                self.objects.insert(&self.text[at(&*f.base)]);
                self.read_from(&f.base);
            }
            Expr::Paren(p) => self.read_from(&p.expr),
            Expr::Cast(c) => self.read_from(&c.expr),
            Expr::Binary(b) => {
                self.read_from(&b.left);
                self.read_from(&b.right);
            }
            Expr::Index(i) => {
                self.read_from(&i.expr);
                self.read_from(&i.index);
            }
            _ => {}
        }
    }

    /// Something calls a function on it, or with it.
    fn called(&mut self, e: &Expr) {
        self.found |= self.objects.contains(&self.text[at(e)]);
    }

    fn changed(&mut self, e: &Expr) {
        self.found |= self.by.contains(&self.text[at(e)]);
    }
}

impl<'ast> Visit<'ast> for Changes<'_> {
    fn visit_expr(&mut self, e: &'ast Expr) {
        match e {
            Expr::Assign(a) => self.changed(&a.left),
            Expr::Binary(b) if is_assignment(&b.op) => self.changed(&b.left),
            Expr::Reference(r) if r.mutability.is_some() => self.changed(&r.expr),
            Expr::MethodCall(m) => std::iter::once(&*m.receiver).chain(&m.args).for_each(|e| self.called(e)),
            Expr::Call(c) => c.args.iter().for_each(|e| self.called(e)),
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_pat_ident(&mut self, p: &'ast syn::PatIdent) {
        self.found |= self.by.contains(&p.ident.to_string()[..]);
        visit::visit_pat_ident(self, p);
    }
}

#[cfg(test)]
mod tests {
    use super::lone;

    fn of(body: &str) -> Option<String> {
        let text = format!("fn f() {{\n{body}\n}}\n");
        lone(&text).map(|t| t.lines().filter(|l| !l.trim().is_empty()).skip(1).collect::<Vec<_>>().join("\n"))
    }

    #[test]
    fn one_use_in_the_next_statement_needs_no_name() {
        let text = of("let unit = &self.units[id];\nlet run = unit.run();\nrun.go();");
        assert_eq!(text.unwrap(), "let run = self.units[id].run();\nrun.go();\n}");
        let text = of("let unit = &mut self.units[id];\nstep(unit);");
        assert_eq!(text.unwrap(), "step(&mut self.units[id]);\n}");
        let text = of("let a = &self.units[id];\nlet b = &self.views[a.view];\nshow(b);");
        assert_eq!(text.unwrap(), "show(&self.views[self.units[id].view]);\n}");
        let text = of("let all = self.by_start.entry(None).or_default();\nall.push(Rule { name, limit });");
        assert_eq!(text.unwrap(), "self.by_start.entry(None).or_default().push(Rule { name, limit });\n}");
    }

    #[test]
    fn a_name_stays_where_it_says_or_does_more() {
        assert_eq!(of("let unit = &self.units[id];\nfor x in 0..3 {\nunit.step(x);\n}"), None);
        assert_eq!(of("let unit = &self.units[id];\nunit.step(unit.x);"), None);
        assert_eq!(of("let unit = &self.units[id];\nif id > 0 {\nid += 1;\nunit.step();\n}"), None);
        assert_eq!(of("let unit = &self.units[id];\ngo();\nunit.step();"), None);
        assert_eq!(of("let unit = &self.units[self.clock.at];\nshow(self.clock.tick(), unit);"), None);
        assert_eq!(of("let unit = &units[clock.at];\nshow(tick(clock), unit);"), None);
        let text = of("let unit = &self.units[self.at];\nunit.step(self.now());");
        assert_eq!(text.unwrap(), "self.units[self.at].step(self.now());\n}");
        assert_eq!(of("let all = self.by_start.entry(1).or_default();\nshow(2, all);"), None);
        assert_eq!(of("let unit = &self.units[id];\nprintln!(\"{unit}\");"), None);
        assert_eq!(of("let unit = &self.units[id];\nlet all = Pair { unit };"), None);
        let deep = "let a = &self.views[self.units[id].view];\nlet b = &self.kinds[a.kind];\nb.go(b.x);";
        assert_eq!(of(deep), None);
    }
}
