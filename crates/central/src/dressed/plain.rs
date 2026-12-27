//! No brackets around what holds together by itself, `self.words[i].is_some().then_some(1)`, no `!!`, and
//! names that say what a thing is for what is only `this`.

use crate::generate::edits::{Edits, at};
use crate::generate::named::is_keyword;
use crate::generate::snake;
use crate::generate::syntax::{all_functions, arguments, names_in, parsed, renamed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeMap;
use syn::{Expr, Pat, Stmt};

/// A name with more letters than that says more with its last word alone.
const LONG: usize = 16;

/// The program without such brackets, if it has any.
pub fn unwrapped(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut brackets = Brackets { edits: Edits::new(text), found: false };
    brackets.visit_file(&file);
    brackets.found.then(|| brackets.edits.rendered(&(0..text.len())))
}

struct Brackets<'t> {
    edits: Edits<'t>,
    found: bool,
}

impl Brackets<'_> {
    /// What stands beside an operator that holds less tightly than `*` does.
    fn beside(&mut self, e: &Expr) {
        if let Expr::Paren(p) = e
            && matches!(&*p.expr, Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)))
        {
            self.without(p);
        }
    }

    fn without(&mut self, p: &syn::ExprParen) {
        self.edits.put(at(&p.paren_token.span.open()), "");
        self.edits.put(at(&p.paren_token.span.close()), "");
        self.found = true;
    }
}

