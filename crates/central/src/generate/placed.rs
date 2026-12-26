//! What an object is given stands where the object is made: `Unit { name, rows: Vec::new(), limit: data.limit }`,
//! and not under the same name a few lines above, where nothing but the object asks for it.

use super::edits::{At, Edits, at};
use super::spared::is_constant;
use super::steady::each_function;
use super::syntax::{arguments, bare, is_name, parsed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// The program with such values in their places.
pub fn placed(text: &str) -> Option<String> {
    let file = parsed(text)?;
    each_function(text, &file, &HashSet::new(), |_, text| {
        let f: syn::ImplItemFn = syn::parse_str(text).ok()?;
        let mut names = Names::default();
        for p in &f.sig.inputs {
            match p {
                syn::FnArg::Receiver(r) => {
                    let fixed = if r.reference.is_some() { r.mutability.is_none() } else { false };
                    names.add("self".to_string(), fixed);
                }
                syn::FnArg::Typed(t) => match &*t.pat {
                    Pat::Ident(p) => {
                        let lent = matches!(&*t.ty, syn::Type::Reference(r) if r.mutability.is_some());
                        names.add(p.ident.to_string(), p.mutability.is_none() && !lent);
                    }
                    p => names.visit_pat(p),
                },
            }
        }
        names.visit_block(&f.block);
        let mut blocks = Blocks { names: &names, whole: &f.block, edits: Edits::new(text), found: false };
        blocks.visit_block(&f.block);
        blocks.found.then(|| blocks.edits.rendered(&(0..text.len())))
    })
}

/// The names of a function: how often each is given, and whether what has it can change.
#[derive(Default)]
struct Names {
    all: HashMap<String, (usize, bool)>,
}

impl Names {
    fn add(&mut self, name: String, fixed: bool) {
        let known = self.all.entry(name).or_insert((0, true));
        *known = (known.0 + 1, known.1 && fixed);
    }

    /// Whether the value is the same wherever it is asked for: a constant, something that is empty, or a
    /// part of what nothing changes.
    fn fixed(&self, e: &Expr) -> bool {
        match e {
            Expr::Lit(_) => true,
            Expr::Path(_) => is_name(e, "None") || is_constant(e),
            Expr::Field(_) => {
                let mut root = e;
                while let Expr::Field(f) = root {
                    root = &f.base;
                }
                let Expr::Path(p) = root else { return false };
                let name = p.path.get_ident().map(ToString::to_string);
                name.and_then(|n| self.all.get(&n)).is_some_and(|known| *known == (1, true))
            }
            Expr::Call(c) if c.args.len() == 1 => is_name(&c.func, "Some") && self.fixed(&c.args[0]),
            Expr::Macro(m) if m.mac.path.is_ident("vec") => {
                let same = |input: syn::parse::ParseStream| {
                    let (value, _, many): (Expr, syn::Token![;], Expr) =
                        (input.parse()?, input.parse()?, input.parse()?);
                    Ok((value, many))
                };
                m.mac.tokens.is_empty()
                    || m.mac.parse_body_with(same).is_ok_and(|(v, n)| self.fixed(&v) && self.fixed(&n))
            }
            e => super::fields::empty(e),
        }
    }
}

impl<'a> Visit<'a> for Names {
    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.add(p.ident.to_string(), p.mutability.is_none() && p.by_ref.is_none());
        visit::visit_pat_ident(self, p);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        // What can be changed through the name is no fixed thing.
        if let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init)
            && !matches!(&*init.expr, Expr::Lit(_) | Expr::Struct(_) | Expr::Macro(_))
        {
            let changes = init.expr.to_token_stream().to_string().contains("mut");
            self.add(p.ident.to_string(), p.mutability.is_none() && !changes);
            self.visit_expr(&init.expr);
            return;
        }
        visit::visit_local(self, l);
    }
}

struct Blocks<'n, 'a, 't> {
    names: &'n Names,
    whole: &'a syn::Block,
    edits: Edits<'t>,
    found: bool,
}

impl<'a> Visit<'a> for Blocks<'_, 'a, '_> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            let Stmt::Local(l) = s else { continue };
            let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { continue };
            let name = p.ident.to_string();
            let once = self.names.all.get(&name).is_some_and(|known| *known == (1, true));
            if !once || init.diverge.is_some() || !self.names.fixed(&init.expr) {
                continue;
            }
            let mut asked = Asked { name: &name, times: 0 };
            asked.visit_block(self.whole);
            if asked.times != 1 {
                continue;
            }
            let mut place = Place { name: &name, found: None };
            b.stmts[i + 1..].iter().for_each(|s| place.visit_stmt(s));
            if let Some(field) = place.found {
                let value = self.edits.text(&at(&*init.expr)).to_string();
                self.edits.instead(field, format!("{name}: {value}"));
                self.edits.without(at(s));
                self.found = true;
            }
        }
        visit::visit_block(self, b);
    }
}

/// How often something asks for what has the name.
struct Asked<'n> {
    name: &'n str,
    times: usize,
}

impl<'a> Visit<'a> for Asked<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        self.times += usize::from(is_name(e, self.name));
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.times += 2,
        }
    }
}

/// Where an object is given what has the name, as its field of that name.
struct Place<'n> {
    name: &'n str,
    found: Option<At>,
}

impl<'a> Visit<'a> for Place<'_> {
    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        let same = matches!(&f.member, syn::Member::Named(n) if n == self.name);
        if same && is_name(bare(&f.expr), self.name) {
            self.found = Some(at(f));
        }
        visit::visit_field_value(self, f);
    }

    // There it can be asked for again and again, or later.
    fn visit_expr_closure(&mut self, _: &'a syn::ExprClosure) {}
    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.visit_expr(&l.expr);
    }
    fn visit_expr_while(&mut self, _: &'a syn::ExprWhile) {}
    fn visit_expr_loop(&mut self, _: &'a syn::ExprLoop) {}
}

#[cfg(test)]
mod tests {
    use super::placed;

    #[test]
    fn a_value_stands_where_the_object_is_made() {
        let text = "impl World {\nfn add(&mut self, data: Rc<Data>, name: String) -> usize {\n\
                    let rows = Vec::new();\nlet limit = data.limit;\nlet tick = self.tick;\nlet level = 3;\n\
                    let slots = vec![None; SLOTS];\nlet id = self.next();\nlet spare = data.spare;\n\
                    self.units.push(Unit { name, rows, limit, tick, by: level, slots, spare, base: Base { rows: 0 } });\nid + spare\n}\n}\n";
        let new = placed(text).expect("some are fixed");
        let has = |what: &str| assert!(new.contains(what), "{new}");
        has(
            "Unit { name, rows: Vec::new(), limit: data.limit, tick, by: level, slots: vec![None; SLOTS], spare, base: Base { rows: 0 } }",
        );
        has("let tick = self.tick;\n");
        assert!(
            !new.contains("let rows") && !new.contains("let limit") && !new.contains("let slots"),
            "{new}"
        );
        assert_eq!(placed(&new), None);
    }

    #[test]
    fn what_can_change_stays() {
        let text = "fn add(data: &mut Data) -> Unit {\nlet limit = data.limit;\ndata.limit += 1;\nUnit { limit }\n}\n";
        assert_eq!(placed(text), None);
        let text = "fn add(n: usize) -> Vec<Unit> {\nlet mut data = first();\nlet limit = data.limit;\n\
                    data.step();\nlet row = Vec::new();\n(0..n).map(|_| Unit { limit, row }).collect()\n}\n";
        assert_eq!(placed(text), None);
    }
}
