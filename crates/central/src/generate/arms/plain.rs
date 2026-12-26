//! What is left of the order in which a program was put together: blocks that keep nothing apart,
//! names that stand for a value on the way to the next statement, and the like.

use super::walk::{Part, walk};
use super::{Function, Item, bound_in};
use crate::generate::edits::{At, Edits, at};
use crate::generate::shorter::is_empty;
use crate::generate::syntax::{arguments, goes_first, is_name, names_in, renamed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use proc_macro2::TokenStream;
use quote::ToTokens;
use std::cell::Cell;
use syn::{Expr, Pat, Stmt};

/// Methods that are others on a loan of the element.
const OTHERS: [&str; 8] = ["clone", "cmp", "max", "min", "clamp", "partial_cmp", "to_owned", "into"];

/// The longest value that takes the place of its name.
const SHORT: usize = 28;

/// The methods of iterators whose function can as well take the elements themselves.
const TAKES: [&str; 8] = ["map", "all", "any", "for_each", "filter_map", "flat_map", "map_while", "position"];

impl Function<'_> {
    pub fn plainer(&self, item: Item) -> Option<String> {
        self.unblocked(item)
            .or_else(|| self.assigned(item))
            .or_else(|| self.given(item))
            .or_else(|| self.with_value(item))
            .or_else(|| self.or_failed(item))
            .or_else(|| self.in_place(item))
            .or_else(|| self.uncopied(item))
            .or_else(|| self.one_failure(item))
            .or_else(|| self.known_there(item))
            .or_else(|| self.unnamed(item))
            .or_else(|| self.lent_items(item))
            .or_else(|| self.shadowed(item))
            .or_else(|| self.shown(item))
            .or_else(|| self.lent_once(item))
            .or_else(|| self.among(item))
            .or_else(|| self.each_done(item))
            .or_else(|| self.copied_there(item))
            .or_else(|| self.decided(item))
    }

    /// `true && test`: the test.
    fn decided(&self, item: Item) -> Option<String> {
        let known = |e: &Expr| match bare(e) {
            Expr::Lit(syn::ExprLit { lit: syn::Lit::Bool(b), .. }) => Some(b.value),
            _ => None,
        };
        for e in all(item) {
            let Expr::Binary(b) = e else { continue };
            let and = matches!(b.op, syn::BinOp::And(_));
            if !and && !matches!(b.op, syn::BinOp::Or(_)) {
                continue;
            }
            let rest = match (known(&b.left), known(&b.right)) {
                (Some(left), _) if left == and => &b.right,
                (Some(_), _) => &b.left,
                (None, Some(right)) if right == and => &b.left,
                _ => continue,
            };
            let mut edits = Edits::new(&self.text);
            edits.instead(at(e), self.at(&**rest));
            return self.edited(&edits);
        }
        None
    }

    /// `x.peek() == '+' || x.peek() == '-'`: `matches!(x.peek(), '+' | '-')`.
    fn among(&self, item: Item) -> Option<String> {
        for e in all(item) {
            let Expr::Binary(b) = e else { continue };
            let any = matches!(b.op, syn::BinOp::Or(_));
            if !any && !matches!(b.op, syn::BinOp::And(_)) {
                continue;
            }
            let mut parts = Vec::new();
            chained(e, any, &mut parts);
            let tests: Vec<Option<(&Expr, &Expr)>> = parts.iter().map(|p| self.one_test(p, any)).collect();
            let mut from = 0;
            while from < tests.len() {
                let Some((what, _)) = tests[from] else {
                    from += 1;
                    continue;
                };
                let same = |t: &&Option<(&Expr, &Expr)>| t.is_some_and(|(w, _)| self.at(w) == self.at(what));
                let many = tests[from..].iter().take_while(same).count();
                let enough = if matches!(what, Expr::Path(_)) { 3 } else { 2 };
                if many >= enough {
                    let run = &tests[from..from + many];
                    let mut shown: Vec<&str> = run.iter().flatten().map(|(_, c)| self.at(*c)).collect();
                    let mut known = HashSet::new();
                    shown.retain(|c| known.insert(*c));
                    let not = if any { "" } else { "!" };
                    let inside: Option<Vec<&str>> =
                        shown.iter().map(|c| c.strip_prefix("Some(")?.strip_suffix(')')).collect();
                    let shown = match inside {
                        Some(all) => format!("Some({})", all.join(" | ")),
                        None => shown.join(" | "),
                    };
                    let code = format!("{not}matches!({}, {shown})", self.at(what));
                    let mut edits = Edits::new(&self.text);
                    let run = at(parts[from]).start..at(parts[from + many - 1]).end;
                    let around = all(item).into_iter().find_map(|e| match e {
                        Expr::Paren(p) if at(&*p.expr) == run => Some(at(e)),
                        _ => None,
                    });
                    edits.instead(around.unwrap_or(run), code);
                    return self.edited(&edits);
                }
                from += many;
            }
        }
        None
    }

    /// What a comparison asks about, and the constant.
    fn one_test<'e>(&self, e: &'e Expr, any: bool) -> Option<(&'e Expr, &'e Expr)> {
        let Expr::Binary(b) = e else { return None };
        let fits = if any { matches!(b.op, syn::BinOp::Eq(_)) } else { matches!(b.op, syn::BinOp::Ne(_)) };
        let known = |e: &Expr| match e {
            Expr::Lit(l) => matches!(l.lit, syn::Lit::Char(_) | syn::Lit::Int(_) | syn::Lit::Byte(_)),
            Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_)) && matches!(&*u.expr, Expr::Lit(_)),
            Expr::Path(p) => {
                let last = p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
                p.path.segments.len() > 1 && last.starts_with(char::is_uppercase)
            }
            _ => false,
        };
        // `Some(Kind::Plain)` is one, too.
        let known = |e: &Expr| match e {
            Expr::Call(c) if is_name(&c.func, "Some") && c.args.len() == 1 => known(&c.args[0]),
            e => known(e),
        };
        (fits && known(&b.right) && !known(&b.left) && self.looks(&b.left)).then_some((&b.left, &b.right))
    }

    /// Whether the expression gives the same when it is worked out again right away.
    fn looks(&self, e: &Expr) -> bool {
        match e {
            Expr::MethodCall(c) => {
                self.kinds.looks.contains(&c.method.to_string())
                    && c.args.is_empty()
                    && self.looks(&c.receiver)
            }
            Expr::Field(f) => self.looks(&f.base),
            Expr::Paren(p) => self.looks(&p.expr),
            Expr::Cast(c) => self.looks(&c.expr),
            Expr::Unary(u) => self.looks(&u.expr),
            Expr::Index(i) => self.looks(&i.expr) && self.looks(&i.index),
            _ => reads(e),
        }
    }

    /// `if let Some(id) = ids.get(&key).copied()`: `Some(&id) = ids.get(&key)`.
    fn copied_there(&self, item: Item) -> Option<String> {
        struct Lets<'t>(Vec<(&'t Pat, &'t Expr)>);
        impl<'t> Visit<'t> for Lets<'t> {
            fn visit_expr_let(&mut self, l: &'t syn::ExprLet) {
                self.0.push((&l.pat, &l.expr));
                visit::visit_expr_let(self, l);
            }
            fn visit_local(&mut self, l: &'t syn::Local) {
                if let Some(i) = l.init.as_ref().filter(|i| i.diverge.is_some()) {
                    self.0.push((&l.pat, &i.expr));
                }
                visit::visit_local(self, l);
            }
        }
        let mut lets = Lets(Vec::new());
        lets.visit_block(&item.block);
        // `if let Some(x) = found.copied() { Some(x.size) } else { None }`: clippy makes a `map` of it.
        let only = |b: &syn::Block, name: &str| match &b.stmts[..] {
            [Stmt::Expr(Expr::Call(c), None)] => matches!(&*c.func, Expr::Path(p) if p.path.is_ident(name)),
            [Stmt::Expr(Expr::Path(p), None)] => p.path.is_ident(name),
            _ => false,
        };
        let mapped: Vec<At> = all(item)
            .into_iter()
            .filter_map(|e| match e {
                Expr::If(i) => match i.else_branch.as_ref().map(|e| &*e.1) {
                    Some(Expr::Block(b)) if only(&i.then_branch, "Some") && only(&b.block, "None") => {
                        Some(at(&*i.cond))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        lets.0.retain(|(_, value)| !mapped.iter().any(|m| m.end == at(*value).end));
        for (pat, value) in lets.0 {
            if let Pat::TupleStruct(t) = pat
                && t.path.is_ident("Some")
                && let Some(Pat::Ident(name)) = t.elems.first()
                && name.mutability.is_none()
                && name.by_ref.is_none()
                && name.subpat.is_none()
                && let Expr::MethodCall(copied) = value
                && copied.method == "copied"
            {
                let mut edits = Edits::new(&self.text);
                edits.instead(at(&copied.receiver).end..at(copied).end, "");
                edits.put(at(name).start..at(name).start, "&");
                return self.edited(&edits);
            }
        }
        None
    }

    /// `if let Some(x) = &filter`, where `filter` is a loan already.
    fn lent_once(&self, item: Item) -> Option<String> {
        for e in all(item) {
            let of = match e {
                Expr::Let(l) => &*l.expr,
                Expr::Match(m) => &*m.expr,
                _ => continue,
            };
            if let Expr::Reference(r) = of
                && r.mutability.is_none()
                && let Expr::Path(p) = &*r.expr
                && let Some(name) = p.path.get_ident()
                && self.is_loan(item, &name.to_string())
            {
                let mut edits = Edits::new(&self.text);
                edits.instead(at(of), name.to_string());
                return self.edited(&edits);
            }
        }
        None
    }

    /// Whether the name is always one of a loan: a parameter, or a part of something lent.
    fn is_loan(&self, item: Item, name: &str) -> bool {
        struct Given<'n>(&'n str, bool);
        impl<'a> Visit<'a> for Given<'_> {
            fn visit_local(&mut self, l: &'a syn::Local) {
                self.1 |= super::walk::binds(&l.pat, self.0);
                visit::visit_local(self, l);
            }
            fn visit_expr_let(&mut self, l: &'a syn::ExprLet) {
                self.1 |= super::walk::binds(&l.pat, self.0);
                visit::visit_expr_let(self, l);
            }
            fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
                self.1 |= super::walk::binds(&l.pat, self.0);
                visit::visit_expr_for_loop(self, l);
            }
            fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
                self.1 |= c.inputs.iter().any(|p| super::walk::binds(p, self.0));
                visit::visit_expr_closure(self, c);
            }
        }
        let mut given = Given(name, false);
        given.visit_block(&item.block);
        !given.1 && name != "self" && self.is_borrow(item, name) == Some(true)
    }

    /// `if let Some(filter2) = &filter { .. }`: what is in it can have its name, where nothing in
    /// the block needs the whole.
    fn shadowed(&self, item: Item) -> Option<String> {
        for e in all(item) {
            let Expr::If(i) = e else { continue };
            let mut parts = Vec::new();
            conditions(&i.cond, &mut parts);
            for (n, part) in parts.iter().enumerate() {
                let Expr::Let(l) = part else { continue };
                let Pat::TupleStruct(p) = &*l.pat else { continue };
                let (1, Some(Pat::Ident(name))) = (p.elems.len(), p.elems.first()) else { continue };
                let whole = match bare(&l.expr) {
                    Expr::Reference(r) => bare(&r.expr),
                    e => e,
                };
                let Expr::Path(whole) = whole else { continue };
                let Some(whole) = whole.path.get_ident().map(ToString::to_string) else { continue };
                let mine = name.ident.to_string();
                let number = mine.strip_prefix(&whole).unwrap_or_default();
                if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let mut after: Vec<TokenStream> =
                    parts[n + 1..].iter().map(ToTokens::to_token_stream).collect();
                after.push(i.then_branch.to_token_stream());
                let mut names = HashSet::new();
                after.iter().for_each(|t| names_in(t.clone(), &mut names));
                if names.contains(&whole) {
                    continue;
                }
                let mut edits = Edits::new(&self.text);
                edits.instead(at(&name.ident), whole.clone());
                after.into_iter().for_each(|t| renamed(t, &mine, &whole, &mut edits));
                return self.edited(&edits);
            }
        }
        None
    }

    /// `println!("{}", *x)`: a loan is shown as what it lends.
    fn shown(&self, item: Item) -> Option<String> {
        const SHOW: [&str; 7] = ["format", "println", "print", "eprintln", "eprint", "write", "writeln"];
        struct Macros<'t>(Vec<&'t syn::Macro>);
        impl<'t> Visit<'t> for Macros<'t> {
            fn visit_macro(&mut self, m: &'t syn::Macro) {
                self.0.push(m);
                arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
            }
        }
        let mut macros = Macros(Vec::new());
        macros.visit_block(&item.block);
        for m in macros.0 {
            if !SHOW.iter().any(|s| m.path.is_ident(s)) {
                continue;
            }
            let all = arguments(m).unwrap_or_default();
            let text = all.iter().position(|e| matches!(e, Expr::Lit(_)));
            let Some(text) = text else { continue };
            let said = self.at(all[text]);
            // A number that says how wide something is has to be one.
            if ["$", ".*", "\\u{"].iter().any(|s| said.contains(s)) {
                continue;
            }
            for (n, e) in all[text + 1..].iter().enumerate() {
                // A static that is worked out late is not what it lends: it shows how it is made.
                let is_static = |e: &Expr| {
                    let name = if let Expr::Path(p) = e { p.path.get_ident() } else { None };
                    name.is_some_and(|n| !n.to_string().contains(|c: char| c.is_lowercase()))
                };
                let shown = match e {
                    Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) && !is_static(&u.expr) => &*u.expr,
                    e => e,
                };
                if let Expr::Path(p) = shown
                    && let Some(name) = p.path.get_ident()
                    && name != "self"
                    && let Some(place) = nth_place(said, n)
                {
                    let mut edits = Edits::new(&self.text);
                    let start = at(all[text]).start + place;
                    edits.instead(start..start, name.to_string());
                    edits.without(at(all[text + n]).end..at(*e).end);
                    return self.edited(&edits);
                }
            }
        }
        None
    }

    /// `if let Some(row) = if at < 0 { None } else { Some(at) } { .. } else { .. }`: the inner test
    /// says which of the two it is.
    fn known_there<'t>(&self, item: Item<'t>) -> Option<String> {
        let only = |b: &'t syn::Block| match &b.stmts[..] {
            [Stmt::Expr(e, None)] => Some(e),
            _ => None,
        };
        let some = |e: &'t Expr| match e {
            Expr::Call(c) if is_name(&c.func, "Some") && c.args.len() == 1 => Some(&c.args[0]),
            _ => None,
        };
        for e in all(item) {
            let Expr::If(i) = e else { continue };
            let Expr::Let(l) = &*i.cond else { continue };
            let Pat::TupleStruct(p) = &*l.pat else { continue };
            let Expr::If(test) = bare(&l.expr) else { continue };
            let Some((_, other)) = &test.else_branch else { continue };
            let Expr::Block(other) = &**other else { continue };
            let (Some(a), Some(b)) = (only(&test.then_branch), only(&other.block)) else { continue };
            let (value, there) = match (some(a), some(b)) {
                (Some(value), None) if is_name(b, "None") => (value, true),
                (None, Some(value)) if is_name(a, "None") => (value, false),
                _ => continue,
            };
            if !p.path.is_ident("Some") || p.elems.len() != 1 || matches!(&*test.cond, Expr::Let(_)) {
                continue;
            }
            let (name, value) = (self.at(&p.elems[0]), self.at(value));
            let mut names = HashSet::new();
            names_in(i.then_branch.to_token_stream(), &mut names);
            let then = if syn::parse_str::<syn::Ident>(value).is_ok() && !names.contains(value) {
                // The value has a name, which does as well.
                let mut edits = Edits::new(&self.text);
                renamed(i.then_branch.to_token_stream(), name, value, &mut edits);
                edits.rendered(&at(&i.then_branch))
            } else {
                format!("{{\nlet {name} = {value};\n{}\n}}", self.inside(&i.then_branch).trim())
            };
            let missing = i.else_branch.as_ref().map(|(_, e)| match &**e {
                Expr::Block(_) => self.at(&**e).to_string(),
                e => format!("{{\n{}\n}}", self.at(e)),
            });
            let new = match (there, missing) {
                (true, Some(other)) => format!("if {} {then} else {other}", self.at(&*test.cond)),
                (true, None) => format!("if {} {then}", self.at(&*test.cond)),
                (false, Some(other)) => format!("if {} {other} else {then}", self.at(&*test.cond)),
                (false, None) => format!("if {} {then}", self.against(&test.cond)),
            };
            let mut edits = Edits::new(&self.text);
            edits.instead(at(e), new);
            return self.edited(&edits);
        }
        None
    }

    /// The test for the opposite.
    fn against(&self, test: &Expr) -> String {
        let whole = |e: &Expr| matches!(bare(e), Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(_), .. }));
        if let Expr::Binary(b) = bare(test) {
            // Neither holds for what is no number.
            let ordered = whole(&b.left) || whole(&b.right);
            let other = match b.op {
                syn::BinOp::Eq(_) => Some("!="),
                syn::BinOp::Ne(_) => Some("=="),
                syn::BinOp::Lt(_) if ordered => Some(">="),
                syn::BinOp::Le(_) if ordered => Some(">"),
                syn::BinOp::Gt(_) if ordered => Some("<="),
                syn::BinOp::Ge(_) if ordered => Some("<"),
                _ => None,
            };
            if let Some(op) = other {
                return format!("{} {op} {}", self.at(&*b.left), self.at(&*b.right));
            }
        }
        match bare(test) {
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => self.at(bare(&u.expr)).to_string(),
            e @ (Expr::Path(_) | Expr::MethodCall(_) | Expr::Call(_) | Expr::Field(_) | Expr::Macro(_)) => {
                format!("!{}", self.at(e))
            }
            e => format!("!({})", self.at(e)),
        }
    }

    /// `if let Some(_x) = &place`, where nothing uses the name.
    fn unnamed(&self, item: Item) -> Option<String> {
        for e in all(item) {
            let Expr::If(i) = e else { continue };
            let Expr::Let(l) = &*i.cond else { continue };
            let Pat::TupleStruct(p) = &*l.pat else { continue };
            let test = match p.path.get_ident().map(ToString::to_string).as_deref() {
                Some("Some") => "is_some",
                Some("Ok") => "is_ok",
                Some("Err") => "is_err",
                _ => continue,
            };
            let named = match p.elems.first() {
                Some(Pat::Wild(_)) => false,
                Some(Pat::Ident(name)) if name.subpat.is_none() => {
                    let mut names = HashSet::new();
                    names_in(i.then_branch.to_token_stream(), &mut names);
                    names.contains(&name.ident.to_string())
                }
                _ => continue,
            };
            let value = match bare(&l.expr) {
                Expr::Reference(r) => bare(&r.expr),
                e => e,
            };
            let short = matches!(value, Expr::Path(_) | Expr::Field(_) | Expr::MethodCall(_) | Expr::Call(_));
            if named || !short {
                continue;
            }
            let mut edits = Edits::new(&self.text);
            edits.instead(at(l), format!("{}.{test}()", self.at(value)));
            return self.edited(&edits);
        }
        None
    }

    /// `for x in [a.clone(), b.clone()]`: the loop can do with loans.
    fn lent_items<'t>(&self, item: Item<'t>) -> Option<String> {
        for e in all(item) {
            let Expr::ForLoop(l) = e else { continue };
            let Expr::Array(items) = &*l.expr else { continue };
            let copied = |e: &'t Expr| match e {
                Expr::MethodCall(m) if m.method == "clone" && matches!(&*m.receiver, Expr::Path(_)) => {
                    Some(&*m.receiver)
                }
                _ => None,
            };
            let of: Option<Vec<&Expr>> = items.elems.iter().map(copied).collect();
            let Some(of) = of.filter(|of| !of.is_empty()) else { continue };
            let items: Vec<String> = of.iter().map(|e| format!("&{}", self.at(*e))).collect();
            let mut edits = Edits::new(&self.text);
            edits.instead(at(&*l.expr), format!("[{}]", items.join(", ")));
            return self.edited(&edits);
        }
        None
    }

    fn edited(&self, edits: &Edits) -> Option<String> {
        Some(edits.rendered(&(0..self.text.len())))
    }

    /// `{ let a = b; f(a); }` among other statements, where nothing after it has a name of its.
    fn unblocked(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            for (i, s) in block.stmts.iter().enumerate() {
                let Stmt::Expr(Expr::Block(b), semi) = s else { continue };
                if b.label.is_some() || !b.attrs.is_empty() || b.block.stmts.is_empty() {
                    continue;
                }
                let mut names = HashSet::new();
                b.block.stmts.iter().for_each(|s| bound_in(s, &mut names));
                let mut after = HashSet::new();
                block.stmts[i + 1..].iter().for_each(|s| names_in(s.to_token_stream(), &mut after));
                if !names.is_disjoint(&after) {
                    continue;
                }
                // What it gives is what the block around it gives, or nothing.
                let last = i + 1 == block.stmts.len();
                let value = matches!(b.block.stmts.last(), Some(Stmt::Expr(e, None)) if !ends_alone(e));
                if value && !last {
                    continue;
                }
                // The locks that it takes are given back at its end.
                if !last && b.block.stmts.iter().any(crate::generate::locks::holds) {
                    continue;
                }
                let mut inside = self.inside(&b.block).trim().to_string();
                if value && semi.is_some() {
                    inside.push(';');
                }
                let mut edits = Edits::new(&self.text);
                edits.instead(at(s), inside);
                return self.edited(&edits);
            }
        }
        None
    }

    /// `match kind { A => x = 1, B => x = 2 }`, and the same of an `if`: one assignment.
    fn assigned(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            for s in &block.stmts {
                let Stmt::Expr(e @ (Expr::Match(_) | Expr::If(_)), semi) = s else { continue };
                let mut all = Assigned { of: self, to: None, times: 0, edits: Edits::new(&self.text) };
                if !all.leaf(e) || all.times == 0 {
                    continue;
                }
                let to = all.to.expect("it is assigned");
                all.edits.put(at(e).start..at(e).start, format!("{to} = "));
                if semi.is_none() {
                    all.edits.put(at(e).end..at(e).end, ";");
                }
                return self.edited(&all.edits);
            }
        }
        None
    }

    /// `let x: T; x = value;`
    fn given(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            for pair in block.stmts.windows(2) {
                let [Stmt::Local(l), Stmt::Expr(Expr::Assign(a), Some(_))] = pair else { continue };
                let name = match &l.pat {
                    Pat::Ident(i) => i,
                    Pat::Type(t) => match &*t.pat {
                        Pat::Ident(i) => i,
                        _ => continue,
                    },
                    _ => continue,
                };
                if l.init.is_some() || !is_name(&a.left, &name.ident.to_string()) {
                    continue;
                }
                let mut edits = Edits::new(&self.text);
                let new = format!("let {} = {};", self.at(&l.pat), self.at(&*a.right));
                edits.instead(at(l).start..at(&pair[1]).end, new);
                return self.edited(&edits);
            }
        }
        None
    }

    /// `let Some(x) = value else { return Err(e); }; Ok(x)`: `value.ok_or_else(|| e)`.
    fn or_failed(&self, item: Item) -> Option<String> {
        for (block, tail) in self.blocks(item) {
            let [.., Stmt::Local(l), Stmt::Expr(last, None)] = &block.stmts[..] else { continue };
            let (Pat::TupleStruct(p), Some(init), Expr::Call(c)) = (&l.pat, &l.init, last) else { continue };
            let is = |p: &syn::Path, name: &str| p.is_ident(name);
            let (Some(Pat::Ident(name)), Some((_, other)), true) =
                (p.elems.first(), &init.diverge, is(&p.path, "Some"))
            else {
                continue;
            };
            let name = name.ident.to_string();
            let done = matches!(&*c.func, Expr::Path(p) if is(&p.path, "Ok"));
            if !tail || !done || c.args.len() != 1 || !is_name(&c.args[0], &name) {
                continue;
            }
            let Expr::Block(other) = &**other else { continue };
            let [Stmt::Expr(Expr::Return(r), _)] = &other.block.stmts[..] else { continue };
            let Some(Expr::Call(failure)) = r.expr.as_deref() else { continue };
            if !matches!(&*failure.func, Expr::Path(p) if is(&p.path, "Err")) || failure.args.len() != 1 {
                continue;
            }
            let failure = &failure.args[0];
            let plain = matches!(failure, Expr::Path(_) | Expr::Lit(_));
            let how = if plain { "ok_or(" } else { "ok_or_else(|| " };
            let value = self.at(&*init.expr);
            let value = match &*init.expr {
                Expr::Path(_) | Expr::Field(_) | Expr::MethodCall(_) | Expr::Call(_) | Expr::Index(_) => {
                    value.to_string()
                }
                Expr::Reference(r) if matches!(&*r.expr, Expr::Path(_) | Expr::Field(_) | Expr::Index(_)) => {
                    let way = if r.mutability.is_some() { "as_mut" } else { "as_ref" };
                    format!("{}.{way}()", self.at(&*r.expr))
                }
                _ => format!("({value})"),
            };
            let new = format!("{value}.{how}{})", self.at(failure));
            let mut edits = Edits::new(&self.text);
            edits.instead(at(l).start..at(last).end, new);
            return self.edited(&edits);
        }
        None
    }

    /// `Ok(match kind { A => 1, _ => { return Err(e); } })`: each of the arms says how it went.
    fn each_done(&self, item: Item) -> Option<String> {
        for (block, tail) in self.blocks(item) {
            let Some(Stmt::Expr(last, None)) = block.stmts.last().filter(|_| tail) else { continue };
            let Expr::Call(c) = last else { continue };
            let done = matches!(&*c.func, Expr::Path(p) if p.path.is_ident("Ok"));
            let (true, 1, Expr::Match(m)) = (done, c.args.len(), bare(c.args.first()?)) else { continue };
            let mut edits = Edits::new(&self.text);
            let mut left = false;
            for arm in &m.arms {
                // The value of the arm, behind the statements that come first in it.
                let value = match &*arm.body {
                    Expr::Block(b) if b.label.is_none() => match b.block.stmts.last() {
                        Some(Stmt::Expr(e, semi)) if semi.is_none() || matches!(e, Expr::Return(_)) => e,
                        Some(Stmt::Macro(m)) if super::fails(&m.mac) => continue,
                        _ => return None,
                    },
                    e => e,
                };
                match value {
                    Expr::Return(r) => {
                        left = true;
                        let end = at(value).end;
                        let semi = usize::from(self.text[end..].starts_with(';'));
                        edits.instead(
                            at(value).start..end + semi,
                            r.expr.as_ref().map_or("()", |e| self.at(&**e)),
                        );
                    }
                    Expr::Macro(m) if super::fails(&m.mac) => {}
                    Expr::If(_) | Expr::Match(_) => return None,
                    e => {
                        edits.put(at(e).start..at(e).start, "Ok(");
                        edits.put(at(e).end..at(e).end, ")");
                    }
                }
            }
            if !left {
                continue;
            }
            let whole = edits.rendered(&at(m));
            let mut edits = Edits::new(&self.text);
            edits.instead(at(last), whole);
            return self.edited(&edits);
        }
        None
    }

    /// `let x = value; x`, `let x = value; Ok(x)` and `let x = value?; Ok(x)`.
    fn with_value(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            let [.., Stmt::Local(l), Stmt::Expr(last, None)] = &block.stmts[..] else { continue };
            let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
            if init.diverge.is_some() || name.by_ref.is_some() || name.subpat.is_some() {
                continue;
            }
            let name = name.ident.to_string();
            let value = self.at(&*init.expr);
            let new = match last {
                e if is_name(e, &name) => value.to_string(),
                Expr::Call(c) if c.args.len() == 1 && is_name(&c.args[0], &name) => {
                    match (&*c.func, &*init.expr) {
                        (Expr::Path(p), Expr::Try(t)) if p.path.is_ident("Ok") => self.at(&*t.expr).into(),
                        (Expr::Path(p), _) if p.path.is_ident("Ok") || p.path.is_ident("Some") => {
                            format!("{}({value})", self.at(&*c.func))
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let mut edits = Edits::new(&self.text);
            edits.instead(at(l).start..at(last).end, new);
            return self.edited(&edits);
        }
        None
    }

    /// `let at = self.n; self.x[at] = 0;` where nothing else asks for `at`.
    fn in_place(&self, item: Item) -> Option<String> {
        for (block, _) in self.blocks(item) {
            for (i, pair) in block.stmts.windows(2).enumerate() {
                let [Stmt::Local(l), next] = pair else { continue };
                let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { continue };
                let plain = reads(&init.expr) || is_empty(&init.expr);
                if name.mutability.is_some() || init.diverge.is_some() || !plain {
                    continue;
                }
                let value = self.at(&*init.expr);
                if value.len() > SHORT || self.at(next).contains('\n') || self.at(next).len() > 90 {
                    continue;
                }
                let name = name.ident.to_string();
                let Some(place) = self.only_use(&block.stmts[i + 1..], &name) else { continue };
                let target = match next {
                    Stmt::Expr(Expr::Assign(a), _) if reads(&a.right) && !contains(&a.right, &place) => {
                        Some(&a.left)
                    }
                    _ => None,
                };
                let first = match target {
                    Some(target) => crate::generate::syntax::first_in(target, &place),
                    None => goes_first(next, &place),
                };
                if !first {
                    continue;
                }
                let atom = matches!(
                    bare(&init.expr),
                    Expr::Path(_)
                        | Expr::Field(_)
                        | Expr::MethodCall(_)
                        | Expr::Call(_)
                        | Expr::Lit(_)
                        | Expr::Index(_)
                );
                let around = self.text[..place.start].trim_end().ends_with(['(', '[', ','])
                    && self.text[place.end..].trim_start().starts_with([')', ']', ',']);
                let whole = self.text[..place.start].trim_end().ends_with(" =")
                    && self.text[place.end..].starts_with(';');
                let mut edits = Edits::new(&self.text);
                edits.put(place, if atom || around || whole { value.into() } else { format!("({value})") });
                edits.without(at(l));
                return self.edited(&edits);
            }
        }
        None
    }

    /// The place of the only use of a name, if it is in the first of the statements and not in a
    /// text, in what runs several times or under a condition.
    fn only_use(&self, stmts: &[Stmt], name: &str) -> Option<At> {
        let (uses, shown, short) = (Cell::new(0), Cell::new(false), Cell::new(false));
        let mut place = 0..0;
        walk(
            &[Part::Stmts(stmts)],
            name,
            &mut |e, parent| {
                if is_name(e, name) {
                    uses.set(uses.get() + 1);
                    short.set(short.get() || *parent == super::Parent::Shorthand);
                    place = at(e);
                }
            },
            &mut |n, _| shown.set(shown.get() || n == name),
        );
        let first = at(&stmts[0]);
        let fine = uses.get() == 1 && !shown.get() && !short.get() && place.end <= first.end;
        fine.then_some(place)
    }

    /// `items.iter().copied().map(|it| it.name())`
    fn uncopied(&self, item: Item) -> Option<String> {
        struct Calls<'t>(Vec<&'t syn::ExprMethodCall>);
        impl<'t> Visit<'t> for Calls<'t> {
            fn visit_expr_method_call(&mut self, c: &'t syn::ExprMethodCall) {
                self.0.push(c);
                visit::visit_expr_method_call(self, c);
            }
            fn visit_macro(&mut self, m: &'t syn::Macro) {
                arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
            }
        }
        let mut calls = Calls(Vec::new());
        calls.visit_block(&item.block);
        for c in calls.0 {
            let Expr::MethodCall(copied) = &*c.receiver else { continue };
            let Expr::MethodCall(iter) = &*copied.receiver else { continue };
            if copied.method != "copied" || iter.method != "iter" || !iter.args.is_empty() {
                continue;
            }
            let how = c.method.to_string();
            let (true, Some(Expr::Closure(f))) = (TAKES.contains(&how.as_str()), c.args.first()) else {
                continue;
            };
            let (1, Some(Pat::Ident(p))) = (f.inputs.len(), f.inputs.first()) else { continue };
            let (name, fine) = (p.ident.to_string(), Cell::new(true));
            walk(
                &[Part::Expr(&f.body)],
                &name,
                &mut |e, parent| {
                    let called =
                        matches!(parent, super::Parent::Receiver(m) if !OTHERS.contains(&m.as_str()));
                    fine.set(fine.get() && (!is_name(e, &name) || called));
                },
                &mut |n, _| fine.set(fine.get() && n != name),
            );
            if fine.get() {
                let mut edits = Edits::new(&self.text);
                edits.instead(at(&*copied.receiver).end..at(copied).end, "");
                return self.edited(&edits);
            }
        }
        None
    }

    /// `_ => { panic!(..); }`, and `Some(n) => { total += n; }`
    fn one_failure(&self, item: Item) -> Option<String> {
        struct Arms<'a>(Vec<&'a syn::Arm>);
        impl<'a> Visit<'a> for Arms<'a> {
            fn visit_arm(&mut self, a: &'a syn::Arm) {
                self.0.push(a);
                visit::visit_arm(self, a);
            }
        }
        let mut arms = Arms(Vec::new());
        arms.visit_block(&item.block);
        for a in arms.0 {
            let Expr::Block(b) = &*a.body else { continue };
            let [only] = &b.block.stmts[..] else { continue };
            let code = match only {
                Stmt::Macro(m) if super::fails(&m.mac) || prints(&m.mac) => self.at(&m.mac),
                Stmt::Expr(e, Some(_)) if gives_nothing(e) => self.at(e),
                _ => continue,
            };
            if b.label.is_some() || !b.attrs.is_empty() {
                continue;
            }
            let mut edits = Edits::new(&self.text);
            let comma = if a.comma.is_some() { "" } else { "," };
            edits.instead(at(b), format!("{code}{comma}"));
            return self.edited(&edits);
        }
        None
    }
}

