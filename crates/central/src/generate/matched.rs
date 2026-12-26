//! What a function does with an object of a known kind has a name: the arm of a `match` for that kind
//! gives it, `Shape::Circle(circle) => circle.radius` for
//! `Shape::Circle(_) => shapes[id].circle().radius`, and so does a `let` before several statements
//! that ask for it, `let circle = shapes[id].circle_mut();`.

use super::cases::kind_given;
use super::edits::{At, Edits, at};
use super::lengths::{Names, tokens};
use super::steady::Takes;
use super::syntax::{all_functions, arguments, goes_first, names_in, parsed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

const CHANGING: &str = "_mut";

pub fn matched(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let kinds: HashMap<String, String> =
        all_functions(&file).filter_map(|f| Some((f.2.ident.to_string(), kind_given(f.3)?))).collect();
    if kinds.is_empty() {
        return None;
    }
    let takes = Takes::of(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        if kinds.contains_key(&sig.ident.to_string()) {
            continue;
        }
        let names = Names::of(sig, block);
        let mut look = Look { text, kinds: &kinds, takes: &takes, names, edits: &mut edits, found: false };
        look.visit_block(block);
        found |= look.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// A place that asks for an object as one of a kind.
struct Use {
    at: At,
    /// The function that it asks with, without what says that the object changes.
    case: String,
    changes: bool,
}

struct Look<'a, 't> {
    text: &'t str,
    /// The functions that give an object as one of a kind, with that kind.
    kinds: &'a HashMap<String, String>,
    takes: &'a Takes,
    names: Names,
    edits: &'a mut Edits<'t>,
    found: bool,
}

/// How a pattern has the object.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Lent,
    Changed,
}

impl Look<'_, '_> {
    /// The places in the statements that ask for the object at `place`, if they can all use one loan
    /// of it that is there from their start on.
    fn uses(&self, place: &Expr, parts: &[&dyn Shown]) -> Option<Vec<Use>> {
        let root = root(place)?;
        let mut asks = Asks {
            place: tokens(place),
            list: tokens(within(place)),
            root: &root,
            kinds: self.kinds,
            takes: self.takes,
            uses: Vec::new(),
            others: Vec::new(),
        };
        parts.iter().for_each(|p| p.show(&mut asks));
        let last = asks.uses.iter().map(|u| u.at.start).max()?;
        let changes = asks.uses.iter().any(|u| u.changes);
        let disturbed = asks.others.iter().any(|(end, changed)| *end <= last && (*changed || changes));
        let case = &asks.uses[0].case;
        let one = asks.uses.iter().all(|u| u.case == *case) && !self.names.has(case);
        (one && !disturbed).then_some(asks.uses)
    }

    /// Whether the place is the same one all through the function.
    fn stays(&self, place: &Expr) -> bool {
        match place {
            Expr::Path(p) => p.path.get_ident().is_some(),
            Expr::Field(f) => self.stays(&f.base),
            Expr::Index(i) => {
                let mut names = HashSet::new();
                names_in(i.index.to_token_stream(), &mut names);
                let plain = matches!(&*i.index, Expr::Path(_) | Expr::Field(_) | Expr::Lit(_));
                plain && names.iter().all(|n| self.names.stay(n)) && self.stays(&i.expr)
            }
            _ => false,
        }
    }

    fn name(&mut self, uses: &[Use]) {
        for u in uses {
            self.edits.put(u.at.clone(), u.case.clone());
        }
        self.found = true;
    }

    fn of_match(&mut self, m: &syn::ExprMatch) -> Option<()> {
        let place = match &*m.expr {
            Expr::Reference(r) => &*r.expr,
            e => e,
        };
        if !matches!(place, Expr::Index(_) | Expr::Field(_)) || !self.stays(place) {
            return None;
        }
        let mut named: Vec<(&Pat, String, Held)> = Vec::new();
        for arm in &m.arms {
            let Pat::TupleStruct(p) = &arm.pat else { continue };
            let kind = p.path.segments.last()?.ident.to_string();
            let blank = matches!(p.elems.first(), Some(Pat::Wild(_))) && p.elems.len() == 1;
            let mut parts: Vec<&dyn Shown> = vec![&*arm.body];
            if let Some((_, guard)) = &arm.guard {
                parts.push(&**guard);
            }
            let Some(uses) = self.uses(place, &parts).filter(|_| blank) else { continue };
            if self.kinds.get(&uses[0].case) != Some(&kind) {
                continue;
            }
            let held = if uses.iter().any(|u| u.changes) { Held::Changed } else { Held::Lent };
            named.push((&p.elems[0], uses[0].case.clone(), held));
            self.name(&uses);
        }
        let first = named.first()?.2;
        // The names in the other arms would be loans then.
        let mut bound = Names::default();
        m.arms.iter().for_each(|a| bound.visit_pat(&a.pat));
        let lent = matches!(&*m.expr, Expr::Reference(_));
        let one = lent || bound.is_empty() && named.iter().all(|n| n.2 == first);
        if one {
            let sign = if named.iter().any(|n| n.2 == Held::Changed) { "&mut " } else { "&" };
            self.edits.put(at(&*m.expr), format!("{sign}{}", &self.text[at(place)]));
        }
        for (pat, name, held) in named {
            let how = match held {
                _ if one => "",
                Held::Lent => "ref ",
                Held::Changed => "ref mut ",
            };
            self.edits.put(at(pat), format!("{how}{name}"));
        }
        Some(())
    }

    /// `let circle = shapes[id].circle_mut();` before the first of several statements that ask for it.
    fn of_block(&mut self, b: &syn::Block) {
        let mut done: HashSet<String> = HashSet::new();
        for (i, s) in b.stmts.iter().enumerate() {
            let mut first = First { kinds: self.kinds, found: None };
            first.visit_stmt(s);
            let Some(m) = first.found.filter(|m| goes_first(s, &at(*m))) else { continue };
            let place = &*m.receiver;
            if !matches!(place, Expr::Index(_)) || !self.stays(place) || done.contains(&tokens(place)) {
                continue;
            }
            // The names in the place are known before it.
            let rest: Vec<&dyn Shown> = b.stmts[i..].iter().map(|s| s as &dyn Shown).collect();
            let Some(uses) = self.uses(place, &rest).filter(|u| u.len() > 1) else { continue };
            done.insert(tokens(place));
            let how = if uses.iter().any(|u| u.changes) { CHANGING } else { "" };
            let case = &uses[0].case;
            let start = at(s).start;
            self.edits.put(start..start, format!("let {case} = {}.{case}{how}();\n", &self.text[at(place)]));
            self.name(&uses);
        }
    }
}

impl<'a> Visit<'a> for Look<'_, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.of_block(b);
        visit::visit_block(self, b);
    }

    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        self.of_match(m);
        visit::visit_expr_match(self, m);
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// The name that the way to a place starts with.
fn root(place: &Expr) -> Option<String> {
    match place {
        Expr::Path(p) => Some(p.path.get_ident()?.to_string()),
        Expr::Field(f) => root(&f.base),
        Expr::Index(i) => root(&i.expr),
        _ => None,
    }
}

/// The list that the place is in, or the place itself.
fn within(place: &Expr) -> &Expr {
    if let Expr::Index(i) = place { &i.expr } else { place }
}

/// The first place that asks for an object as one of a kind.
struct First<'a> {
    kinds: &'a HashMap<String, String>,
    found: Option<&'a syn::ExprMethodCall>,
}

