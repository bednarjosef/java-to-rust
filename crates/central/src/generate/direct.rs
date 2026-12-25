//! What a function says in two steps where one does: `check(name)` for `check(name)?; Ok(())` at its
//! end, also where each way through a choice ends with such a call, `name.unwrap_or("null")` for `name.map_or("null", |it| it)`, and `name.map_or("null", F)` for
//! `name.map(F).map_or("null", |it| it)`. A loan that has a name for one use has none.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_name, times};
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
        look.loans(block, block);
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
        } else if let [.., Stmt::Expr(choice, _), Stmt::Expr(last, None)] = &b.stmts[..]
            && is_done(last)
            && let mut cuts = Vec::new()
            && self.gives(choice, ty, &mut cuts) == Some(true)
        {
            for (range, new) in cuts {
                self.edits.put(range, new);
            }
            self.edits.put(at(choice).end..at(last).end, "");
            self.found = true;
            return;
        }
        if let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            self.end_of(e, ty);
        }
    }

    /// `let other = &name;`, where nothing has to do with `name` until `other` is used, once.
    fn loans(&mut self, b: &Block, whole: &Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Local(l) = s
                && let (syn::Pat::Ident(new), Some(init)) = (&l.pat, &l.init)
                && let Expr::Reference(r) = &*init.expr
                && r.mutability.is_none()
                && let Expr::Path(p) = &*r.expr
                && let Some(name) = p.path.get_ident()
                && times(whole.to_token_stream(), &new.ident) == 2
                && let Some(user) =
                    b.stmts[i + 1..].iter().find(|s| times(s.to_token_stream(), &new.ident) > 0)
                && b.stmts[i + 1..]
                    .iter()
                    .take_while(|s| !std::ptr::eq(*s, user))
                    .chain([user])
                    .all(|s| times(s.to_token_stream(), name) == 0)
                && let Stmt::Expr(Expr::MethodCall(m), _) = user
                && let Some(arg) = m.args.iter().find(|a| is_name(a, &new.ident.to_string()))
            {
                self.edits.without(at(s));
                self.edits.put(at(arg), format!("&{name}"));
                self.found = true;
            }
        }
    }

    /// What makes a choice give what its ways end with, instead of `()`, if none of them just ends:
    /// `n => self.read(n),` for `n => self.read(n)?,`. Whether one of them has such a call.
    fn gives(&self, e: &Expr, ty: &Type, cuts: &mut Vec<(At, &'static str)>) -> Option<bool> {
        match e {
            Expr::If(i) => {
                let (_, other) = i.else_branch.as_ref()?;
                Some(self.way(&i.then_branch, ty, cuts)? | self.gives(other, ty, cuts)?)
            }
            Expr::Match(m) => {
                m.arms.iter().try_fold(false, |any, a| Some(self.gives(&a.body, ty, cuts)? | any))
            }
            Expr::Block(b) if b.label.is_none() => self.way(&b.block, ty, cuts),
            Expr::Try(t) if self.types.of(&t.expr, self.locals).is_some_and(|t| shown(&t) == shown(ty)) => {
                cuts.push((at(&*t.expr).end..at(e).end, ""));
                Some(true)
            }
            Expr::Return(r) => {
                let from = at(e).start;
                cuts.push((from..at(r.expr.as_ref()?).start, ""));
                Some(false)
            }
            Expr::Macro(m) => {
                let ends = ["panic", "todo", "unreachable"].iter().any(|n| m.mac.path.is_ident(n));
                ends.then_some(false)
            }
            _ => None,
        }
    }

    fn way(&self, b: &Block, ty: &Type, cuts: &mut Vec<(At, &'static str)>) -> Option<bool> {
        let last = b.stmts.last()?;
        let (end, any) = match last {
            Stmt::Expr(e, _) => (at(e).end, self.gives(e, ty, cuts)?),
            Stmt::Macro(m) => {
                let ends = ["panic", "todo", "unreachable"].iter().any(|n| m.mac.path.is_ident(n));
                (at(&m.mac).end, ends.then_some(false)?)
            }
            _ => return None,
        };
        cuts.push((end..at(last).end, ""));
        Some(any)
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
            } else if lends_text(&m.receiver)
                || self.types.of(&m.receiver, self.locals).is_some_and(|t| holds_text(&t))
            {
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

/// `found.as_deref()`, and `found.and_then(|it| it.as_deref())`
fn lends_text(e: &Expr) -> bool {
    let Expr::MethodCall(m) = e else { return false };
    m.method == "as_deref"
        || m.method == "and_then" && matches!(m.args.first(), Some(Expr::Closure(c)) if lends_text(&c.body))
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
    fn each_way_gives_what_its_call_does() {
        let read = "fn read(n: i32) -> Result<(), String> {\nOk(())\n}\n\n";
        let text = format!(
            "{read}fn all(n: i32) -> Result<(), String> {{\nmatch n {{\n1 => {{\nread(1)?;\n}}\n2 => read(2)?,\n_ => {{\nreturn Err(String::new());\n}}\n}}\nOk(())\n}}\n"
        );
        let new = format!(
            "{read}fn all(n: i32) -> Result<(), String> {{\nmatch n {{\n1 => {{\nread(1)\n}}\n2 => read(2),\n_ => {{\nErr(String::new())\n}}\n}}\n}}\n"
        );
        assert_eq!(direct(&text).as_deref(), Some(&*new));
        // One that just ends has to say that it is done.
        assert_eq!(direct(&text.replace("read(2)?", "drop(n)")), None);
    }
}
