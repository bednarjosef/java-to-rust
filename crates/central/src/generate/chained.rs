//! Several patterns that are tried one after the other on the same value are the arms of a `match`:
//! `match hit { Hit::Direct { damage } => .., Hit::Area { x, y } => .. }` for
//! `if let Hit::Direct { damage } = hit { .. } else if let Hit::Area { x, y } = hit { .. }`.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, bare, is_name, parsed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat};

/// How many patterns there are at least.
const FEW: usize = 3;

/// The program with such matches.
pub fn chained(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let kinds = |i: &syn::Item| match i {
        syn::Item::Enum(e) => Some((e.ident.to_string(), e.variants.len())),
        _ => None,
    };
    let kinds: HashMap<String, usize> = file.items.iter().filter_map(kinds).collect();
    let mut found = Chains(Vec::new());
    all_functions(&file).for_each(|(_, _, _, block)| found.visit_block(block));
    let mut edits = Edits::new(text);
    let mut changed = false;
    // The inner ones first: they are in the arms of the outer ones.
    found.0.sort_by_key(|i| at(*i).len());
    for i in found.0 {
        if let Some(new) = matched(i, &kinds, &edits) {
            edits.instead(at(i), new);
            changed = true;
        }
    }
    changed.then(|| edits.rendered(&(0..text.len())))
}

/// The first `if` of each chain.
struct Chains<'a>(Vec<&'a syn::ExprIf>);

impl<'a> Visit<'a> for Chains<'a> {
    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        self.0.push(i);
        let mut next = Some(i);
        while let Some(i) = next.take() {
            self.visit_expr(&i.cond);
            self.visit_block(&i.then_branch);
            match i.else_branch.as_ref().map(|(_, e)| &**e) {
                Some(Expr::If(i)) => next = Some(i),
                Some(e) => self.visit_expr(e),
                None => {}
            }
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|a| self.visit_expr(a));
    }
}

struct Arm<'a> {
    pat: &'a Pat,
    guard: Option<String>,
    body: &'a syn::Block,
    /// Whether the pattern is tried on a loan of the value.
    lent: bool,
}

fn matched(first: &syn::ExprIf, kinds: &HashMap<String, usize>, edits: &Edits) -> Option<String> {
    let mut arms = Vec::new();
    let mut on: Option<(String, &Expr)> = None;
    let mut next = Some(first);
    let mut rest = None;
    while let Some(i) = next.take() {
        let tried = tried(&i.cond, edits);
        let same = tried.as_ref().is_some_and(|(_, of, _)| {
            let said = of.to_token_stream().to_string();
            on.as_ref().is_none_or(|(on, _)| *on == said)
        });
        let Some((arm, of, guard)) = tried.filter(|_| same) else {
            rest = Some(edits.rendered(&at(i)));
            break;
        };
        on.get_or_insert_with(|| (of.to_token_stream().to_string(), of));
        arms.push(Arm {
            pat: &arm.pat,
            guard,
            body: &i.then_branch,
            lent: matches!(&*arm.expr, Expr::Reference(_)),
        });
        match i.else_branch.as_ref().map(|(_, e)| &**e) {
            Some(Expr::If(i)) => next = Some(i),
            Some(e) => rest = Some(edits.rendered(&at(e))),
            None => {}
        }
    }
    let (_, on) = on.filter(|_| arms.len() >= FEW)?;
    let all_lent = arms.iter().all(|a| a.lent);
    let mut new = format!("match {}{} {{\n", if all_lent { "&" } else { "" }, edits.rendered(&at(on)));
    let mut seen: HashSet<String> = HashSet::new();
    let mut of = None;
    for a in &arms {
        let body = if a.lent && !all_lent { lending(a, edits)? } else { edits.rendered(&at(a.body)) };
        let guard = a.guard.as_ref().map(|g| format!(" if {g}")).unwrap_or_default();
        new.push_str(&format!("{}{guard} => {body}\n", edits.text(&at(a.pat))));
        if a.guard.is_none() {
            for (kind, name) in names(a.pat)? {
                seen.insert(name);
                of = Some(kind);
            }
        }
    }
    let all = of.is_some_and(|of| kinds.get(&of) == Some(&seen.len()));
    if !all {
        new.push_str(&format!("_ => {},\n", rest.unwrap_or_else(|| "{}".to_string())));
    }
    new.push('}');
    Some(new)
}

/// The pattern that the condition begins with, the value that it is tried on, and what else has to be.
fn tried<'a>(cond: &'a Expr, edits: &Edits) -> Option<(&'a syn::ExprLet, &'a Expr, Option<String>)> {
    let mut first = cond;
    while let Expr::Binary(b) = first
        && matches!(b.op, syn::BinOp::And(_))
    {
        first = &b.left;
    }
    let Expr::Let(l) = first else { return None };
    let of = match &*l.expr {
        Expr::Reference(r) if r.mutability.is_none() => &*r.expr,
        e => e,
    };
    let more = edits.rendered(&(at(first).end..at(cond).end));
    let more = more.trim_start().strip_prefix("&&").map(|m| m.trim_start().to_string());
    let still = {
        let mut e = bare(of);
        while let Expr::Field(f) = e {
            e = &f.base;
        }
        matches!(e, Expr::Path(p) if p.path.get_ident().is_some())
    };
    still.then_some((l, of, more))
}