/// What the branches of a statement give a value to, and the changes that leave only the value.
struct Assigned<'f, 'k> {
    of: &'f Function<'k>,
    to: Option<String>,
    times: usize,
    edits: Edits<'f>,
}

impl Assigned<'_, '_> {
    /// Whether the branch ends with an assignment to the same place as the others, or leaves.
    fn leaf(&mut self, e: &Expr) -> bool {
        match e {
            Expr::Assign(a) => self.value(a, at(a)),
            Expr::Block(b) => b.label.is_none() && b.attrs.is_empty() && self.block(&b.block),
            Expr::Match(m) => m.arms.iter().all(|a| self.leaf(&a.body)),
            Expr::If(i) => {
                self.block(&i.then_branch) && i.else_branch.as_ref().is_some_and(|(_, e)| self.leaf(e))
            }
            e => super::leaves_expr(e),
        }
    }

    fn block(&mut self, b: &syn::Block) -> bool {
        if super::leaves(b) {
            return true;
        }
        let Some(last) = b.stmts.last() else { return false };
        let mut names = HashSet::new();
        b.stmts.iter().for_each(|s| bound_in(s, &mut names));
        let done = match last {
            Stmt::Expr(Expr::Assign(a), _) => self.value(a, at(last)),
            Stmt::Expr(e @ (Expr::Match(_) | Expr::If(_)), semi) => {
                if let Some(semi) = semi {
                    self.edits.put(at(semi), "");
                }
                self.leaf(e)
            }
            _ => false,
        };
        done && self.to.as_ref().is_none_or(|to| !names.iter().any(|n| to.split(['.', '*']).any(|w| w == n)))
    }