impl<'a> Visit<'a> for First<'a> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, m);
        if self.found.is_none() && m.args.is_empty() && self.kinds.contains_key(&m.method.to_string()) {
            self.found = Some(m);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

struct Asks<'a> {
    place: String,
    list: String,
    root: &'a str,
    kinds: &'a HashMap<String, String>,
    takes: &'a Takes,
    uses: Vec<Use>,
    /// Where something else uses what the object is in, and whether that can change it.
    others: Vec<(usize, bool)>,
}

/// What is looked through for the uses of an object.
trait Shown {
    fn show(&self, to: &mut Asks);
}

impl Shown for Expr {
    fn show(&self, to: &mut Asks) {
        to.visit_expr(self);
    }
}

impl Shown for Stmt {
    fn show(&self, to: &mut Asks) {
        to.visit_stmt(self);
    }
}

impl Asks<'_> {
    /// Whether the expression is the object that the list is in, or the list.
    fn holds(&self, e: &Expr) -> bool {
        let code = tokens(e);
        code == self.root || code == self.list || self.list.starts_with(&format!("{code} ."))
    }
}

impl<'a> Visit<'a> for Asks<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Expr::MethodCall(m) = e {
            let method = m.method.to_string();
            if m.args.is_empty() && self.kinds.contains_key(&method) && tokens(&*m.receiver) == self.place {
                let case = method.strip_suffix(CHANGING).filter(|c| self.kinds.contains_key(*c));
                let changes = case.is_some();
                self.uses.push(Use { at: at(e), case: case.unwrap_or(&method).to_string(), changes });
                return;
            }
            if self.holds(&m.receiver) {
                self.others.push((at(e).end, self.takes.receiver(&method)));
                m.args.iter().for_each(|a| self.visit_expr(a));
                return;
            }
        }
        match e {
            Expr::Reference(r) if self.holds(&r.expr) => {
                self.others.push((at(e).end, r.mutability.is_some()));
            }
            Expr::Field(f) if tokens(e) != self.list => {
                // Another field of the object that has the list.
                if !tokens(&*f.base).eq(self.root) {
                    self.visit_expr(&f.base);
                }
            }
            e if self.holds(e) => self.others.push((at(e).end, true)),
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(all) => all.into_iter().for_each(|e| self.visit_expr(e)),
            None => self.others.push((at(m).end, true)),
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::matched;

    fn becomes(before: &str, after: &str) {
        let kinds = "impl Shape {\nfn circle(&self) -> &Circle {\nmatch self {\nSelf::Circle(circle) => circle,\n_ => unreachable!(),\n}\n}\nfn circle_mut(&mut self) -> &mut Circle {\nmatch self {\nSelf::Circle(circle) => circle,\n_ => unreachable!(),\n}\n}\n}\n";
        let wrap = |body: &str| {
            format!(
                "{kinds}impl Board {{\nfn note(&mut self) {{}}\nfn f(&mut self, id: usize) {{\n{body}\n}}\n}}\n"
            )
        };
        assert_eq!(matched(&wrap(before)).unwrap_or(wrap(before)), wrap(after));
    }

    #[test]
    fn an_arm_names_the_object() {
        becomes(
            "match self.all[id] {\nShape::Circle(_) => self.sum += self.all[id].circle().radius,\nShape::Dot => {}\n}",
            "match &self.all[id] {\nShape::Circle(circle) => self.sum += circle.radius,\nShape::Dot => {}\n}",
        );
        becomes(
            "match self.all[id] {\nShape::Circle(_) => {\nself.all[id].circle_mut().radius += 1;\nself.note();\n}\nShape::Dot(n) => g(n),\n}",
            "match self.all[id] {\nShape::Circle(ref mut circle) => {\ncircle.radius += 1;\nself.note();\n}\nShape::Dot(n) => g(n),\n}",
        );
        let same = |body: &str| becomes(body, body);
        same(
            "match self.all[id] {\nShape::Circle(_) => {\nself.note();\ng(self.all[id].circle().radius);\n}\n_ => {}\n}",
        );
    }

    #[test]
    fn a_name_before_the_statements() {
        becomes(
            "self.all[id].circle_mut().radius += 1;\nif self.all[id].circle().radius > 2 {\ng();\n}\nself.note();",
            "let circle = self.all[id].circle_mut();\ncircle.radius += 1;\nif circle.radius > 2 {\ng();\n}\nself.note();",
        );
        let same = |body: &str| becomes(body, body);
        same("if g() {\nself.all[id].circle_mut().radius += 1;\n}\ng(self.all[id].circle().radius);");
        same("self.all[id].circle_mut().radius += 1;\nself.note();\ng(self.all[id].circle().radius);");
    }
}