/// The variants that the pattern takes whole, with their enum.
fn names(pat: &Pat) -> Option<Vec<(String, String)>> {
    let of = |p: &syn::Path| {
        let mut last = p.segments.iter().rev().map(|s| s.ident.to_string());
        let name = last.next()?;
        Some(vec![(last.next()?, name)])
    };
    let whole = |p: &Pat| matches!(p, Pat::Ident(_) | Pat::Wild(_) | Pat::Rest(_));
    match pat {
        Pat::Path(p) => of(&p.path),
        Pat::TupleStruct(p) if p.elems.iter().all(whole) => of(&p.path),
        Pat::Struct(p) if p.fields.iter().all(|f| whole(&f.pat)) => of(&p.path),
        Pat::Or(o) => Some(o.cases.iter().map(names).collect::<Option<Vec<_>>>()?.concat()),
        Pat::TupleStruct(_) | Pat::Struct(_) => Some(Vec::new()),
        _ => None,
    }
}

/// The body of an arm whose names were loans, and are the values themselves now.
fn lending(arm: &Arm, edits: &Edits) -> Option<String> {
    struct Given(Vec<String>, bool);
    impl<'a> Visit<'a> for Given {
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            self.1 |= p.by_ref.is_some() || p.mutability.is_some() || p.subpat.is_some();
            self.0.push(p.ident.to_string());
        }
    }
    struct Uses<'n, 'a> {
        names: &'n [String],
        /// Those of the whole value.
        whole: Vec<&'a Expr>,
        /// Whether there is one that has another form.
        other: bool,
    }
    impl<'a> Visit<'a> for Uses<'_, 'a> {
        fn visit_expr(&mut self, e: &'a Expr) {
            let own = |e: &Expr| self.names.iter().any(|n| is_name(e, n));
            match e {
                Expr::Field(f) if own(&f.base) => {}
                Expr::MethodCall(m) if own(&m.receiver) => m.args.iter().for_each(|a| self.visit_expr(a)),
                Expr::Path(_) if own(e) => self.whole.push(e),
                _ => visit::visit_expr(self, e),
            }
        }
        fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
            self.other |= f.colon_token.is_none() && self.names.iter().any(|n| is_name(&f.expr, n));
            visit::visit_field_value(self, f);
        }
        fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
            self.other |= self.names.iter().any(|n| p.ident == n);
        }
        fn visit_macro(&mut self, m: &'a syn::Macro) {
            let mut names = HashSet::new();
            super::syntax::names_in(m.tokens.clone(), &mut names);
            self.other |= self.names.iter().any(|n| names.contains(n));
        }
    }
    let mut given = Given(Vec::new(), false);
    given.visit_pat(arm.pat);
    let mut uses = Uses { names: &given.0, whole: Vec::new(), other: given.1 };
    uses.visit_block(arm.body);
    if uses.other {
        return None;
    }
    let range = at(arm.body);
    let mut text = edits.rendered(&range);
    if uses.whole.is_empty() {
        return Some(text);
    }
    // Only where nothing else was changed in it: the places are those of the text as it was.
    if text != edits.text(&range) {
        return None;
    }
    uses.whole.sort_by_key(|e| std::cmp::Reverse(at(*e).start));
    for e in uses.whole {
        text.insert(at(e).start - range.start, '&');
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::chained;

    const HIT: &str = "enum Hit { Direct { damage: i32 }, Area { x: i32, y: i32 }, Due(Due), Kill(Due) }\n";

    fn check(body: &str, new: Option<&str>) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let of = |body: &str| format!("{HIT}fn hit(hit: Hit) {{ {body} }}\n");
        assert_eq!(chained(&of(body)).as_deref().map(plain), new.map(|new| plain(&of(new))));
    }

    #[test]
    fn patterns_for_one_value_are_one_match() {
        check(
            "if let Hit::Direct { damage } = hit { hurt(damage); } else if let Hit::Area { x, y } = hit && x > 1 {
                 near(x, y);
             } else if let Hit::Due(due) = &hit { later(due, due.at); }",
            Some(
                "match hit { Hit::Direct { damage } => { hurt(damage); } Hit::Area { x, y } if x > 1 => { near(x, y); }
                 Hit::Due(due) => { later(&due, due.at); } _ => {}, }",
            ),
        );
        check(
            "if let Hit::Direct { damage } = &hit { hurt(damage); } else if let Hit::Area { x, y } = &hit {
                 near(x, y);
             } else if let Hit::Due(due) | Hit::Kill(due) = &hit { later(due); } else { unreachable!() }",
            Some(
                "match &hit { Hit::Direct { damage } => { hurt(damage); } Hit::Area { x, y } => { near(x, y); }
                 Hit::Due(due) | Hit::Kill(due) => { later(due); } }",
            ),
        );
        check(
            "if let Hit::Direct { damage } = hit { hurt(damage); } else if let Hit::Due(due) = hit { later(due); }",
            None,
        );
        check(
            "if let Some(a) = one { a } else if let Some(a) = two { a } else if let Some(a) = three { a } else { 0 }",
            None,
        );
    }
}
