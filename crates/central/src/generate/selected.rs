//! Tests of one value against several constants are a `match`:
//!
//! ```text
//! if id == X {                             match id {
//!     return self.x;                           X => self.x,
//! }                              becomes       Y | Z => self.other(id),
//! if id == Y || id == Z {                      _ => 0,
//!     return self.other(id);               }
//! }
//! 0
//! ```
//!
//! So is `if id == X { .. } else if id == Y { .. } else { .. }`.

use super::edits::{At, Edits, at};
use super::rounds::{Function, each_function};
use super::syntax::{parsed, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use syn::{BinOp, Block, Expr, Stmt};

/// How many tests make a `match`.
const SEVERAL: usize = 3;

/// How many statements still are an arm of their own at the end.
const SHORT: usize = 4;

/// The program with such choices.
pub fn selected(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    each_function(text, &[(); 4], &mut |f, ()| {
        let locals = Locals::new(f.of, f.sig, f.block);
        let mut look = Look { f, types: &types, locals: &locals, found: None };
        look.block(f.block, true);
        let (part, new) = look.found?;
        let mut edits = Edits::new(f.text);
        edits.put(part, new);
        Some(edits)
    })
}

struct Look<'f, 't, 'l> {
    f: &'f Function<'t>,
    types: &'f Types,
    locals: &'f Locals<'l>,
    found: Option<(At, String)>,
}

/// A test of a value: what it can be, what has to hold too, and what is done then.
struct Case<'a> {
    of: &'a Expr,
    is: Vec<&'a Expr>,
    also: Option<&'a Expr>,
    then: &'a Block,
}

fn case(i: &syn::ExprIf) -> Option<Case<'_>> {
    let mut also = None;
    let mut test = &*i.cond;
    if let Expr::Binary(b) = test
        && matches!(b.op, BinOp::And(_))
    {
        // `id == X && near && far` is `(id == X && near) && far`.
        if matches!(&*b.left, Expr::Binary(l) if matches!(l.op, BinOp::And(_))) {
            return None;
        }
        also = Some(&*b.right);
        test = &b.left;
    }
    let mut is = Vec::new();
    let of = one_of(test, &mut is)?;
    Some(Case { of, is, also, then: &i.then_branch })
}

/// A test that comes to an end if it holds, so that the next one is for the others.
fn each(s: &Stmt) -> Option<Case<'_>> {
    match s {
        Stmt::Expr(Expr::If(i), _) if i.else_branch.is_none() => case(i).filter(|c| ends(c.then)),
        _ => None,
    }
}

/// The value that is compared, and the constants that it is compared with.
fn one_of<'a>(e: &'a Expr, is: &mut Vec<&'a Expr>) -> Option<&'a Expr> {
    match e {
        Expr::Binary(b) if matches!(b.op, BinOp::Or(_)) => {
            let left = one_of(&b.left, is)?;
            let right = one_of(&b.right, is)?;
            same(left, right).then_some(left)
        }
        Expr::Binary(b) if matches!(b.op, BinOp::Eq(_)) => {
            is.push(constant(&b.right).then_some(&*b.right)?);
            stays(&b.left).then_some(&*b.left)
        }
        Expr::Paren(p) => one_of(&p.expr, is),
        _ => None,
    }
}

fn same(a: &Expr, b: &Expr) -> bool {
    use quote::ToTokens;
    a.to_token_stream().to_string() == b.to_token_stream().to_string()
}

/// A name, or a field of what has one.
fn stays(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p.path.get_ident().is_some(),
        Expr::Field(f) => stays(&f.base),
        _ => false,
    }
}

/// `WAITING`, `Side::Left`, `3`, `-1`, `"left"`
fn constant(e: &Expr) -> bool {
    match e {
        Expr::Lit(l) => !matches!(l.lit, syn::Lit::Float(_)),
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_)) && constant(&u.expr),
        Expr::Path(p) => p.path.segments.last().is_some_and(|s| {
            let name = s.ident.to_string();
            name.starts_with(char::is_uppercase) && name != "None" && s.arguments.is_none()
        }),
        _ => false,
    }
}