    fn value(&mut self, a: &syn::ExprAssign, whole: At) -> bool {
        let to = self.of.at(&*a.left).to_string();
        self.edits.instead(whole, self.of.at(&*a.right));
        self.times += 1;
        super::is_place(&a.left) && !to.contains('[') && *self.to.get_or_insert_with(|| to.clone()) == to
    }
}

/// Where the name of what fills the `n`th place of a text belongs, if the place has none.
fn nth_place(text: &str, n: usize) -> Option<usize> {
    let mut open = 0;
    let mut found = Vec::new();
    while let Some(i) = text[open..].find('{') {
        let at = open + i + 1;
        if text[at..].starts_with('{') {
            open = at + 1;
            continue;
        }
        if text[at..].starts_with(['}', ':']) {
            found.push(at);
        }
        open = at;
    }
    found.get(n).copied()
}

/// The parts of `a || b || c`, or of `a && b && c`.
fn chained<'e>(e: &'e Expr, any: bool, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary(b)
            if any && matches!(b.op, syn::BinOp::Or(_)) || !any && matches!(b.op, syn::BinOp::And(_)) =>
        {
            chained(&b.left, any, out);
            chained(&b.right, any, out);
        }
        e => out.push(e),
    }
}

/// The parts of a condition, in the order in which they are tested.
fn conditions<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
            conditions(&b.left, out);
            conditions(&b.right, out);
        }
        e => out.push(e),
    }
}

