//! Where the parts of a parsed program begin and end in its text.
//!
//! `syn` knows that of any node, but writes the node out once more to find its first and its last
//! word. For what is large, or asked for often, this looks at those two alone.

use super::edits::At;
use proc_macro2::Span;
use std::any::Any;
use syn::spanned::Spanned;
use syn::{Expr, Item, Stmt};

/// The place of a node in the text.
pub fn at(node: &(impl Spanned + Any)) -> At {
    quick(node).unwrap_or_else(|| node.span().byte_range())
}

fn quick(node: &dyn Any) -> Option<At> {
    let (first, last) = if let Some(e) = node.downcast_ref::<Expr>() {
        (first(e)?, last(e)?)
    } else if let Some(e) = node.downcast_ref::<Box<Expr>>() {
        (first(e)?, last(e)?)
    } else if let Some(b) = node.downcast_ref::<syn::Block>() {
        block(b)
    } else if let Some(s) = node.downcast_ref::<Stmt>() {
        statement(s)?
    } else if let Some(f) = node.downcast_ref::<syn::ItemFn>() {
        (begins(&f.attrs, &f.vis, || f.sig.span())?, block(&f.block).1)
    } else if let Some(f) = node.downcast_ref::<syn::ImplItemFn>() {
        (begins(&f.attrs, &f.vis, || f.sig.span())?, block(&f.block).1)
    } else {
        item(node.downcast_ref::<Item>()?)?
    };
    Some(first.byte_range().start..last.byte_range().end)
}

fn item(i: &Item) -> Option<(Span, Span)> {
    match i {
        Item::Fn(f) => Some((begins(&f.attrs, &f.vis, || f.sig.span())?, block(&f.block).1)),
        Item::Impl(i) if i.attrs.is_empty() && i.defaultness.is_none() && i.unsafety.is_none() => {
            Some((i.impl_token.span, i.brace_token.span.close()))
        }
        _ => None,
    }
}

/// The first word of something with attributes and a visibility before it.
fn begins(attrs: &[syn::Attribute], vis: &syn::Visibility, rest: impl FnOnce() -> Span) -> Option<Span> {
    Some(match (attrs.first(), vis) {
        (Some(a), _) => a.pound_token.spans[0],
        (None, syn::Visibility::Inherited) => rest(),
        (None, vis) => vis.span(),
    })
}

fn block(b: &syn::Block) -> (Span, Span) {
    (b.brace_token.span.open(), b.brace_token.span.close())
}

fn statement(s: &Stmt) -> Option<(Span, Span)> {
    Some(match s {
        Stmt::Local(l) if l.attrs.is_empty() => (l.let_token.span, l.semi_token.spans[0]),
        Stmt::Expr(e, None) => (first(e)?, last(e)?),
        Stmt::Expr(e, Some(semi)) => (first(e)?, semi.spans[0]),
        Stmt::Macro(m) if m.attrs.is_empty() => {
            let last = m.semi_token.map_or(m.mac.delimiter.span().close(), |semi| semi.spans[0]);
            (path(&m.mac.path)?, last)
        }
        _ => return None,
    })
}