/// Whether nothing comes after the block, for each way through it.
fn ends(b: &Block) -> bool {
    match b.stmts.last() {
        Some(Stmt::Expr(e, _)) => leaves(e),
        Some(Stmt::Macro(m)) => ["panic", "unreachable", "todo"].iter().any(|n| m.mac.path.is_ident(n)),
        _ => false,
    }
}

fn leaves(e: &Expr) -> bool {
    match e {
        Expr::Return(_) | Expr::Continue(_) | Expr::Break(_) => true,
        Expr::Macro(m) => ["panic", "unreachable", "todo"].iter().any(|n| m.mac.path.is_ident(n)),
        Expr::If(i) => ends(&i.then_branch) && i.else_branch.as_ref().is_some_and(|(_, other)| leaves(other)),
        Expr::Block(b) => ends(&b.block),
        _ => false,
    }
}

impl Look<'_, '_, '_> {
    fn text(&self, part: At) -> &str {
        &self.f.text[part]
    }

    /// What `match` looks at, for a value that is compared with such constants.
    fn subject(&self, of: &Expr, is: &[&Expr]) -> Option<String> {
        let name = self.text(at(of)).to_string();
        let texts =
            is.iter().filter(|e| matches!(e, Expr::Lit(l) if matches!(l.lit, syn::Lit::Str(_)))).count();
        let ty = self.types.of(of, self.locals).and_then(|t| type_name(&t));
        match texts {
            0 => ty.is_none_or(|t| t != "f64" && t != "f32").then_some(name),
            // The type is known without its `&`.
            n if n == is.len() => match ty?.as_str() {
                "str" => Some(name),
                "String" => Some(format!("{name}.as_str()")),
                _ => None,
            },
            _ => None,
        }
    }

    fn head(&self, c: &Case) -> String {
        let is: Vec<&str> = c.is.iter().map(|e| self.text(at(*e))).collect();
        let also = c.also.map(|e| format!(" if {}", self.text(at(e))));
        format!("{}{}", is.join(" | "), also.unwrap_or_default())
    }

    /// What is in the braces of a block.
    fn inside(&self, b: &Block) -> &str {
        let all = at(b);
        self.text(all.start + 1..all.end - 1).trim()
    }

    /// The block's code as an arm: without braces, if it is a value alone.
    fn arm(&self, b: &Block) -> String {
        match &b.stmts[..] {
            [Stmt::Expr(e, None)] => format!("{},", self.text(at(e))),
            [Stmt::Macro(m)] if m.semi_token.is_none() => format!("{},", self.text(at(m))),
            _ => format!("{{\n{}\n}}", self.inside(b)),
        }
    }

    /// The block's code as an arm that gives what the block returns.
    fn given(&self, b: &Block) -> String {
        let Some(Stmt::Expr(Expr::Return(r), _)) = b.stmts.last() else {
            return format!("{{\n{}\n}}", self.inside(b));
        };
        let value = r.expr.as_ref().map(|e| self.text(at(&**e)));
        if b.stmts.len() == 1 {
            return value.map_or("{}".to_string(), |v| format!("{v},"));
        }
        let before = at(&b.stmts[0]).start..at(&b.stmts[b.stmts.len() - 2]).end;
        format!("{{\n{}\n{}\n}}", self.text(before), value.unwrap_or_default())
    }

    /// The first statements of a block that are such a choice. `whole`: the function gives what it gives.
    fn block(&mut self, b: &Block, whole: bool) {
        for n in 0..b.stmts.len() {
            if self.found.is_none() {
                self.found = self.in_a_row(b, n, whole);
            }
        }
        if whole && let Some(Stmt::Expr(e, None)) = b.stmts.last() {
            self.given_back(e);
        }
        if self.found.is_none() {
            visit::visit_block(self, b);
        }
    }

    /// The blocks of an expression whose value the function gives.
    fn given_back(&mut self, e: &Expr) {
        match e {
            Expr::Block(b) if b.label.is_none() => self.block(&b.block, true),
            Expr::If(i) => {
                self.block(&i.then_branch, true);
                i.else_branch.iter().for_each(|(_, other)| self.given_back(other));
            }
            Expr::Match(m) => m.arms.iter().for_each(|a| self.given_back(&a.body)),
            _ => {}
        }
    }

    fn in_a_row(&self, b: &Block, n: usize, whole: bool) -> Option<(At, String)> {
        let first = each(&b.stmts[n])?;
        if n > 0 && each(&b.stmts[n - 1]).is_some_and(|c| same(c.of, first.of)) {
            return None;
        }
        let all: Vec<Case> =
            b.stmts[n..].iter().map_while(each).take_while(|c| same(c.of, first.of)).collect();
        if all.len() < SEVERAL {
            return None;
        }
        let is: Vec<&Expr> = all.iter().flat_map(|c| c.is.iter().copied()).collect();
        let subject = self.subject(first.of, &is)?;
        let rest = &b.stmts[n + all.len()..];
        let start = at(&b.stmts[n]).start;
        let mut out = format!("match {subject} {{\n");
        // The rest of the function is the last arm, if that is not much.
        let value = rest.last().is_none_or(|s| matches!(s, Stmt::Expr(_, None) | Stmt::Macro(_)));
        if whole && !rest.is_empty() && rest.len() <= SHORT && value && !rest.iter().any(is_item) {
            for c in &all {
                out += &format!("{} => {}\n", self.head(c), self.given(c.then));
            }
            let part = at(&rest[0]).start..at(&rest[rest.len() - 1]).end;
            let code = self.text(part.clone());
            match rest {
                [Stmt::Expr(_, None)] => out += &format!("_ => {code},\n}}"),
                _ => out += &format!("_ => {{\n{code}\n}}\n}}"),
            }
            return Some((start..part.end, out));
        }
        for c in &all {
            match &c.then.stmts[..] {
                [Stmt::Expr(e @ (Expr::Return(_) | Expr::Continue(_) | Expr::Break(_)), _)] => {
                    out += &format!("{} => {},\n", self.head(c), self.text(at(e)));
                }
                _ => out += &format!("{} => {{\n{}\n}}\n", self.head(c), self.inside(c.then)),
            }
        }
        let end = at(&b.stmts[n + all.len() - 1]).end;
        Some((start..end, out + "_ => {}\n}"))
    }

    fn one_or_the_other(&self, i: &syn::ExprIf) -> Option<(At, String)> {
        let mut all = vec![case(i)?];
        let mut now = i;
        let last = loop {
            match now.else_branch.as_ref().map(|(_, e)| &**e) {
                Some(Expr::If(next)) => match case(next).filter(|c| same(c.of, all[0].of)) {
                    Some(c) => {
                        all.push(c);
                        now = next;
                    }
                    None => break Some(format!("{{\n{}\n}}", self.text(at(next)))),
                },
                Some(Expr::Block(b)) => break Some(self.arm(&b.block)),
                Some(_) => return None,
                None => break None,
            }
        };
        if all.len() < SEVERAL {
            return None;
        }
        let is: Vec<&Expr> = all.iter().flat_map(|c| c.is.iter().copied()).collect();
        let mut out = format!("match {} {{\n", self.subject(all[0].of, &is)?);
        for c in &all {
            out += &format!("{} => {}\n", self.head(c), self.arm(c.then));
        }
        out += &format!("_ => {}\n}}", last.unwrap_or("{}".to_string()));
        Some((at(i), out))
    }
}

