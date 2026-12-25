//! What a function says in two steps where one does: `check(name)` for `check(name)?; Ok(())` at its
//! end, `name.unwrap_or("null")` for `name.map_or("null", |it| it)`, and `route.push(speed)` for
//! `let item = speed; route.push(item)`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, is_name, times};
use super::typed::{Locals, Types};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Pat, ReturnType, Stmt, Type};

pub fn direct(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let types = Types::new(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, _, sig, block) in all_functions(&file) {
        let locals = Locals::new(&of, sig, block);
        let gives = match &sig.output {
            ReturnType::Type(_, ty) => Some(&**ty),
            ReturnType::Default => None,
        };
        let mut look = Look { types: &types, locals: &locals, gives, text, edits: &mut edits, found: false };
        if let Some(ty) = gives {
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
    /// What a `return` gives.
    gives: Option<&'a Type>,
    text: &'t str,
    edits: &'a mut Edits<'t>,
    found: bool,
}

impl Look<'_, '_> {
    /// The end of what gives a `ty`.
    fn end(&mut self, b: &Block, ty: &Type) {
        if let [.., Stmt::Expr(Expr::Try(t), Some(_)), Stmt::Expr(last, None)] = &b.stmts[..]
            && is_done(last)
            && self.is_as(&t.expr, ty)
        {
            let from = at(&*t.expr).end;
            self.edits.put(from..at(last).end, "");
            self.found = true;
        }
        if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            self.end_of(e, ty);
        }
    }

    fn is_as(&self, e: &Expr, ty: &Type) -> bool {
        self.types.of(e, self.locals).is_some_and(|t| shown(&t) == shown(ty))
    }

    /// `return check(name);` for `check(name)?; return Ok(());`
    fn leaves(&mut self, one: &Stmt, next: &Stmt) {
        if let (Stmt::Expr(Expr::Try(t), Some(_)), Stmt::Expr(Expr::Return(r), _)) = (one, next)
            && r.expr.as_ref().is_some_and(|e| is_done(e))
            && self.gives.is_some_and(|ty| self.is_as(&t.expr, ty))
        {
            let from = at(one).start;
            self.edits.put(from..from, "return ");
            self.edits.put(at(&*t.expr).end..at(r).end, "");
            self.found = true;
        }
    }

    /// `route.push(speed)` for `let item = speed; route.push(item)`.
    fn passed(&mut self, one: &Stmt, next: &Stmt, rest: &[Stmt]) {
        let Stmt::Local(l) = one else { return };
        let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return };
        let name = p.ident.to_string();
        let plain = matches!(&*init.expr, Expr::Path(p) if p.path.get_ident().is_some());
        if p.mutability.is_some()
            || p.by_ref.is_some()
            || init.diverge.is_some()
            || !(plain || is_simple(&init.expr) && name == "item")
            || rest
                .iter()
                .take_while(|s| !gives(s, &p.ident))
                .any(|s| times(s.to_token_stream(), &p.ident) > 0)
            || times(next.to_token_stream(), &p.ident) != 1
        {
            return;
        }
        let mut given = Given { name: &name, found: None };
        given.visit_stmt(next);
        if let Some(place) = given.found {
            self.edits.put(at(one).start..at(next).start, "");
            self.edits.put(place, &self.text[at(&*init.expr)]);
            self.found = true;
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

/// `let item = 1;` for `item`.
fn gives(s: &Stmt, name: &syn::Ident) -> bool {
    matches!(s, Stmt::Local(l) if matches!(&l.pat, Pat::Ident(p) if p.ident == *name)
        && l.init.as_ref().is_some_and(|i| times(i.expr.to_token_stream(), name) == 0))
}

/// Names, numbers, and what is worked out from them.
fn is_simple(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p.path.get_ident().is_some(),
        Expr::Lit(_) => true,
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_) | syn::UnOp::Not(_)) && is_simple(&u.expr),
        Expr::Binary(b) => !is_assignment(&b.op) && is_simple(&b.left) && is_simple(&b.right),
        _ => false,
    }
}

/// Finds where a function is given what has the name, in what runs once and at once.
struct Given<'a> {
    name: &'a str,
    found: Option<At>,
}

impl Given<'_> {
    fn arguments<'e>(&mut self, all: impl IntoIterator<Item = &'e Expr>) {
        for e in all {
            if is_name(e, self.name) {
                self.found = Some(at(e));
            } else {
                self.visit_expr(e);
            }
        }
    }
}

impl<'e> Visit<'e> for Given<'_> {
    fn visit_expr(&mut self, e: &'e Expr) {
        match e {
            Expr::Closure(_) | Expr::While(_) | Expr::Loop(_) | Expr::ForLoop(_) => {}
            Expr::Call(c) => {
                self.visit_expr(&c.func);
                self.arguments(&c.args);
            }
            Expr::MethodCall(m) => {
                self.visit_expr(&m.receiver);
                self.arguments(&m.args);
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_item(&mut self, _: &'e syn::Item) {}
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
    fn visit_block(&mut self, b: &'a Block) {
        for (i, pair) in b.stmts.windows(2).enumerate() {
            self.leaves(&pair[0], &pair[1]);
            self.passed(&pair[0], &pair[1], &b.stmts[i + 2..]);
        }
        visit::visit_block(self, b);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        let gives = self.gives.take();
        visit::visit_expr_closure(self, c);
        self.gives = gives;
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, m);
        if m.method == "map_or"
            && m.args.len() == 2
            && is_itself(&m.args[1])
            && matches!(&m.args[0], Expr::Lit(l) if matches!(l.lit, syn::Lit::Str(_)))
            && self.types.of(&m.receiver, self.locals).is_some_and(|t| holds_text(&t))
        {
            let other = &self.text[at(&m.args[0])];
            self.edits.put(at(&m.method).start..at(m).end, format!("unwrap_or({other})"));
            self.found = true;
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

    #[test]
    fn what_a_call_gives_is_returned() {
        let head = "fn check(n: i32) -> Result<(), String> {\nErr(String::new())\n}\n\n";
        let text = format!(
            "{head}fn all(n: i32) -> Result<(), String> {{\nif n > 3 {{\ncheck(n)?;\nreturn Ok(());\n}}\nOk(())\n}}\n"
        );
        let new = text.replace("check(n)?;\nreturn Ok(());", "return check(n);");
        assert_eq!(direct(&text).as_deref(), Some(&*new));
    }

    #[test]
    fn what_is_given_once_needs_no_name() {
        let text = |body: &str| format!("fn add(v: &mut Vec<i32>, speed: i32, n: i32) {{\n{body}\n}}\n");
        let new = |body: &str| direct(&text(body));
        assert_eq!(new("let item = speed;\nv.push(item);"), Some(text("v.push(speed);")));
        assert_eq!(new("let item = -speed;\nv.push(item);"), Some(text("v.push(-speed);")));
        let twice = "let item = speed;\nv.push(item);\nlet item = n;\nv.push(item);";
        assert_eq!(new(twice), Some(text("v.push(speed);\nv.push(n);")));
        // A name that says something, one that is needed again, and one that is needed later.
        assert_eq!(new("let change = -speed;\nv.push(change);"), None);
        assert_eq!(new("let item = speed;\nv.push(item);\nv.push(item);"), None);
        assert_eq!(new("let item = speed;\nfor _ in 0..n {\nv.push(item);\n}"), None);
    }
}
