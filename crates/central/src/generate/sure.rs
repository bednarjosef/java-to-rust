//! What a test has shown to be there has a name from there on: `if let Some(target) = target &&
//! self.near(target) { .. }` for `if target.is_some() && self.near(target.unwrap()) { .. }`, and
//! `owner.is_some_and(|it| self.is_unit(it) && self.near(it))` where there is only the question.
//! `target.is_none() || self.near(target.unwrap())` is `target.is_none_or(|target| self.near(target))`.

use super::edits::{At, Edits, at};
use super::steady::each_function;
use super::syntax::{arguments, bare, is_name, names_in, parsed, renamed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Pat};

/// How many such tests of one function get names at most.
const MOST: usize = 12;

/// The program with such names.
pub fn sure(text: &str) -> Option<String> {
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
    let mut tests = Tests::default();
    for input in &f.sig.inputs {
        if let syn::FnArg::Typed(p) = input {
            match (&*p.pat, &*p.ty) {
                (Pat::Ident(name), syn::Type::Reference(r)) if r.mutability.is_none() => {
                    tests.lent.insert(name.ident.to_string());
                }
                _ => tests.visit_pat(&p.pat),
            }
        }
    }
    tests.visit_block(&f.block);
    if tests.found.is_empty() {
        return None;
    }
    let shared = f.sig.receiver().is_some_and(|r| r.reference.is_some() && r.mutability.is_none());
    // Whether the value stays as it is: of a name that nothing changes, or in something that is only lent.
    let stays = |x: &Expr| {
        let mut root = x;
        while let Expr::Field(f) = root {
            root = bare(&f.base);
        }
        let Expr::Path(p) = root else { return false };
        let Some(name) = p.path.get_ident().map(ToString::to_string) else { return false };
        match name.as_str() {
            "self" => shared,
            _ if tests.changing.contains(&name) => false,
            _ if std::ptr::eq(root, x) => true,
            _ => tests.lent.contains(&name) && !tests.own.contains(&name),
        }
    };
    tests.found.iter().find_map(|t| t.tests.iter().enumerate().find_map(|(i, _)| t.named(i, text, &stays)))
}

/// Conditions that all have to hold, and what is done then, if they are asked for that. Or some of which
/// one is enough: `target.is_none() || self.near(target.unwrap())`.
struct Test<'a> {
    tests: Vec<&'a Expr>,
    then: Option<&'a syn::Block>,
    one: bool,
}

#[derive(Default)]
struct Tests<'a> {
    found: Vec<Test<'a>>,
    changing: HashSet<String>,
    /// The names of loans that nothing can be changed through, and the other names.
    lent: HashSet<String>,
    own: HashSet<String>,
}

/// The parts of `a && b`, or of `a || b` if `one` is enough.
fn sides<'a>(e: &'a Expr, one: bool, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary(b) if joins(&b.op, one) => {
            sides(&b.left, one, out);
            sides(&b.right, one, out);
        }
        e => out.push(e),
    }
}

fn joins(op: &syn::BinOp, one: bool) -> bool {
    if one { matches!(op, syn::BinOp::Or(_)) } else { matches!(op, syn::BinOp::And(_)) }
}

impl<'a> Tests<'a> {
    fn add(&mut self, whole: &'a Expr, one: bool, then: Option<&'a syn::Block>) {
        let mut tests = Vec::new();
        sides(whole, one, &mut tests);
        if tests.len() > 1 || then.is_some() {
            self.found.push(Test { tests: tests.clone(), then, one });
        }
        tests.into_iter().for_each(|t| self.visit_expr(t));
    }
}

impl<'a> Visit<'a> for Tests<'a> {
    fn visit_local(&mut self, l: &'a syn::Local) {
        if let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init)
            && let Expr::Reference(r) = &*init.expr
            && r.mutability.is_none()
            && name.mutability.is_none()
        {
            self.lent.insert(name.ident.to_string());
            self.visit_expr(&init.expr);
            return;
        }
        visit::visit_local(self, l);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        if p.mutability.is_some() {
            self.changing.insert(p.ident.to_string());
        }
        self.own.insert(p.ident.to_string());
        visit::visit_pat_ident(self, p);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::If(i) => {
                self.add(&i.cond, false, Some(&i.then_branch));
                self.visit_block(&i.then_branch);
                if let Some((_, other)) = &i.else_branch {
                    self.visit_expr(other);
                }
            }
            Expr::Binary(b) if joins(&b.op, false) => self.add(e, false, None),
            Expr::Binary(b) if joins(&b.op, true) => self.add(e, true, None),
            _ => visit::visit_expr(self, e),
        }
    }

    // A turn of a loop can change what the next one asks.
    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        self.visit_block(&w.body);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

/// A test of whether a value is there, and what else it asks of it, by the name that it has for it.
struct Asked<'a> {
    of: &'a Expr,
    /// Whether only a loan of it is asked.
    lent: bool,
    more: Option<(&'a syn::Ident, &'a Expr)>,
}

