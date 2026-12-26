//! A value has one name: `let knockback = &run.action;` and `knockback` further down, for
//! `let run_action = &run.action; .. let knockback = run_action;`. Of the names that a value gets, it
//! keeps the short one, if that means nothing else wherever the value is needed.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, bare, names_in, parsed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use proc_macro2::TokenTree;
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// How often a function is looked at: each time, one value after the other has gets its name.
const ROUNDS: usize = 8;

/// The program without second names.
pub fn same(text: &str) -> Option<String> {
    let mut now = None;
    for _ in 0..ROUNDS {
        let Some(new) = once(now.as_deref().unwrap_or(text)) else { break };
        now = Some(new);
    }
    now
}

fn once(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        let mut names = Names { ends: at(block).end, ..Names::default() };
        for input in &sig.inputs {
            if let syn::FnArg::Typed(p) = input {
                names.bind(&p.pat, at(block), true);
            }
        }
        names.visit_block(block);
        names.uses.sort_by_key(|u| u.at.start);
        for i in 0..names.uses.len() {
            names.uses[i].of = names.meant(&names.uses[i].name, names.uses[i].at.start);
        }
        found |= names.united(&mut edits);
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// A name that a pattern gives.
struct Bound {
    name: String,
    at: At,
    /// Where it has this meaning.
    scope: At,
    /// Whether it is nothing but a name for what it stands for.
    plain: bool,
    /// Whether it is one of the function's parameters, whose names are for those who call it too.
    given: bool,
    /// Whether it is `x` in `Point { x }`.
    short: bool,
    /// Whether it only says where the value is from: `run_owner` for `run.owner`.
    path: bool,
    /// The statement that gives it to what has a name already, and that name.
    second: Option<(At, String)>,
}

/// How a name is used.
#[derive(PartialEq)]
enum How {
    Alone,
    /// `Point { x }`.
    Short,
    /// `Point { x: name }`, with the name of the field and where all of it is.
    Field(String, At),
    /// In a text that is filled in.
    Text,
    /// In code that has another form than an expression.
    Other,
}

struct Use {
    name: String,
    at: At,
    how: How,
    /// What it stands for there.
    of: Option<usize>,
}

#[derive(Default)]
struct Names {
    bound: Vec<Bound>,
    uses: Vec<Use>,
    /// Where the block ends that is looked at.
    ends: usize,
}

impl Names {
    fn bind(&mut self, pat: &Pat, scope: At, given: bool) {
        struct All<'n>(&'n mut Vec<Bound>, At, bool, bool);
        impl<'a> Visit<'a> for All<'_> {
            fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
                let plain = p.by_ref.is_none() && p.mutability.is_none() && p.subpat.is_none();
                self.0.push(Bound {
                    name: p.ident.to_string(),
                    at: at(&p.ident),
                    scope: self.1.clone(),
                    plain,
                    given: self.2,
                    short: std::mem::take(&mut self.3),
                    path: false,
                    second: None,
                });
                visit::visit_pat_ident(self, p);
            }
            fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
                self.3 = f.colon_token.is_none();
                self.visit_pat(&f.pat);
            }
            fn visit_expr(&mut self, _: &'a Expr) {}
        }
        All(&mut self.bound, scope, given, false).visit_pat(pat);
    }

    fn used(&mut self, name: String, at: At, how: How) {
        self.uses.push(Use { name, at, how, of: None });
    }

    /// What the name stands for there.
    fn meant(&self, name: &str, place: usize) -> Option<usize> {
        let there = |b: &(usize, &Bound)| b.1.name == name && b.1.scope.contains(&place);
        self.bound.iter().enumerate().filter(there).max_by_key(|(_, b)| b.scope.start).map(|(i, _)| i)
    }

    /// Whether a value got one name for all it had.
    fn united(&self, edits: &mut Edits) -> bool {
        // By the first name of the value, which the ones after it are for as well.
        let mut first: Vec<usize> = (0..self.bound.len()).collect();
        let mut order: Vec<usize> = (0..self.bound.len()).collect();
        order.sort_by_key(|&i| self.bound[i].scope.start);
        for i in order {
            if let Some((all, name)) = &self.bound[i].second
                && let Some(of) = self.meant(name, all.start)
                && self.bound[of].plain
            {
                first[i] = first[of];
            }
        }
        let mut found = false;
        let mut touched: HashSet<&str> = HashSet::new();
        for root in 0..self.bound.len() {
            let group: Vec<usize> = (0..first.len()).filter(|&i| first[i] == root).collect();
            let names: HashSet<&str> = group.iter().map(|&i| &*self.bound[i].name).collect();
            if group.len() < 2 || names.iter().any(|n| touched.contains(n)) {
                continue;
            }
            let mut best: Vec<&str> = names.iter().copied().collect();
            best.retain(|n| !self.bound[root].given || *n == self.bound[root].name);
            let path = |n: &str| self.bound[root].path && n == self.bound[root].name;
            let number = |n: &str| n.ends_with(|c: char| c.is_ascii_digit());
            best.sort_by_key(|n| (number(n), path(n), n.len() < 3, n.len(), *n));
            let Some(name) = best.into_iter().find(|n| self.is_free(n, root, &group)) else { continue };
            self.rename(name, root, &group, edits);
            touched.extend(names);
            found = true;
        }
        found
    }

    /// The uses of the value, but for those that give it another name.
    fn of<'n>(&'n self, group: &'n [usize]) -> impl Iterator<Item = &'n Use> {
        let seconds = || group.iter().filter_map(|&i| self.bound[i].second.as_ref());
        let gives = move |u: &Use| seconds().any(|(all, _)| all.contains(&u.at.start));
        self.uses.iter().filter(move |u| u.of.is_some_and(|b| group.contains(&b)) && !gives(u))
    }

    /// Whether the name can stand for the value from the start.
    fn is_free(&self, name: &str, root: usize, group: &[usize]) -> bool {
        let from = &self.bound[root].scope;
        let others = |place: usize| {
            self.bound.iter().enumerate().any(|(i, b)| {
                let inner = b.scope.contains(&place) && b.scope.start >= from.start;
                b.name == name && inner && !group.contains(&i)
            })
        };
        // What has the name now and is something else has to get it only within this.
        let kept = self
            .uses
            .iter()
            .filter(|u| u.name == name && from.contains(&u.at.start))
            .all(|u| u.of.is_some_and(|b| group.contains(&b) || self.bound[b].scope.start >= from.start));
        kept && self.of(group).all(|u| !others(u.at.start) && (u.how != How::Other || u.name == name))
    }

    fn rename(&self, name: &str, root: usize, group: &[usize], edits: &mut Edits) {
        let first = &self.bound[root];
        if first.name != name {
            let new = if first.short { format!("{}: {name}", first.name) } else { name.to_string() };
            edits.instead(first.at.clone(), new);
        }
        for (all, _) in group.iter().filter_map(|&i| self.bound[i].second.as_ref()) {
            edits.without(all.clone());
        }
        let mut texts: Vec<(At, String)> = Vec::new();
        for u in self.of(group).filter(|u| u.name != name) {
            match &u.how {
                How::Alone => edits.instead(u.at.clone(), name),
                How::Short => edits.instead(u.at.clone(), format!("{}: {name}", u.name)),
                How::Field(field, all) if field == name => edits.instead(all.clone(), name),
                How::Field(..) => edits.instead(u.at.clone(), name),
                How::Text => {
                    if texts.last().is_none_or(|(at, _)| *at != u.at) {
                        texts.push((u.at.clone(), edits.text(&u.at).to_string()));
                    }
                    let text = &mut texts.last_mut().expect("it was just put there").1;
                    for end in ["}", ":"] {
                        *text = text.replace(&format!("{{{}{end}", u.name), &format!("{{{name}{end}"));
                    }
                }
                How::Other => {}
            }
        }
        texts.into_iter().for_each(|(at, new)| edits.instead(at, new));
    }

    /// Those in a condition, from there on until the end of what it is for.
    fn condition(&mut self, cond: &Expr, end: usize) {
        match cond {
            Expr::Let(l) => {
                self.visit_expr(&l.expr);
                self.bind(&l.pat, at(l).end..end, false);
            }
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
                self.condition(&b.left, end);
                self.condition(&b.right, end);
            }
            e => self.visit_expr(e),
        }
    }
}