/// The first word of an expression, if it is one that this knows.
fn first(e: &Expr) -> Option<Span> {
    let label = |l: &Option<syn::Label>| l.as_ref().map(|l| l.name.apostrophe);
    if !attributes(e)?.is_empty() {
        return None;
    }
    Some(match e {
        Expr::Array(e) => e.bracket_token.span.open(),
        Expr::Assign(e) => first(&e.left)?,
        Expr::Binary(e) => first(&e.left)?,
        Expr::Block(e) => label(&e.label).unwrap_or(block(&e.block).0),
        Expr::Break(e) => e.break_token.span,
        Expr::Call(e) => first(&e.func)?,
        Expr::Cast(e) => first(&e.expr)?,
        Expr::Continue(e) => e.continue_token.span,
        Expr::Field(e) => first(&e.base)?,
        Expr::ForLoop(e) => label(&e.label).unwrap_or(e.for_token.span),
        Expr::If(e) => e.if_token.span,
        Expr::Index(e) => first(&e.expr)?,
        Expr::Let(e) => e.let_token.span,
        Expr::Lit(e) => e.lit.span(),
        Expr::Loop(e) => label(&e.label).unwrap_or(e.loop_token.span),
        Expr::Match(e) => e.match_token.span,
        Expr::MethodCall(e) => first(&e.receiver)?,
        Expr::Paren(e) => e.paren_token.span.open(),
        Expr::Path(e) if e.qself.is_none() => path(&e.path)?,
        Expr::Struct(e) if e.qself.is_none() => path(&e.path)?,
        Expr::Macro(e) => path(&e.mac.path)?,
        Expr::Range(e) => match &e.start {
            Some(start) => first(start)?,
            None => limits(&e.limits).0,
        },
        Expr::Reference(e) => e.and_token.spans[0],
        Expr::Repeat(e) => e.bracket_token.span.open(),
        Expr::Return(e) => e.return_token.span,
        Expr::Try(e) => first(&e.expr)?,
        Expr::Tuple(e) => e.paren_token.span.open(),
        Expr::Unary(e) => match &e.op {
            syn::UnOp::Deref(t) => t.spans[0],
            syn::UnOp::Not(t) => t.spans[0],
            syn::UnOp::Neg(t) => t.spans[0],
            _ => return None,
        },
        Expr::While(e) => label(&e.label).unwrap_or(e.while_token.span),
        _ => return None,
    })
}

/// The last word of an expression, if it is one that this knows.
fn last(e: &Expr) -> Option<Span> {
    let or = |e: &Option<Box<Expr>>, other: Span| e.as_ref().map_or(Some(other), |e| last(e));
    Some(match e {
        Expr::Array(e) => e.bracket_token.span.close(),
        Expr::Assign(e) => last(&e.right)?,
        Expr::Await(e) => e.await_token.span,
        Expr::Binary(e) => last(&e.right)?,
        Expr::Block(e) => block(&e.block).1,
        Expr::Break(e) => or(&e.expr, e.label.as_ref().map_or(e.break_token.span, |l| l.ident.span()))?,
        Expr::Call(e) => e.paren_token.span.close(),
        Expr::Closure(e) => last(&e.body)?,
        Expr::Continue(e) => e.label.as_ref().map_or(e.continue_token.span, |l| l.ident.span()),
        Expr::Field(e) => match &e.member {
            syn::Member::Named(name) => name.span(),
            syn::Member::Unnamed(index) => index.span,
        },
        Expr::ForLoop(e) => block(&e.body).1,
        Expr::If(e) => match &e.else_branch {
            Some((_, other)) => last(other)?,
            None => block(&e.then_branch).1,
        },
        Expr::Index(e) => e.bracket_token.span.close(),
        Expr::Let(e) => last(&e.expr)?,
        Expr::Lit(e) => e.lit.span(),
        Expr::Loop(e) => block(&e.body).1,
        Expr::Match(e) => e.brace_token.span.close(),
        Expr::MethodCall(e) => e.paren_token.span.close(),
        Expr::Paren(e) => e.paren_token.span.close(),
        Expr::Path(e) => {
            let end = e.path.segments.last()?;
            match end.arguments.is_empty() {
                true => end.ident.span(),
                false => return None,
            }
        }
        Expr::Struct(e) => e.brace_token.span.close(),
        Expr::Macro(e) => e.mac.delimiter.span().close(),
        Expr::Range(e) => or(&e.end, limits(&e.limits).1)?,
        Expr::Reference(e) => last(&e.expr)?,
        Expr::Repeat(e) => e.bracket_token.span.close(),
        Expr::Return(e) => or(&e.expr, e.return_token.span)?,
        Expr::Try(e) => e.question_token.spans[0],
        Expr::Tuple(e) => e.paren_token.span.close(),
        Expr::Unary(e) => last(&e.expr)?,
        Expr::While(e) => block(&e.body).1,
        _ => return None,
    })
}