impl<'a> Visit<'a> for Brackets<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Binary(b) => {
                self.beside(&b.left);
                self.beside(&b.right);
            }
            Expr::Cast(c) => self.beside(&c.expr),
            Expr::Unary(u) => {
                // `!!ready`
                if let (syn::UnOp::Not(first), Expr::Unary(inner)) = (u.op, &*u.expr)
                    && let syn::UnOp::Not(second) = inner.op
                {
                    self.edits.put(at(&first), "");
                    self.edits.put(at(&second), "");
                    self.found = true;
                }
            }
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_expr_paren(&mut self, p: &'a syn::ExprParen) {
        let whole = matches!(
            &*p.expr,
            Expr::Call(_)
                | Expr::Field(_)
                | Expr::Index(_)
                | Expr::MethodCall(_)
                | Expr::Path(_)
                | Expr::Paren(_)
                | Expr::Try(_)
        );
        // Braces could end a condition.
        if whole && !self.edits.text(&at(p)).contains('{') {
            self.without(p);
        }
        visit::visit_expr_paren(self, p);
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        match &*c.func {
            // A function in a field is called through brackets.
            Expr::Paren(p) => self.visit_expr(&p.expr),
            f => self.visit_expr(f),
        }
        c.args.iter().for_each(|a| self.visit_expr(a));
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

/// The program with a name for what its functions make and call `this`.
pub fn called(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for item in &file.items {
        let (of, functions): (String, Vec<(&syn::Signature, &syn::Block)>) = match item {
            syn::Item::Fn(f) => (String::new(), vec![(&f.sig, &f.block)]),
            syn::Item::Impl(i) => {
                let functions = i.items.iter().filter_map(|f| match f {
                    syn::ImplItem::Fn(f) => Some((&f.sig, &f.block)),
                    _ => None,
                });
                (crate::generate::syntax::type_name(&i.self_ty).unwrap_or_default(), functions.collect())
            }
            _ => continue,
        };
        for (sig, block) in functions {
            let mut made = Made { of: &of, name: None, id: None, times: HashMap::new() };
            made.visit_block(block);
            if made.times.get("this") != Some(&1) {
                continue;
            }
            let mut taken = HashSet::new();
            names_in(sig.to_token_stream(), &mut taken);
            if taken.contains("this") {
                continue;
            }
            let given = usize::from(sig.inputs.iter().any(|i| {
                matches!(i, syn::FnArg::Typed(t) if matches!(&*t.pat, Pat::Ident(p) if made.id.as_ref().is_some_and(|id| p.ident == id)))
            }));
            names_in(block.to_token_stream(), &mut taken);
            if let Some(id) = made.id {
                // The thing gets the name that its number had.
                let new = if taken.contains("id") { format!("{id}_id") } else { "id".to_string() };
                if made.times.get(&id).copied().unwrap_or(0) + given == 1 && !taken.contains(&new) {
                    renamed(sig.to_token_stream(), &id, &new, &mut edits);
                    renamed(block.to_token_stream(), &id, &new, &mut edits);
                    renamed(block.to_token_stream(), "this", &id, &mut edits);
                    found = true;
                }
                continue;
            }
            let Some(name) = made.name else { continue };
            if !taken.contains(&name) && !is_keyword(&name) {
                renamed(block.to_token_stream(), "this", &name, &mut edits);
                found = true;
            }
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// The program with shorter names for the parts of things of several kinds: `Projectile(projectile)` for
/// `Projectile(battle_entity_projectile)`.
pub fn short(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut found = false;
    for (_, _, sig, block) in all_functions(&file) {
        let mut kinds = Kinds { short: BTreeMap::new(), all: HashMap::new() };
        kinds.visit_block(block);
        let mut taken = HashSet::new();
        names_in(sig.to_token_stream(), &mut taken);
        names_in(block.to_token_stream(), &mut taken);
        for (name, short) in kinds.short {
            if let [first, others @ ..] = &short[..]
                && others.iter().all(|other| other == first)
                && kinds.all[&name] == short.len()
                && !is_keyword(first)
                && taken.insert(first.clone())
            {
                renamed(block.to_token_stream(), &name, first, &mut edits);
                found = true;
            }
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// The names in patterns.
struct Kinds {
    /// Those that end in the name of the kind that they are the part of, with that.
    short: BTreeMap<String, Vec<String>>,
    /// How often each name is given.
    all: HashMap<String, usize>,
}

impl<'a> Visit<'a> for Kinds {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        *self.all.entry(p.ident.to_string()).or_insert(0) += 1;
        visit::visit_pat_ident(self, p);
    }

    fn visit_pat(&mut self, p: &'a Pat) {
        if let Pat::TupleStruct(p) = p
            && let (Some(kind), 1, Some(Pat::Ident(name))) =
                (p.path.segments.last(), p.elems.len(), p.elems.first())
        {
            let (kind, name) = (snake(&kind.ident.to_string()), name.ident.to_string());
            if name.ends_with(&format!("_{kind}")) {
                self.short.entry(name).or_default().push(kind);
            }
        }
        visit::visit_pat(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
        // What cannot be read could give names, too.
        if m.path.is_ident("matches") {
            let mut names = HashSet::new();
            names_in(m.tokens.clone(), &mut names);
            names.into_iter().for_each(|name| *self.all.entry(name).or_insert(0) += 1);
        }
    }
}

/// Finds what `this` is.
struct Made<'o> {
    /// The type that `Self` is.
    of: &'o str,
    name: Option<String>,
    /// The number of the thing in its list, if it is that.
    id: Option<String>,
    /// How often each name is given.
    times: HashMap<String, usize>,
}

impl<'a> Visit<'a> for Made<'_> {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        *self.times.entry(p.ident.to_string()).or_insert(0) += 1;
    }

    fn visit_stmt(&mut self, s: &'a Stmt) {
        if let Stmt::Local(l) = s
            && matches!(&l.pat, Pat::Ident(p) if p.ident == "this")
            && let Some(init) = &l.init
        {
            self.name = self.name_of(&init.expr);
            if let Expr::Reference(r) = &*init.expr
                && let Expr::Index(i) = &*r.expr
                && let Expr::Path(p) = &*i.index
            {
                self.id = p.path.get_ident().map(ToString::to_string);
            }
        }
        visit::visit_stmt(self, s);
    }
}

impl Made<'_> {
    fn name_of(&self, e: &Expr) -> Option<String> {
        let last = |p: &syn::Path| {
            let name = p.segments.last().map(|s| s.ident.to_string())?;
            let name = snake(if name == "Self" { self.of } else { &name });
            let last = name.rsplit('_').next().unwrap_or_default();
            let short = name.len() > LONG && !is_keyword(last);
            Some(if short { last.to_string() } else { name }).filter(|n| !n.is_empty())
        };
        match e {
            Expr::Struct(s) if s.path.segments.len() == 1 => last(&s.path),
            Expr::MethodCall(m) if m.method == "len" => Some("id".into()),
            Expr::Binary(b) if matches!(b.op, syn::BinOp::Sub(_)) => self.name_of(&b.left),
            Expr::Call(c) if c.args.len() == 1 => {
                let id = matches!(&*c.func, Expr::Path(p) if p.path.segments.len() == 1);
                self.name_of(&c.args[0]).filter(|name| id && name == "id")
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_together_has_no_brackets() {
        let text = "fn f() {\n    (self.a[1].is_some()).then_some((x) + 1);\n    (self.act)((3) as i64);\n    g(!!a.b());\n    (a + b).max((-1));\n    if (A { x: 1 }.x()) {}\n    let n = (*m) as i64 - (*m);\n}\n";
        let new = "fn f() {\n    self.a[1].is_some().then_some(x + 1);\n    (self.act)((3) as i64);\n    g(a.b());\n    (a + b).max((-1));\n    if (A { x: 1 }.x()) {}\n    let n = *m as i64 - *m;\n}\n";
        assert_eq!(unwrapped(text).as_deref(), Some(new));
    }

    #[test]
    fn a_part_is_called_after_its_kind() {
        let text = "fn f(e: &E) {\n    match e {\n        E::Bow(own_bow) if own_bow.x => own_bow.y(),\n        E::Arc(own_arc) | E::Bow(own_arc) => g(own_arc),\n        E::Cat(big_cat) => cat(big_cat),\n    }\n}\n";
        let new = "fn f(e: &E) {\n    match e {\n        E::Bow(bow) if bow.x => bow.y(),\n        E::Arc(own_arc) | E::Bow(own_arc) => g(own_arc),\n        E::Cat(big_cat) => cat(big_cat),\n    }\n}\n";
        assert_eq!(short(text).as_deref(), Some(new));
    }

    #[test]
    fn what_is_made_is_called_after_its_type() {
        let text = "impl OrderBook {\n    fn new() -> Self {\n        let mut this = Self { n: 0 };\n        this.n = 1;\n        println!(\"{this:?}\");\n        this\n    }\n\n    fn add(&mut self) -> usize {\n        self.all.push(1);\n        let this = self.all.len() - 1;\n        self.look(this);\n        this\n    }\n}\n";
        let new = "impl OrderBook {\n    fn new() -> Self {\n        let mut order_book = Self { n: 0 };\n        order_book.n = 1;\n        println!(\"{order_book:?}\");\n        order_book\n    }\n\n    fn add(&mut self) -> usize {\n        self.all.push(1);\n        let id = self.all.len() - 1;\n        self.look(id);\n        id\n    }\n}\n";
        assert_eq!(called(text).as_deref(), Some(new));
        let text = "fn f(ship: ShipId, all: &All) {\n    let this = &all.ships[ship];\n    g(this.cargo, ship);\n}\n";
        let new =
            "fn f(id: ShipId, all: &All) {\n    let ship = &all.ships[id];\n    g(ship.cargo, id);\n}\n";
        assert_eq!(called(text).as_deref(), Some(new));
    }
}