/// `one`: whether it asks if the value is missing.
fn asked(e: &Expr, one: bool) -> Option<Asked<'_>> {
    let (plain, with) = if one { ("is_none", "is_none_or") } else { ("is_some", "is_some_and") };
    let Expr::MethodCall(m) = bare(e) else { return None };
    let (of, lent) = match &*m.receiver {
        Expr::MethodCall(l) if l.method == "as_ref" && l.args.is_empty() => (&*l.receiver, true),
        of => (of, false),
    };
    let path = {
        let mut e = of;
        while let Expr::Field(f) = e {
            e = &f.base;
        }
        matches!(e, Expr::Path(p) if p.path.get_ident().is_some())
    };
    let more = match m.args.first() {
        None if m.method == plain => None,
        Some(Expr::Closure(f)) if m.method == with => {
            let [Pat::Ident(p)] = &f.inputs.iter().collect::<Vec<_>>()[..] else { return None };
            let plain = p.by_ref.is_none() && p.mutability.is_none() && p.subpat.is_none();
            Some((&p.ident, &*f.body)).filter(|(_, body)| plain && !matches!(body, Expr::Block(_)))?.into()
        }
        _ => return None,
    };
    path.then_some(Asked { of, lent, more })
}

/// What comes after the test, as far as it is about the value.
struct Uses<'a> {
    /// The value, as the program says it, and whether that is a name.
    of: String,
    name: Option<String>,
    /// Where it is taken out, and what is done with the loan of it: `x.unwrap()`, `x.as_ref().unwrap()`
    /// and `x.clone().unwrap()`.
    taken: Vec<(&'a Expr, How)>,
    whole: Vec<&'a Expr>,
    /// Whether it is there in a form that has to stay.
    other: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Itself,
    Lent,
    Cloned,
}

impl<'a> Visit<'a> for Uses<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for s in &b.stmts {
            // From here on the name is for what is in it already.
            if let syn::Stmt::Local(l) = s
                && let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init)
                && self.name.as_ref().is_some_and(|n| p.ident == n)
            {
                let before = self.taken.len();
                self.visit_expr(&init.expr);
                self.other |= self.taken.len() == before;
                return;
            }
            self.visit_stmt(s);
        }
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        let is = |e: &Expr| e.to_token_stream().to_string() == self.of;
        if let Expr::MethodCall(m) = e
            && m.method == "unwrap"
        {
            let how = match &*m.receiver {
                Expr::MethodCall(l) if l.args.is_empty() && is(&l.receiver) => match &*l.method.to_string() {
                    "as_ref" => Some(How::Lent),
                    "clone" => Some(How::Cloned),
                    _ => None,
                },
                x if is(x) => Some(How::Itself),
                _ => None,
            };
            if let Some(how) = how {
                self.taken.push((e, how));
                return;
            }
        }
        if matches!(e, Expr::Path(_) | Expr::Field(_)) && is(e) {
            self.whole.push(e);
            return;
        }
        // What asks the value itself something, or changes it, is no use of what is in it.
        if let Expr::MethodCall(m) = e
            && is(&m.receiver)
        {
            self.other |= self.name.is_some();
        }
        visit::visit_expr(self, e);
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        self.other |= f.colon_token.is_none() && self.name.as_ref().is_some_and(|n| is_name(&f.expr, n));
        visit::visit_field_value(self, f);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.other |= self.name.as_ref().is_some_and(|n| p.ident == n);
        visit::visit_pat_ident(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let Some(all) = arguments(m) else {
            self.other = true;
            return;
        };
        all.into_iter().for_each(|a| {
            let mut names = HashSet::new();
            if let Expr::Lit(l) = a {
                names_in(l.to_token_stream(), &mut names);
                self.other |= self.name.as_ref().is_some_and(|n| names.contains(n));
            }
            self.visit_expr(a);
        });
    }
}