fn limits(l: &syn::RangeLimits) -> (Span, Span) {
    match l {
        syn::RangeLimits::HalfOpen(t) => (t.spans[0], t.spans[1]),
        syn::RangeLimits::Closed(t) => (t.spans[0], t.spans[2]),
    }
}

fn path(p: &syn::Path) -> Option<Span> {
    match p.leading_colon {
        Some(colon) => Some(colon.spans[0]),
        None => p.segments.first().map(|s| s.ident.span()),
    }
}

fn attributes(e: &Expr) -> Option<&[syn::Attribute]> {
    macro_rules! of {
        ($($kind:ident)*) => {
            match e {
                $(Expr::$kind(e) => Some(&e.attrs),)*
                _ => None,
            }
        };
    }
    of!(Array Assign Await Binary Block Break Call Cast Closure Continue Field ForLoop If Index Let Lit Loop
        Macro Match MethodCall Paren Path Range Reference Repeat Return Struct Try Tuple Unary While)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visit::{self, Visit};

    struct Same(usize);

    impl Same {
        fn check(&mut self, node: &(impl Spanned + Any)) {
            assert_eq!(at(node), node.span().byte_range());
            self.0 += usize::from(quick(node).is_some());
        }
    }

    impl<'a> Visit<'a> for Same {
        fn visit_expr(&mut self, e: &'a Expr) {
            self.check(e);
            visit::visit_expr(self, e);
        }

        fn visit_stmt(&mut self, s: &'a Stmt) {
            self.check(s);
            visit::visit_stmt(self, s);
        }

        fn visit_block(&mut self, b: &'a syn::Block) {
            self.check(b);
            visit::visit_block(self, b);
        }

        fn visit_item(&mut self, i: &'a Item) {
            self.check(i);
            visit::visit_item(self, i);
        }

        fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
            self.check(f);
            visit::visit_impl_item_fn(self, f);
        }
    }

    #[test]
    fn both_ways_find_the_same_places() {
        let of_this = include_str!("ends.rs");
        let forms = "
            #[inline] pub fn f<T>(x: &mut Vec<T>) -> i32 { 1 }
            struct S;
            impl S {
                /// It does something.
                pub(crate) fn g(&self) -> u8 { self.0[1].h::<u8>(..=3, -2, !x, *y)? }
                const fn h() {}
            }
            fn main() {
                #[allow(unused)] let (a, b): (i32, _) = (1, [2; 3]);
                'outer: for i in 0..n { if i > 2 { break 'outer; } else if x { continue 'outer } else { return } }
                'l: loop { break 'l 3 };
                while let Some(ref é) = \"ü\".next() && z { é += b'x' as i32; }
                let Some(x) = y else { return Err(()) };
                unsafe { f() };
                async move { g().await };
                ::std::mem::swap(&mut a, &b); <S as T>::f(); a.0.1; S { a, b: 1, ..c }; vec![1, 2][0]; print!(\"\");
                match x { 1 | 2 if y => {} _ => (|a: i32| -> i32 { a })(3), }
                let g = move |x| x + 1; ..; a..; ..b; a..=b; #[cfg(x)] f(); &raw const a; f::<i32>;
                x = y = const { 3 }
            }";
        for text in [of_this, forms] {
            let mut same = Same(0);
            same.visit_file(&syn::parse_file(text).expect("it is Rust"));
            assert!(same.0 > 100, "{}", same.0);
        }
    }

    #[test]
    #[ignore]
    fn in_a_large_program() {
        let text = std::fs::read_to_string(std::env::var("STEPS_OF").unwrap()).unwrap();
        Same(0).visit_file(&syn::parse_file(&text).unwrap());
    }
}
