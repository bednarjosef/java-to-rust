//! Numbers that are changed in the middle of an expression, `{ let before = n; n += 1; before }`,
//! are changed by a statement of their own: behind the one that reads the number where nothing
//! else in it does, and before it otherwise.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, is_name, names_in};
use quote::ToTokens;
use std::collections::HashSet;
use syn::visit::{self, Visit};
use syn::{Expr, Stmt};

/// The program with those statements, if there are some.
pub fn unfolded(text: &str) -> Option<String> {
    let mut text = text.to_string();
    let mut changed = false;
    // A statement can hold several of them; they come out one after the other.
    for _ in 0..32 {
        let Some(next) = once(&text) else { break };
        (text, changed) = (next, true);
    }
    changed.then_some(text)
}

fn once(text: &str) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut edits = Edits::new(text);
    let mut any = false;
    for (_, _, sig, block) in all_functions(&file) {
        let mut lists = Lists(Vec::new());
        lists.visit_block(block);
        let mut words: Option<HashSet<String>> = None;
        for list in lists.0 {
            for (i, s) in list.iter().enumerate() {
                let words = &mut words;
                let free = move |name: &str| {
                    let words = words.get_or_insert_with(|| {
                        let mut words = HashSet::new();
                        names_in(sig.to_token_stream(), &mut words);
                        names_in(block.to_token_stream(), &mut words);
                        words
                    });
                    let all = std::iter::once(name.to_string())
                        .chain(std::iter::once("before".to_string()))
                        .chain((2..).map(|n| format!("{name}{n}")));
                    let found = all.into_iter().find(|n| !words.contains(n)).expect("there are more");
                    words.insert(found.clone());
                    found
                };
                any |= taken_out(text, s, i + 1 == list.len(), free, &mut edits);
            }
        }
    }
    any.then(|| edits.rendered(&(0..text.len())))
}

/// The lists of statements in a function.
struct Lists<'a>(Vec<&'a [Stmt]>);

impl<'a> Visit<'a> for Lists<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.0.push(&b.stmts);
        visit::visit_block(self, b);
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

/// A block that changes a number and gives it: as it was before, or as it is then.
struct Change<'a> {
    /// The block, with the brackets around it.
    whole: At,
    place: &'a Expr,
    act: &'a Expr,
    before: bool,
}

fn change(e: &Expr) -> Option<Change<'_>> {
    let mut inner = e;
    while let Expr::Paren(p) = inner {
        inner = &p.expr;
    }
    let Expr::Block(b) = inner else { return None };
    if b.label.is_some() || !b.attrs.is_empty() {
        return None;
    }
    let (name, act, last) = match &b.block.stmts[..] {
        [Stmt::Local(l), Stmt::Expr(act, Some(_)), Stmt::Expr(last, None)] => (Some(l), act, last),
        [Stmt::Expr(act, Some(_)), Stmt::Expr(last, None)] => (None, act, last),
        _ => return None,
    };
    let (place, value) = match act {
        Expr::Assign(a) => (&*a.left, &*a.right),
        Expr::Binary(b) if is_assignment(&b.op) => (&*b.left, &*b.right),
        _ => return None,
    };
    let same = |a: &Expr, b: &Expr| a.to_token_stream().to_string() == b.to_token_stream().to_string();
    let before = match name {
        Some(l) => {
            let syn::Pat::Ident(name) = &l.pat else { return None };
            let init = &l.init.as_ref()?.expr;
            let gives = matches!(last, Expr::Path(p) if p.path.is_ident(&name.ident));
            if !gives || !same(init, place) || name.by_ref.is_some() {
                return None;
            }
            true
        }
        None if same(last, place) => false,
        None => return None,
    };
    let mut names = HashSet::new();
    names_in(value.to_token_stream(), &mut names);
    names_in(place.to_token_stream(), &mut names);
    let root = root(place)?;
    // What it is changed by is a constant, or made of the number itself.
    let constant = |n: &String| n.chars().all(|c| c.is_uppercase() || c == '_' || c.is_ascii_digit());
    let quiet = !Finds::any(value, |e| {
        matches!(e, Expr::Macro(_) | Expr::Call(_) | Expr::Try(_) | Expr::Return(_) | Expr::Block(_))
    });
    let known = names.iter().all(|n| *n == root || constant(n) || is_type(n));
    (quiet && known).then_some(Change { whole: at(e), place, act, before })
}