impl<'a> Test<'a> {
    /// The function with a name for what this one of the tests is about.
    fn named(&self, i: usize, text: &str, stays: &dyn Fn(&Expr) -> bool) -> Option<String> {
        let test = asked(self.tests[i], self.one)?;
        if !stays(test.of) {
            return None;
        }
        let name = match test.of {
            Expr::Path(p) => p.path.get_ident().map(ToString::to_string),
            _ => None,
        };
        let mut uses = Uses {
            of: test.of.to_token_stream().to_string(),
            name: name.clone(),
            taken: Vec::new(),
            whole: Vec::new(),
            other: false,
        };
        let mut last = i;
        for (j, t) in self.tests.iter().enumerate().skip(i + 1) {
            let before = uses.taken.len();
            uses.visit_expr(t);
            if uses.taken.len() > before {
                last = j;
            }
        }
        if let Some(then) = self.then {
            uses.visit_block(then);
        }
        let itself = uses.taken.iter().all(|(_, how)| *how == How::Itself);
        let lent = uses.taken.iter().all(|(_, how)| *how != How::Itself);
        if uses.taken.is_empty() || uses.other || !itself && !lent || test.lent && !lent {
            return None;
        }
        if name.is_some() && lent && !uses.whole.is_empty() {
            return None;
        }
        // The name that the closure has for it, if it says anything; or that of the field.
        let mut there = HashSet::new();
        self.tests[i + 1..].iter().for_each(|t| names_in(t.to_token_stream(), &mut there));
        self.then.iter().for_each(|t| names_in(t.to_token_stream(), &mut there));
        let field = match test.of {
            Expr::Field(syn::ExprField { member: syn::Member::Named(n), .. }) => Some(n.to_string()),
            _ => None,
        };
        let given = test.more.map(|(n, _)| n.to_string());
        let new = match name.clone().or(field) {
            Some(n) if name.is_some() || !there.contains(&n) => n,
            _ => given.filter(|n| !there.contains(n))?,
        };
        let mut edits = Edits::new(text);
        for (e, how) in &uses.taken {
            edits.instead(at(*e), if *how == How::Cloned { format!("{new}.clone()") } else { new.clone() });
        }
        if name.is_some() {
            uses.whole.iter().for_each(|e| edits.instead(at(*e), format!("Some({new})")));
        }
        let of = &text[at(test.of)];
        // What else the test asks, with the name that it has now.
        let more = test.more.map(|(old, body)| {
            let mut own = Edits::new(text);
            if *old != new {
                renamed(body.to_token_stream(), &old.to_string(), &new, &mut own);
            }
            let said = own.rendered(&at(body));
            let either = !self.one && matches!(body, Expr::Binary(b) if joins(&b.op, true));
            if either { format!("({said})") } else { said }
        });
        let own: At = at(self.tests[i]);
        if self.then.is_some() {
            let more = more.map(|m| format!(" && {m}")).unwrap_or_default();
            let amp = if lent { "&" } else { "" };
            edits.instead(own, format!("let Some({new}) = {amp}{of}{more}"));
            return Some(edits.rendered(&(0..text.len())));
        }
        // Only the tests: those up to the last that is about the value go into the question.
        let part = own.end..at(self.tests[last]).end;
        let rest = edits.rendered(&part);
        let (sign, asks) = if self.one { ("||", "is_none_or") } else { ("&&", "is_some_and") };
        let rest = rest.trim_start().strip_prefix(sign)?.trim_start();
        let first = more.map(|m| format!("{m} {sign} ")).unwrap_or_default();
        let loan = if lent { ".as_ref()" } else { "" };
        let mut out = Edits::new(text);
        out.instead(own.start..part.end, format!("{of}{loan}.{asks}(|{new}| {first}{rest})"));
        Some(out.rendered(&(0..text.len())))
    }
}

#[cfg(test)]
mod tests {
    use super::sure;

    fn check(body: &str, new: Option<&str>) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let of = |body: &str| {
            format!(
                "struct Run {{ target: Option<usize>, left: Option<String> }}\nstruct W;\nimpl W {{\n\
                 fn hit(&mut self, target: Option<usize>, run: &Run) -> bool {{ {body} }}\n}}\n"
            )
        };
        assert_eq!(sure(&of(body)).as_deref().map(plain), new.map(|new| plain(&of(new))));
    }

    #[test]
    fn what_is_there_has_a_name() {
        check(
            "if target.is_some() && self.near(target.unwrap()) { self.go(target.unwrap(), target); } true",
            Some("if let Some(target) = target && self.near(target) { self.go(target, Some(target)); } true"),
        );
        check(
            "if run.left.is_some() { self.say(run.left.as_ref().unwrap()); self.keep(run.left.clone().unwrap()); } true",
            Some("if let Some(left) = &run.left { self.say(left); self.keep(left.clone()); } true"),
        );
        check(
            "target.is_some_and(|it| it > 3 || self.is(it)) && self.near(target.unwrap()) && self.x > 1",
            Some(
                "target.is_some_and(|target| (target > 3 || self.is(target)) && self.near(target)) && self.x > 1",
            ),
        );
    }

    #[test]
    fn one_of_several_answers_is_enough() {
        check(
            "target.is_none() || self.near(target.unwrap()) || self.x > 1",
            Some("target.is_none_or(|target| self.near(target)) || self.x > 1"),
        );
        check("run.left.is_none() || self.x > 1", None);
    }

    #[test]
    fn what_has_the_name_already_keeps_it() {
        check(
            "if target.is_some() { let target = target.unwrap(); self.go(target); } true",
            Some("if let Some(target) = target { let target = target; self.go(target); } true"),
        );
    }

    #[test]
    fn what_can_change_is_asked_again() {
        check("let mut t = target; if t.is_some() { t = self.next(); self.go(t.unwrap()); } true", None);
        check("if self.last.is_some() { self.step(); self.go(self.last.unwrap()); } true", None);
        check(
            "if target.is_some() { target.unwrap() > 3 } else { target.is_none() }",
            Some("if let Some(target) = target { target > 3 } else { target.is_none() }"),
        );
    }
}
