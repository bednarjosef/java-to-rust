//! What an expression does on its way is done by statements of its own: `{ let mut all = list();
//! all.sort(); all }.len()` is three of them. Numbers that are changed in the middle of an
//! expression, `{ let before = n; n += 1; before }`, are changed behind the statement that reads
//! them where nothing else in it does, and before it otherwise.

use super::edits::{At, Edits, at};
use super::rounds::{Function, each_function};
use super::syntax::{arguments, is_assignment, is_name, names_in, renamed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Stmt};

/// The program with those statements, if there are some, and the functions that they are in. Those
/// of `refused` stay as they are.
pub fn unfolded(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let mut changed = HashSet::new();
    // A statement can hold several of them; they come out one after the other.
    let text = each_function(text, &[(); 32], &mut |f, ()| {
        let Function { of, text, sig, block } = *f;
        let function = format!("{of}::{}", sig.ident);
        if refused.contains(&function) {
            return None;
        }
        let mut edits = Edits::new(text);
        let mut any = false;
        let mut lists = Lists { lists: Vec::new(), alone: Vec::new() };
        lists.visit_block(block);
        let mut words: Option<HashSet<String>> = None;
        for list in lists.lists {
            for (i, s) in list.iter().enumerate() {
                let words = &mut words;
                let free = move |name: &str| {
                    let words = words.get_or_insert_with(|| {
                        let mut words = HashSet::new();
                        names_in(sig.to_token_stream(), &mut words);
                        names_in(block.to_token_stream(), &mut words);
                        words
                    });
                    let mut all =
                        std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name}{n}")));
                    let found = all.find(|n| !words.contains(n)).expect("there are more");
                    words.insert(found.clone());
                    found
                };
                any |= taken_out(text, s, &list[i + 1..], free, &mut edits);
            }
        }
        for e in lists.alone {
            any |= around(text, e, &mut edits);
        }
        any.then(|| {
            changed.insert(function);
            edits
        })
    })?;
    Some((text, changed))
}

/// The lists of statements in a function, and the arms and closures that are one expression.
struct Lists<'a> {
    lists: Vec<&'a [Stmt]>,
    alone: Vec<&'a Expr>,
}