/// `run` of `&mut *run`, which is the same loan for as long as it is needed.
fn lent_on(e: &Expr) -> &Expr {
    match e {
        Expr::Reference(r) if r.mutability.is_some() => match &*r.expr {
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => &u.expr,
            _ => e,
        },
        _ => e,
    }
}

impl<'a> Visit<'a> for Names {
    fn visit_block(&mut self, b: &'a syn::Block) {
        let outer = std::mem::replace(&mut self.ends, at(b).end);
        visit::visit_block(self, b);
        self.ends = outer;
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            if let Some((_, other)) = &init.diverge {
                self.visit_expr(other);
            }
        }
        self.bind(&l.pat, at(l).end..self.ends, false);
        if let (Pat::Ident(_), Some(init), Some(b)) = (&l.pat, &l.init, self.bound.last_mut()) {
            let mut e = bare(&init.expr);
            while let Expr::Reference(r) = e {
                e = bare(&r.expr);
            }
            let of = match e {
                Expr::Field(syn::ExprField { member: syn::Member::Named(name), .. }) => name.to_string(),
                _ => String::new(),
            };
            b.path = !of.is_empty() && b.name.strip_suffix(&of).is_some_and(|before| before.ends_with('_'));
        }
        if let (Pat::Ident(_), Some(init)) = (&l.pat, &l.init)
            && let Expr::Path(p) = lent_on(&init.expr)
            && let Some(of) = p.path.get_ident()
            && let Some(b) = self.bound.last_mut()
            && b.plain
            && init.diverge.is_none()
        {
            b.second = Some((at(l), of.to_string()));
        }
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        self.condition(&i.cond, at(&i.then_branch).end);
        self.visit_block(&i.then_branch);
        if let Some((_, other)) = &i.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        self.condition(&w.cond, at(&w.body).end);
        self.visit_block(&w.body);
    }

    fn visit_expr_for_loop(&mut self, f: &'a syn::ExprForLoop) {
        self.visit_expr(&f.expr);
        self.bind(&f.pat, at(&f.body), false);
        self.visit_block(&f.body);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        let end = at(a).end;
        self.bind(&a.pat, at(&a.pat).end..end, false);
        if let Some((_, guard)) = &a.guard {
            self.condition(guard, end);
        }
        self.visit_expr(&a.body);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        for p in &c.inputs {
            self.bind(p, at(&*c.body), false);
        }
        self.visit_expr(&c.body);
    }

    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        if let Some(name) = p.path.get_ident() {
            self.used(name.to_string(), at(p), How::Alone);
        }
    }

    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        if let (syn::Member::Named(field), Expr::Path(p)) = (&f.member, &f.expr)
            && let Some(name) = p.path.get_ident()
        {
            match f.colon_token {
                None => self.used(name.to_string(), at(f), How::Short),
                Some(_) => self.used(name.to_string(), at(p), How::Field(field.to_string(), at(f))),
            }
            return;
        }
        self.visit_expr(&f.expr);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let Some(all) = arguments(m) else {
            let mut names = HashSet::new();
            names_in(m.tokens.clone(), &mut names);
            names.into_iter().for_each(|n| self.used(n, at(m), How::Other));
            return;
        };
        if m.path.is_ident("matches") {
            let comma = |t: &TokenTree| matches!(t, TokenTree::Punct(p) if p.as_char() == ',');
            let mut names = HashSet::new();
            names_in(m.tokens.clone().into_iter().skip_while(|t| !comma(t)).collect(), &mut names);
            names.into_iter().for_each(|n| self.used(n, at(m), How::Other));
        }
        for a in all {
            let Expr::Lit(l) = a else {
                self.visit_expr(a);
                continue;
            };
            let mut names = HashSet::new();
            names_in(l.to_token_stream(), &mut names);
            names.into_iter().for_each(|n| self.used(n, at(l), How::Text));
        }
    }

    fn visit_stmt(&mut self, s: &'a Stmt) {
        if !matches!(s, Stmt::Item(_)) {
            visit::visit_stmt(self, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::same;

    fn check(text: &str, new: &str) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let found = same(text).unwrap_or_else(|| text.to_string());
        assert_eq!(plain(&found), plain(new), "{found}");
    }

    #[test]
    fn a_value_has_one_name() {
        check(
            "fn push(&mut self, id: usize) {
                 let run_action = &self.runs[id].action;
                 let knockback = run_action;
                 if knockback.height > 1 { self.lift(run_action.height, \"by {run_action}\"); }
                 for unit in 0..3 {
                     let knockback = run_action;
                     self.hits.push(Hit { knockback, unit, by: run_action });
                 }
             }",
            "fn push(&mut self, id: usize) {
                 let knockback = &self.runs[id].action;
                 if knockback.height > 1 { self.lift(knockback.height, \"by {run_action}\"); }
                 for unit in 0..3 {
                     self.hits.push(Hit { knockback, unit, by: knockback });
                 }
             }",
        );
        check(
            "fn pull(&self, p: usize) -> bool {
                 let p_target = self.runs[p].target;
                 let target = p_target;
                 let target2 = p_target;
                 println!(\"{p_target:?}\");
                 target2.is_some_and(|target2| self.held(target2)) || target.is_none()
             }",
            "fn pull(&self, p: usize) -> bool {
                 let target = self.runs[p].target;
                 println!(\"{target:?}\");
                 target.is_some_and(|target2| self.held(target2)) || target.is_none()
             }",
        );
        check(
            "fn aim(&self, run: &Run) { let run_action = &run.action; let target_indicator = run_action; self.f(target_indicator, run_action); }",
            "fn aim(&self, run: &Run) { let target_indicator = &run.action; self.f(target_indicator, target_indicator); }",
        );
        check(
            "fn go(&mut self, id: usize) { let run = &mut self.runs[id]; if run.on { let run = &mut *run; run.go(); } let step = &mut *run; step.go(); }",
            "fn go(&mut self, id: usize) { let run = &mut self.runs[id]; if run.on { run.go(); } run.go(); }",
        );
        check(
            "fn at(&self, spot: usize) -> usize { let place = spot; self.next(place) + spot }",
            "fn at(&self, spot: usize) -> usize { self.next(spot) + spot }",
        );
    }

    #[test]
    fn a_name_stays_where_it_means_something_else() {
        let text =
            "fn a(&self) { let mut last = self.last; let before = last; last += 1; self.f(before, last); }";
        check(text, text);
        check(
            "fn a(&self, owner: usize) { let run_owner = self.owner(owner); if self.is(owner) { let owner = run_owner; self.f(owner); } }",
            "fn a(&self, owner: usize) { let run_owner = self.owner(owner); if self.is(owner) { self.f(run_owner); } }",
        );
        check(
            "fn a(&self) { let run_owner = self.owner(); for owner in self.all() { self.f(owner, run_owner); } let owner = run_owner; self.g(owner); }",
            "fn a(&self) { let run_owner = self.owner(); for owner in self.all() { self.f(owner, run_owner); } self.g(run_owner); }",
        );
    }
}