/// All the expressions of a function.
pub fn all<'t>(item: Item<'t>) -> Vec<&'t Expr> {
    struct All<'t>(Vec<&'t Expr>);
    impl<'t> Visit<'t> for All<'t> {
        fn visit_expr(&mut self, e: &'t Expr) {
            self.0.push(e);
            visit::visit_expr(self, e);
        }
        fn visit_macro(&mut self, m: &'t syn::Macro) {
            arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
        }
    }
    let mut out = All(Vec::new());
    out.visit_block(&item.block);
    out.0
}

fn prints(m: &syn::Macro) -> bool {
    m.path
        .get_ident()
        .is_some_and(|i| ["println", "print", "eprintln", "eprint"].iter().any(|name| i == name))
}

/// Whether the expression is one that has no value.
fn gives_nothing(e: &Expr) -> bool {
    match e {
        Expr::Assign(_) => true,
        Expr::Binary(b) => crate::generate::syntax::is_assignment(&b.op),
        Expr::MethodCall(m) => ["push", "push_str", "push_back", "push_front", "clear", "sort"]
            .iter()
            .any(|name| m.method == name),
        _ => false,
    }
}

fn bare(e: &Expr) -> &Expr {
    crate::generate::syntax::bare(e)
}

fn contains(e: &Expr, part: &At) -> bool {
    let all = at(e);
    all.start <= part.start && part.end <= all.end
}

/// Whether the expression only looks at places and reckons with what is there.
fn reads(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) | Expr::Path(_) => true,
        Expr::Paren(p) => reads(&p.expr),
        Expr::Field(f) => reads(&f.base),
        Expr::Cast(c) => reads(&c.expr),
        Expr::Unary(u) => reads(&u.expr),
        Expr::Index(i) => reads(&i.expr) && reads(&i.index),
        Expr::Binary(b) => {
            !crate::generate::syntax::is_assignment(&b.op) && reads(&b.left) && reads(&b.right)
        }
        Expr::MethodCall(c) => {
            ["len", "is_empty", "abs", "min", "max"].iter().any(|m| c.method == m)
                && reads(&c.receiver)
                && c.args.iter().all(reads)
        }
        _ => false,
    }
}

/// Whether the expression is a statement without a semicolon, and gives nothing.
fn ends_alone(e: &Expr) -> bool {
    matches!(e, Expr::ForLoop(_) | Expr::While(_) | Expr::Assign(_))
        || matches!(e, Expr::If(i) if i.else_branch.is_none())
}