fn is_item(s: &Stmt) -> bool {
    matches!(s, Stmt::Item(_))
}

impl<'a> Visit<'a> for Look<'_, '_, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        self.block(b, false);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if self.found.is_none() {
            self.found = self.one_or_the_other(i);
        }
        if self.found.is_none() {
            visit::visit_expr_if(self, i);
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(body: &str) -> String {
        format!("fn f(&self, id: i32, name: &str, own: String, x: f64) -> i32 {{\n{body}\n}}\n")
    }

    fn becomes(text: &str, new: &str) {
        assert_eq!(selected(&whole(text)), Some(whole(new)));
    }

    #[test]
    fn tests_in_a_row() {
        becomes(
            "let a = 1;\nif id == X {\nreturn self.x;\n}\nif id == Y || id == Z {\nself.log();\nreturn a;\n}\n\
             if id == 3 && self.near {\nreturn 0;\n}\npanic!(\"{id}\")",
            "let a = 1;\nmatch id {\nX => self.x,\nY | Z => {\nself.log();\na\n}\n3 if self.near => 0,\n\
             _ => panic!(\"{id}\"),\n}",
        );
        becomes(
            "for id in 0..3 {\nif id == 1 {\ncontinue;\n}\nif id == 2 {\nreturn 1;\n}\nif id == 5 {\nself.log();\n\
             break;\n}\nself.go(id);\n}\n0",
            "for id in 0..3 {\nmatch id {\n1 => continue,\n2 => return 1,\n5 => {\nself.log();\nbreak;\n}\n_ => {}\n}\n\
             self.go(id);\n}\n0",
        );
    }

    #[test]
    fn tests_at_the_end_of_a_choice() {
        let tests = "if id == 1 {\nself.log();\nreturn 1;\n}\nif id == 2 {\nreturn 2;\n}\nif id == 3 {\nreturn 4;\n}\nself.x";
        let new = "match id {\n1 => {\nself.log();\n1\n}\n2 => 2,\n3 => 4,\n_ => self.x,\n}";
        becomes(
            &format!("match x {{\n0 => {{\n{tests}\n}}\n_ => 0,\n}}"),
            &format!("match x {{\n0 => {{\n{new}\n}}\n_ => 0,\n}}"),
        );
        becomes(
            &format!("if self.near {{\n0\n}} else {{\n{tests}\n}}"),
            &format!("if self.near {{\n0\n}} else {{\n{new}\n}}"),
        );
    }

    #[test]
    fn one_or_the_other() {
        becomes(
            "if name == \"a\" {\n1\n} else if name == \"b\" {\n2\n} else if name == \"c\" {\n3\n} else {\n4\n}",
            "match name {\n\"a\" => 1,\n\"b\" => 2,\n\"c\" => 3,\n_ => 4,\n}",
        );
        becomes(
            "if own == \"a\" {\n1\n} else if own == \"b\" {\n2\n} else if own == \"c\" {\n3\n} else if x > 1.0 {\n4\n} else {\n5\n}",
            "match own.as_str() {\n\"a\" => 1,\n\"b\" => 2,\n\"c\" => 3,\n_ => {\nif x > 1.0 {\n4\n} else {\n5\n}\n}\n}",
        );
    }

    #[test]
    fn what_is_no_such_choice() {
        for body in [
            // What comes first can change it.
            "if id == X {\nself.log();\n}\nif id == Y {\nreturn 1;\n}\nif id == Z {\nreturn 2;\n}\n0",
            "if id == X {\nreturn 1;\n}\nif id == Y {\nreturn 2;\n}\n0",
            "if x == 1.0 {\nreturn 1;\n}\nif x == 2.0 {\nreturn 2;\n}\nif x == 3.0 {\nreturn 2;\n}\n0",
            "if id == self.a {\nreturn 1;\n}\nif id == self.b {\nreturn 2;\n}\nif id == self.c {\nreturn 2;\n}\n0",
        ] {
            assert_eq!(selected(&whole(body)), None, "{body}");
        }
    }
}
