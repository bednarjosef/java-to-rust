//! What a function says in two steps where one does: `check(name)` for `check(name)?; Ok(())` at its
//! end, `name.unwrap_or("null")` for `name.map_or("null", |it| it)`, and `name.map_or("null", F)` for
//! `name.map(F).map_or("null", |it| it)`.

use super::edits::{Edits, at};
use super::syntax::{all_functions, arguments, is_name};
use super::typed::{Locals, Types};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, ReturnType, Stmt, Type};

pub fn direct(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let mut look = Look { types: &types, locals: &locals, text, edits: &mut edits, found: false };
        if let ReturnType::Type(_, ty) = &sig.output {
            look.end(block, ty);
        }
        look.visit_block(block);
        found |= look.found;
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

struct Look<'a, 't> {
    types: &'a Types,
    locals: &'a Locals<'a>,
    text: &'t str,
    edits: &'a mut Edits<'t>,
    found: bool,
}

impl Look<'_, '_> {
    /// The end of what gives a `ty`.
    fn end(&mut self, b: &Block, ty: &Type) {
        if let [.., Stmt::Expr(Expr::Try(t), Some(_)), Stmt::Expr(last, None)] = &b.stmts[..]
            && is_done(last)
            && self.types.of(&t.expr, self.locals).is_some_and(|t| shown(&t) == shown(ty))
        {
            let from = at(&*t.expr).end;
            self.edits.put(from..at(last).end, "");
            self.found = true;
        }
        if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            self.end_of(e, ty);
        }
    }

    fn end_of(&mut self, e: &Expr, ty: &Type) {
        match e {
            Expr::If(i) => {
                self.end(&i.then_branch, ty);
                if let Some((_, other)) = &i.else_branch {
                    self.end_of(other, ty);
                }
            }
            Expr::Block(b) if b.label.is_none() => self.end(&b.block, ty),
            Expr::Match(m) => m.arms.iter().for_each(|a| self.end_of(&a.body, ty)),
            _ => {}
        }
    }
}

fn shown(ty: &Type) -> String {
    ty.to_token_stream().to_string()
}

/// `Ok(())`
fn is_done(e: &Expr) -> bool {
    matches!(e, Expr::Call(c) if is_name(&c.func, "Ok")
        && matches!(c.args.first(), Some(Expr::Tuple(t)) if t.elems.is_empty()))
}

/// `|it| it`
fn is_itself(e: &Expr) -> bool {
    matches!(e, Expr::Closure(c) if matches!(c.inputs.first(), Some(syn::Pat::Ident(p))
        if is_name(&c.body, &p.ident.to_string())))
}

impl<'a> Visit<'a> for Look<'_, '_> {
    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, m);
        if m.method == "map_or"
            && m.args.len() == 2
            && is_itself(&m.args[1])
            && matches!(&m.args[0], Expr::Lit(l) if matches!(l.lit, syn::Lit::Str(_)))
        {
            let other = &self.text[at(&m.args[0])];
            if let Expr::MethodCall(first) = &*m.receiver
                && first.method == "map"
                && let Some(Expr::Path(_)) = first.args.first()
            {
                let step = &self.text[at(&first.args[0])];
                self.edits.put(at(&first.method).start..at(m).end, format!("map_or({other}, {step})"));
                self.found = true;
            } else if self.types.of(&m.receiver, self.locals).is_some_and(|t| holds_text(&t)) {
                self.edits.put(at(&m.method).start..at(m).end, format!("unwrap_or({other})"));
                self.found = true;
            }
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for e in arguments(m).into_iter().flatten() {
            self.visit_expr(e);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// `Option<&str>`
fn holds_text(ty: &Type) -> bool {
    let Type::Path(p) = ty else { return false };
    let Some(last) = p.path.segments.last().filter(|s| s.ident == "Option") else { return false };
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else { return false };
    matches!(args.args.first(), Some(syn::GenericArgument::Type(Type::Reference(r)))
        if matches!(&*r.elem, Type::Path(p) if p.path.is_ident("str")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_last_call_gives_is_given() {
        let check = "fn check(n: i32) -> Result<(), String> {\nif n > 3 {\nErr(String::new())\n} else {\nOk(())\n}\n}\n\n";
        let text =
            format!("{check}fn all(n: i32) -> Result<(), String> {{\ncheck(1)?;\ncheck(n)?;\nOk(())\n}}\n");
        let new = format!("{check}fn all(n: i32) -> Result<(), String> {{\ncheck(1)?;\ncheck(n)\n}}\n");
        assert_eq!(direct(&text).as_deref(), Some(&*new));
        // Another failure becomes this one on the way.
        let other =
            text.replace("fn all(n: i32) -> Result<(), String>", "fn all(n: i32) -> Result<(), Error>");
        assert_eq!(direct(&other), None);
    }

    #[test]
    fn a_text_that_can_be_missing_has_another() {
        let head = "fn show(name: Option<&str>, kept: Option<&String>) {\n";
        let text = format!(
            "{head}println!(\"{{}} {{}}\", name.map_or(\"null\", |it| it), kept.map_or(\"null\", |it| it));\n}}\n"
        );
        let new = text.replacen("map_or(\"null\", |it| it)", "unwrap_or(\"null\")", 1);
        assert_eq!(direct(&text).as_deref(), Some(&*new));
    }
}
