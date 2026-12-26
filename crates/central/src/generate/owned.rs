//! What a function makes for itself is its own: `let mut world = World::default();` for
//! `let world = &mut World::default();`, and it lends that to what it calls.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, is_name, parsed, times};
use crate::visit::{self, Visit};
use hashbrown::HashMap;
use quote::ToTokens;
use syn::{Block, Expr, FnArg, Local, Pat, Stmt, Type};

pub fn owned(text: &str) -> Option<String> {
    let file = parsed(text)?;
    // What the functions take, by their names; nothing where several of a name differ.
    let mut takes: HashMap<String, Option<Vec<Option<bool>>>> = HashMap::new();
    for (.., sig, _) in all_functions(&file) {
        let params = sig.inputs.iter().filter_map(|p| match p {
            FnArg::Receiver(_) => None,
            FnArg::Typed(p) => Some(match &*p.ty {
                Type::Reference(r) => Some(r.mutability.is_some()),
                _ => None,
            }),
        });
        let params: Vec<Option<bool>> = params.collect();
        takes
            .entry(sig.ident.to_string())
            .and_modify(|p| _ = p.take_if(|p| *p != params))
            .or_insert(Some(params.clone()));
    }
    let mut edits = Edits::new(text);
    let mut any = false;
    for (.., block) in all_functions(&file) {
        let mut look = Look { edits: &mut edits, takes: &takes, any: false };
        look.visit_block(block);
        any |= look.any;
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

struct Look<'e, 't, 'k> {
    edits: &'e mut Edits<'t>,
    takes: &'k HashMap<String, Option<Vec<Option<bool>>>>,
    any: bool,
}

/// Whether the expression makes a new object.
fn makes(e: &Expr) -> bool {
    match e {
        Expr::Struct(_) => true,
        Expr::Call(c) => matches!(&*c.func, Expr::Path(p) if p.path.segments.len() == 2
            && p.path.segments[0].ident.to_string().starts_with(char::is_uppercase)),
        _ => false,
    }
}

impl<'a> Visit<'a> for Look<'_, '_, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(Local { pat: Pat::Ident(p), init: Some(init), .. }) = s
                && p.mutability.is_none()
                && let Expr::Reference(r) = &*init.expr
                && r.mutability.is_some()
                && makes(&r.expr)
            {
                let mut uses =
                    Uses { name: p.ident.to_string(), takes: self.takes, lends: Vec::new(), seen: 0 };
                b.stmts[i + 1..].iter().for_each(|s| uses.visit_stmt(s));
                let named: usize =
                    b.stmts[i + 1..].iter().map(|s| times(s.to_token_stream(), &p.ident)).sum();
                if uses.seen != named {
                    continue;
                }
                self.any = true;
                self.edits.put(at(&p.ident), format!("mut {}", p.ident));
                self.edits.put(at(r).start..at(&*r.expr).start, "");
                for (at, mutable) in uses.lends {
                    self.edits.put(at.start..at.start, if mutable { "&mut " } else { "&" });
                }
            }
        }
        visit::visit_block(self, b);
    }
}

/// Where the object is named, as far as each place can do with one that the function has itself.
struct Uses<'k> {
    name: String,
    takes: &'k HashMap<String, Option<Vec<Option<bool>>>>,
    /// The places that it is lent to, and whether that is to change it.
    lends: Vec<(super::edits::At, bool)>,
    seen: usize,
}

impl Uses<'_> {
    fn handed(&mut self, to: &str, args: Vec<&Expr>, all: usize) {
        let Some(Some(takes)) = self.takes.get(to) else { return };
        if takes.len() != all {
            return;
        }
        let named = args.into_iter().zip(takes).filter(|(a, _)| is_name(a, &self.name));
        for (a, takes) in named {
            let Some(mutable) = takes else { continue };
            self.seen += 1;
            self.lends.push((at(a), *mutable));
        }
    }
}

impl<'a> Visit<'a> for Uses<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Field(f) if is_name(&f.base, &self.name) => self.seen += 1,
            Expr::MethodCall(m) => {
                self.seen += usize::from(is_name(&m.receiver, &self.name));
                self.handed(&m.method.to_string(), m.args.iter().collect(), m.args.len());
            }
            Expr::Call(c) => {
                if let Expr::Path(p) = &*c.func
                    && let Some(last) = p.path.segments.last()
                {
                    self.handed(&last.ident.to_string(), c.args.iter().collect(), c.args.len());
                }
            }
            // It would go into the function whole.
            Expr::Closure(c) if c.capture.is_some() => return,
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::owned;

    const WORLD: &str = "struct World { units: Vec<Unit> }
impl World { fn step(&mut self, by: i32) {} }
fn show(units: &[Unit], world: &World) {}
fn fill(world: &mut World) {}
";

    #[test]
    fn a_function_has_what_it_makes() {
        let text = |body: &str| crate::oracle::format(&format!("{WORLD}fn main() {{\n{body}\n}}\n"));
        let before = text(
            "let world = &mut World { units: Vec::new() };
             fill(world);
             world.step(2);
             show(&world.units, world);
             println!(\"{}\", world.units.len());",
        );
        let after = text(
            "let mut world = World { units: Vec::new() };
             fill(&mut world);
             world.step(2);
             show(&world.units, &world);
             println!(\"{}\", world.units.len());",
        );
        assert_eq!(crate::oracle::format(&owned(&before).unwrap()), after);
        assert_eq!(owned(&text("let world = &mut World::default(); let other = world;")), None);
    }
}