impl<'a> Visit<'a> for Lists<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.lists.push(&b.stmts);
        visit::visit_block(self, b);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        if !matches!(&*a.body, Expr::Block(_)) {
            self.alone.push(&a.body);
        }
        visit::visit_arm(self, a);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        if !matches!(&*c.body, Expr::Block(_)) {
            self.alone.push(&c.body);
        }
        visit::visit_expr_closure(self, c);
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
    later: &[Stmt],
    mut free: impl FnMut(&str) -> String,
    edits: &mut Edits,
) -> bool {
    let last = later.is_empty();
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
    if let Some(b) = around.block {
        // Where another one has to stay, this one stays with it.
        let more = |e: &&Expr| Finds::any(e, |e| matches!(e, Expr::Block(b) if b.block.stmts.len() > 1));
        if !around.before.iter().all(|e| apart(e, b.1)) || !gives_own(b.1) && around.after.iter().any(more) {
            return false;
        }
        return laid_out(text, s, b, &around, later, free, edits);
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
    let own = match path.last() {
        Some(field) => field.strip_prefix("next_").unwrap_or(field).to_string(),
        None => "before".to_string(),
    };
    let called = text[at(s)].match_indices(&format!("{own}(")).any(|(i, _)| {
        !text[at(s)][..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.' || c == ':')
    });
    let own = if used(later, &own) || own == root || called { "before".to_string() } else { own };
    // Another value of that name can stand in the statement itself, but for one that a part of it makes.
    let beside = |name: &str| {
        around.before.iter().chain(&around.after).any(|e| {
            let mut names = HashSet::new();
            names_in(e.to_token_stream(), &mut names);
            names.contains(name) && !text[at(*e)].contains(&format!("let {name} = "))
        })
    };
    let name = if used(later, &own) || beside(&own) { free(&own) } else { own };
    edits.instead(c.whole, name.clone());
    edits.put(start, format!("let {name} = {};\n{act};\n", &text[at(c.place)]));
    true
}

/// Whether what the block gives is made of what it alone knows.
fn gives_own(block: &syn::Block) -> bool {
    let (mut own, mut given) = (HashSet::new(), HashSet::new());
    for s in &block.stmts {
        if let Stmt::Local(l) = s {
            names_in(l.pat.to_token_stream(), &mut own);
        }
    }
    names_in(block.stmts.last().to_token_stream(), &mut given);
    given.is_subset(&own)
}

/// Whether the expression can be worked out after the block as well: it does nothing, and the block
/// has no part in it.
fn apart(e: &Expr, block: &syn::Block) -> bool {
    const LOOKS: [&str; 12] = [
        "iter",
        "into_iter",
        "take",
        "skip",
        "rev",
        "copied",
        "cloned",
        "collect",
        "len",
        "clone",
        "to_string",
        "as_str",
    ];
    let acts = Finds::any(e, |e| match e {
        Expr::MethodCall(c) => !LOOKS.contains(&c.method.to_string().as_str()),
        Expr::Path(_)
        | Expr::Lit(_)
        | Expr::Reference(_)
        | Expr::Paren(_)
        | Expr::Field(_)
        | Expr::Unary(_)
        | Expr::Cast(_) => false,
        _ => true,
    });
    let (mut names, mut own) = (HashSet::new(), HashSet::new());
    names_in(e.to_token_stream(), &mut names);
    names_in(block.to_token_stream(), &mut own);
    !acts && names.is_disjoint(&own)
}

/// Puts the statements of a block before the one that it is a part of.
fn laid_out(
    text: &str,
    s: &Stmt,
    (whole, block): (&Expr, &syn::Block),
    around: &Around,
    later: &[Stmt],
    mut free: impl FnMut(&str) -> String,
    edits: &mut Edits,
) -> bool {
    let Some((Stmt::Expr(last, None), first)) = block.stmts.split_last() else { return false };
    let mut locals = Vec::new();
    for s in first {
        match s {
            Stmt::Local(l) => match simple(&l.pat) {
                Some(name) => locals.push(name),
                None => return false,
            },
            Stmt::Expr(..) | Stmt::Macro(_) => {}
            Stmt::Item(_) => return false,
        }
    }
    let mut names = HashSet::new();
    names_in(block.to_token_stream(), &mut names);
    // What the block calls its own has to be another name than what it stands among.
    let mut around_it = HashSet::new();
    for e in around.before.iter().chain(&around.after) {
        names_in(e.to_token_stream(), &mut around_it);
    }
    let whole_let = match s {
        Stmt::Local(l) => {
            simple(&l.pat).filter(|_| l.init.as_ref().is_some_and(|i| at(&*i.expr) == at(whole)))
        }
        _ => None,
    };
    // `let all = { let mut list = Vec::new(); ..; list };`: the list is called `all` at once.
    let same = whole_let.as_ref().filter(|n| {
        let once = locals.iter().filter(|l| l.0 == n.0 || is_name(last, &l.0)).count() == 1;
        let its = locals.iter().any(|l| is_name(last, &l.0));
        its && once && (is_name(last, &n.0) || !names.contains(&n.0))
    });
    // What the statement itself gives a name to is what is meant by it from there on.
    let named = |name: &str| whole_let.as_ref().is_some_and(|n| n.0 == name);
    let mut other: Vec<(String, String)> = Vec::new();
    for (name, _) in &locals {
        if same.is_some() && is_name(last, name) {
            continue;
        }
        let taken = around_it.contains(name) || used(later, name) && !named(name);
        if taken && !other.iter().any(|(n, _)| n == name) {
            other.push((name.clone(), free(name)));
        }
    }
    if let Some((name, _)) = same
        && !is_name(last, name)
        && let Expr::Path(p) = last
        && let Some(was) = p.path.get_ident()
    {
        other.push((was.to_string(), name.clone()));
    }
    let start = at(&first[0]).start;
    let end = at(first.last().expect("there is a first")).end;
    let mut inner = Edits::new(text);
    for (from, to) in &other {
        renamed(block.to_token_stream(), from, to, &mut inner);
    }
    if let Some((_, true)) = same
        && let Some(l) = first.iter().find_map(|s| match s {
            Stmt::Local(l) if simple(&l.pat).is_some_and(|(n, m)| is_name(last, &n) && !m) => Some(l),
            _ => None,
        })
    {
        inner.put(at(&l.pat).start..at(&l.pat).start, "mut ");
    }
    let lines = inner.rendered(&(start..end));
    if same.is_some() {
        edits.instead(at(s), lines);
        return true;
    }
    let mut value = inner.rendered(&at(last));
    let called = text[at(whole).end..].trim_start().starts_with('.');
    if let Expr::Reference(r) = last
        && called
    {
        value = inner.rendered(&at(&*r.expr));
    } else if !matches!(
        last,
        Expr::Path(_) | Expr::MethodCall(_) | Expr::Call(_) | Expr::Field(_) | Expr::Lit(_) | Expr::Index(_)
    ) && at(whole) != at(block)
    {
        value = format!("({value})");
    }
    edits.instead(at(whole), value);
    edits.put(at(s).start..at(s).start, format!("{lines}\n"));
    true
}

/// Whether one of the statements uses the name for something that is there before them.
fn used(stmts: &[Stmt], name: &str) -> bool {
    struct Used<'n>(&'n str, bool);
    impl Visit<'_> for Used<'_> {
        fn visit_block(&mut self, b: &syn::Block) {
            self.1 |= used(&b.stmts, self.0);
        }

        fn visit_expr(&mut self, e: &Expr) {
            self.1 |= is_name(e, self.0);
            visit::visit_expr(self, e);
        }

        fn visit_macro(&mut self, m: &syn::Macro) {
            let mut names = HashSet::new();
            names_in(m.tokens.clone(), &mut names);
            let text = m.tokens.to_string();
            self.1 |= names.contains(self.0)
                || text.contains(&format!("{{{}}}", self.0))
                || text.contains(&format!("{{{}:", self.0));
        }
    }
    let mut found = Used(name, false);
    for s in stmts {
        found.visit_stmt(s);
        if found.1 {
            return true;
        }
        if matches!(s, Stmt::Local(l) if simple(&l.pat).is_some_and(|(n, _)| n == name)) {
            return false;
        }
    }
    false
}

/// The name that a pattern without parts gives, and whether it can change.
fn simple(pat: &syn::Pat) -> Option<(String, bool)> {
    match pat {
        syn::Pat::Ident(p) if p.subpat.is_none() && p.by_ref.is_none() => {
            Some((p.ident.to_string(), p.mutability.is_some()))
        }
        syn::Pat::Type(t) => simple(&t.pat),
        _ => None,
    }
}

/// An arm or a closure that is one expression with a block in it: `x => Some({ .. })`.
fn around(text: &str, e: &Expr, edits: &mut Edits) -> bool {
    let mut around = Around::default();
    around.see(e);
    let Some((whole, block)) = around.block else { return false };
    if at(whole) == at(e) || !around.before.iter().all(|b| apart(b, block)) {
        return false;
    }
    let mut inner = Edits::new(text);
    let Some((last, first)) = block.stmts.split_last() else { return false };
    let mut locals = HashSet::new();
    for s in first {
        if let Stmt::Local(l) = s {
            names_in(l.pat.to_token_stream(), &mut locals);
        }
    }
    let mut names = HashSet::new();
    around.before.iter().chain(&around.after).for_each(|e| names_in(e.to_token_stream(), &mut names));
    if !names.is_disjoint(&locals) {
        return false;
    }
    let lines = &text[at(&first[0]).start..at(first.last().expect("there is a first")).end];
    inner.instead(at(whole), format!("({})", &text[at(last)]));
    let rest = inner.rendered(&at(e));
    edits.instead(at(e), format!("{{\n{lines}\n{rest}\n}}"));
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
    /// Another block with statements that comes first instead, with the brackets around it.
    block: Option<(&'a Expr, &'a syn::Block)>,
    before: Vec<&'a Expr>,
    after: Vec<&'a Expr>,
    /// What the change is a part of.
    over: Vec<&'a Expr>,
}

impl<'a> Around<'a> {
    fn is_found(&self) -> bool {
        self.found.is_some() || self.block.is_some()
    }

    /// Goes through expressions that are worked out one after the other.
    fn all(&mut self, parts: &[&'a Expr]) {
        for p in parts {
            if self.is_found() {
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
        let mut inner = e;
        while let Expr::Paren(p) = inner {
            inner = &p.expr;
        }
        if let Expr::Block(b) = inner
            && b.label.is_none()
            && b.attrs.is_empty()
            && b.block.stmts.len() > 1
            && matches!(b.block.stmts.last(), Some(Stmt::Expr(_, None)))
            && !b.block.stmts.iter().any(|s| matches!(s, Stmt::Item(_)) || super::locks::holds(s))
        {
            self.block = Some((e, &b.block));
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
                if !self.is_found() {
                    self.before.push(e);
                }
            }
            Expr::Match(m) => {
                self.see(&m.expr);
                if !self.is_found() {
                    self.before.push(e);
                }
            }
            Expr::Macro(m) => match arguments(&m.mac) {
                Some(args) => self.all(&args),
                None => self.before.push(e),
            },
            _ => self.before.push(e),
        }
        if !self.is_found() && !self.before.iter().any(|b| std::ptr::eq(*b, e)) {
            self.before.push(e);
        }
    }

    /// Goes through one expression, after which others may be worked out.
    fn first(&mut self, e: &'a Expr, maybe: &[&'a Expr]) {
        self.see(e);
        if self.is_found() {
            self.after.extend(maybe);
            self.over.extend(maybe);
        } else {
            self.before.extend(maybe);
        }
    }
}