fn is_type(name: &str) -> bool {
    matches!(
        name,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "f32" | "f64" | "char"
    )
}

/// The name that the place starts at, if it is a local or fields of one.
fn root(place: &Expr) -> Option<String> {
    match place {
        Expr::Path(p) => p.path.get_ident().map(ToString::to_string),
        Expr::Field(f) => root(&f.base),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => root(&u.expr),
        Expr::Paren(p) => root(&p.expr),
        _ => None,
    }
}

/// The fields of the place, from its root.
fn fields(place: &Expr) -> Vec<String> {
    match place {
        Expr::Field(f) => {
            let mut all = fields(&f.base);
            all.push(f.member.to_token_stream().to_string());
            all
        }
        Expr::Unary(u) => fields(&u.expr),
        Expr::Paren(p) => fields(&p.expr),
        _ => Vec::new(),
    }
}

/// Moves the change that a statement makes first out of it; says whether there was one.
fn taken_out(
    text: &str,
    s: &Stmt,
    last: bool,
    mut free: impl FnMut(&str) -> String,
    edits: &mut Edits,
) -> bool {
    let mut around = Around::default();
    match s {
        Stmt::Local(l) => match &l.init {
            Some(i) if i.diverge.is_none() => around.see(&i.expr),
            _ => return false,
        },
        Stmt::Expr(e, _) => around.see(e),
        Stmt::Macro(m) => match arguments(&m.mac) {
            Some(args) => around.all(&args),
            None => return false,
        },
        Stmt::Item(_) => return false,
    }
    let Some(c) = around.found else { return false };
    let Some(root) = root(c.place) else { return false };
    let path = fields(c.place);
    if around.before.iter().any(|e| meets(e, &root, &path)) {
        return false;
    }
    let act = &text[at(c.act)];
    let start = at(s).start..at(s).start;
    if !c.before {
        edits.instead(c.whole, &text[at(c.place)]);
        edits.put(start, format!("{act};\n"));
        return true;
    }
    let ends = match s {
        Stmt::Local(l) => {
            let mut names = HashSet::new();
            names_in(l.pat.to_token_stream(), &mut names);
            !names.contains(&root)
        }
        Stmt::Expr(e, semi) => semi.is_some() && !matches!(e, Expr::If(_) | Expr::Match(_) | Expr::Return(_)),
        Stmt::Macro(m) => m.semi_token.is_some() && !last,
        Stmt::Item(_) => false,
    };
    let leaves = |e: &&Expr| {
        Finds::any(e, |e| {
            matches!(e, Expr::Try(_) | Expr::Return(_) | Expr::Break(_) | Expr::Continue(_) | Expr::If(_))
        })
    };
    if ends && !around.after.iter().any(|e| meets(e, &root, &path)) && !around.over.iter().any(leaves) {
        edits.instead(c.whole, &text[at(c.place)]);
        edits.put(at(s).end..at(s).end, format!("\n{act};"));
        return true;
    }
    let own = path.last().cloned().unwrap_or_else(|| "before".to_string());
    let name = free(own.strip_prefix("next_").unwrap_or(&own));
    edits.instead(c.whole, name.clone());
    edits.put(start, format!("let {name} = {};\n{act};\n", &text[at(c.place)]));
    true
}

/// Whether the expression can read or change the place.
fn meets(e: &Expr, root: &str, path: &[String]) -> bool {
    struct Meets<'a> {
        root: &'a str,
        path: &'a [String],
        found: bool,
    }
    impl Visit<'_> for Meets<'_> {
        fn visit_expr(&mut self, e: &Expr) {
            if let Expr::Field(_) = e
                && self::root(e).as_deref() == Some(self.root)
            {
                self.found |= fields(e).iter().zip(self.path).all(|(a, b)| a == b);
                return;
            }
            self.found |= is_name(e, self.root);
            visit::visit_expr(self, e);
        }

        fn visit_macro(&mut self, m: &syn::Macro) {
            let mut names = HashSet::new();
            names_in(m.tokens.clone(), &mut names);
            match arguments(m) {
                Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
                None => self.found |= names.contains(self.root),
            }
            // A text can name it as well.
            let text = m.tokens.to_string();
            self.found |=
                text.contains(&format!("{{{}}}", self.root)) || text.contains(&format!("{{{}:", self.root));
        }
    }
    let mut meets = Meets { root, path, found: false };
    meets.visit_expr(e);
    meets.found
}

struct Finds<F> {
    test: F,
    found: bool,
}

impl<F: Fn(&Expr) -> bool> Finds<F> {
    fn any(e: &Expr, test: F) -> bool {
        let mut finds = Finds { test, found: false };
        finds.visit_expr(e);
        finds.found
    }
}

impl<F: Fn(&Expr) -> bool> Visit<'_> for Finds<F> {
    fn visit_expr(&mut self, e: &Expr) {
        self.found |= (self.test)(e);
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.found = true,
        }
    }
}

/// What a statement works out before and after the first change in it.
#[derive(Default)]
struct Around<'a> {
    found: Option<Change<'a>>,
    before: Vec<&'a Expr>,
    after: Vec<&'a Expr>,
    /// What the change is a part of.
    over: Vec<&'a Expr>,
}

impl<'a> Around<'a> {
    /// Goes through expressions that are worked out one after the other.
    fn all(&mut self, parts: &[&'a Expr]) {
        for p in parts {
            if self.found.is_some() {
                self.after.push(p);
                self.over.push(p);
            } else {
                self.see(p);
            }
        }
    }

    fn see(&mut self, e: &'a Expr) {
        if let Some(c) = change(e) {
            self.found = Some(c);
            return;
        }
        match e {
            Expr::Assign(a) => self.all(&[&a.right, &a.left]),
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
                self.first(&b.left, &[&b.right]);
            }
            Expr::Binary(b) if is_assignment(&b.op) => self.all(&[&b.right, &b.left]),
            Expr::Binary(b) => self.all(&[&b.left, &b.right]),
            Expr::Call(c) => self.all(&c.args.iter().collect::<Vec<_>>()),
            Expr::MethodCall(c) => {
                self.all(&std::iter::once(&*c.receiver).chain(&c.args).collect::<Vec<_>>())
            }
            Expr::Field(f) => self.see(&f.base),
            Expr::Index(i) => self.all(&[&i.expr, &i.index]),
            Expr::Paren(p) => self.see(&p.expr),
            Expr::Reference(r) => self.see(&r.expr),
            Expr::Unary(u) => self.see(&u.expr),
            Expr::Cast(c) => self.see(&c.expr),
            Expr::Try(t) => {
                self.see(&t.expr);
                self.over.push(e);
            }
            Expr::Return(r) => {
                if let Some(e) = &r.expr {
                    self.see(e);
                }
            }
            Expr::Tuple(t) => self.all(&t.elems.iter().collect::<Vec<_>>()),
            Expr::Array(a) => self.all(&a.elems.iter().collect::<Vec<_>>()),
            Expr::Struct(s) => self.all(&s.fields.iter().map(|f| &f.expr).collect::<Vec<_>>()),
            Expr::If(i) if !matches!(&*i.cond, Expr::Let(_)) => {
                self.see(&i.cond);
                if self.found.is_none() {
                    self.before.push(e);
                }
            }
            Expr::Match(m) => {
                self.see(&m.expr);
                if self.found.is_none() {
                    self.before.push(e);
                }
            }
            Expr::Macro(m) => match arguments(&m.mac) {
                Some(args) => self.all(&args),
                None => self.before.push(e),
            },
            _ => self.before.push(e),
        }
        if self.found.is_none() && !self.before.iter().any(|b| std::ptr::eq(*b, e)) {
            self.before.push(e);
        }
    }

    /// Goes through one expression, after which others may be worked out.
    fn first(&mut self, e: &'a Expr, maybe: &[&'a Expr]) {
        self.see(e);
        if self.found.is_some() {
            self.after.extend(maybe);
            self.over.extend(maybe);
        } else {
            self.before.extend(maybe);
        }
    }
}
