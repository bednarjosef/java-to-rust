//! Walks a program, and collects what changes in it when functions become methods of what the
//! program shares.

use super::{Function, How, MARK};
use crate::generate::edits::{At, Edits, at};
use crate::generate::ids::Pool;
use crate::generate::syntax::{arguments, bare, goes_first, is_name, names_in, still, type_name, values};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::BTreeSet;
use syn::punctuated::Punctuated;
use syn::{Expr, Token};

/// Methods of the library's that change what they are called on.
const CHANGING: [&str; 16] = [
    "push",
    "insert",
    "remove",
    "pop",
    "push_back",
    "push_front",
    "pop_back",
    "pop_front",
    "entry",
    "clear",
    "extend",
    "drain",
    "retain",
    "take",
    "replace",
    "truncate",
];

/// The function that the walk is in.
#[derive(Default)]
struct Here<'a> {
    /// It is one that becomes a method.
    method: Option<&'a Function>,
    /// The type whose `impl` it is in.
    of: String,
    words: HashSet<String>,
    /// What its own values are called: such a name is no function there.
    values: HashSet<String>,
}

pub struct Walk<'a> {
    pools: &'a [Pool],
    functions: &'a [Function],
    /// The functions by their names: those that are methods already, and the others by their type.
    methods: HashMap<&'a str, usize>,
    alone: HashMap<(&'a str, &'a str), usize>,
    /// Functions that stay as they are, and only look at what is shared.
    looking: HashSet<String>,
    edits: Edits<'a>,
    here: Here<'a>,
    /// Closures around that are given what is shared.
    given: usize,
    statements: Vec<&'a syn::Stmt>,
    /// Locals that are objects of the lists, with their ids.
    objects: HashMap<String, (&'a Expr, usize)>,
    /// How many places so far change what is shared.
    changes: usize,
    /// Functions that cannot become methods.
    pub bad: BTreeSet<usize>,
    /// Something in the program cannot be read.
    pub lost: bool,
}

impl<'a> Walk<'a> {
    pub fn new(text: &'a str, file: &'a syn::File, functions: &'a [Function], pools: &'a [Pool]) -> Walk<'a> {
        let (mut methods, mut alone) = (HashMap::new(), HashMap::new());
        for (i, f) in functions.iter().enumerate() {
            if f.how == How::Alone {
                alone.insert((f.of.as_str(), f.name.as_str()), i);
            } else {
                methods.insert(f.name.as_str(), i);
            }
        }
        let (mut looking, mut changing) = (HashSet::new(), HashSet::new());
        for item in &file.items {
            let mut all: Vec<&syn::Signature> = Vec::new();
            match item {
                syn::Item::Fn(f) => all.push(&f.sig),
                syn::Item::Impl(i) => all.extend(i.items.iter().filter_map(|f| match f {
                    syn::ImplItem::Fn(f) => Some(&f.sig),
                    _ => None,
                })),
                _ => {}
            }
            for sig in all {
                match super::takes_world(sig.inputs.last()) {
                    Some((true, _)) => _ = changing.insert(sig.ident.to_string()),
                    Some((false, _)) => _ = looking.insert(sig.ident.to_string()),
                    None => {}
                }
            }
        }
        looking.retain(|n| !changing.contains(n));
        Walk {
            pools,
            functions,
            methods,
            alone,
            looking,
            edits: Edits::new(text),
            here: Here::default(),
            given: 0,
            statements: Vec::new(),
            objects: HashMap::new(),
            changes: 0,
            bad: BTreeSet::new(),
            lost: false,
        }
    }

    pub fn file(&mut self, file: &'a syn::File) {
        for item in &file.items {
            match item {
                syn::Item::Fn(f) => self.function("", &f.sig, &f.block),
                syn::Item::Impl(i) => {
                    let of = type_name(&i.self_ty).unwrap_or_default();
                    for f in &i.items {
                        if let syn::ImplItem::Fn(f) = f {
                            // The functions of a trait are none that could move.
                            let of = if i.trait_.is_some() { "" } else { &of };
                            self.function(of, &f.sig, &f.block);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn function(&mut self, of: &str, sig: &'a syn::Signature, block: &'a syn::Block) {
        let ident = at(&sig.ident);
        let functions = self.functions;
        let method = functions.iter().find(|f| f.ident == ident);
        let mut words = method.map(|f| f.words.clone()).unwrap_or_default();
        if let Some(f) = method {
            words.extend([f.id.clone(), f.object.clone()]);
        } else {
            names_in(quote::ToTokens::to_token_stream(block), &mut words);
            names_in(quote::ToTokens::to_token_stream(&sig.inputs), &mut words);
        }
        self.here = Here { method, of: of.to_string(), words, values: values(sig, block) };
        self.changes = 0;
        self.objects.clear();
        visit::visit_signature(self, sig);
        self.visit_block(block);
        let Some(f) = method else { return };
        self.edits.put(f.ident.clone(), f.method.clone());
        let mut params = vec![f.receiver.clone()];
        if let Some(pool) = f.pool() {
            params.push(format!("{}: {}", f.id, self.pools[pool].id));
        }
        params.extend(f.rest.iter().map(|(_, p)| self.edits.rendered(p)));
        self.edits.instead(f.params.clone(), params.join(", "));
        if let How::Object(pool) = f.how {
            let name = &self.pools[pool].name;
            let first = f.body.start + 1..f.body.start + 1;
            self.edits.put(first, format!("\nlet {} = &self.{name}[{}.0];", f.object, f.id));
        }
    }

    /// The whole program, with the methods where the functions were.
    pub fn written(&self, file: &syn::File) -> String {
        let mut out = String::new();
        let mut methods: Vec<String> = Vec::new();
        let mut used = false;
        let flush = |out: &mut String, methods: &mut Vec<String>| {
            if !methods.is_empty() {
                out.push_str(&format!("impl World {{\n{}\n}}\n\n", methods.join("\n\n")));
                methods.clear();
            }
        };
        let is_method = |ident: &syn::Ident| self.functions.iter().any(|f| f.ident == at(ident));
        for item in &file.items {
            let mut whole = self.edits.rendered(&at(item));
            match item {
                syn::Item::Fn(f) if is_method(&f.sig.ident) => {
                    methods.push(whole);
                    continue;
                }
                syn::Item::Fn(f) if f.sig.ident == "main" => whole = own_world(whole),
                syn::Item::Impl(i) if i.trait_.is_none() => {
                    let (mut moved, mut left) = (Vec::new(), Vec::new());
                    for f in &i.items {
                        let to = match f {
                            syn::ImplItem::Fn(f) if is_method(&f.sig.ident) => &mut moved,
                            _ => &mut left,
                        };
                        to.push(self.edits.rendered(&at(f)));
                    }
                    if !moved.is_empty() {
                        if !left.is_empty() {
                            flush(&mut out, &mut methods);
                            let of = type_name(&i.self_ty).unwrap_or_default();
                            out.push_str(&format!("impl {of} {{\n{}\n}}\n\n", left.join("\n\n")));
                        }
                        methods.extend(moved);
                        continue;
                    }
                }
                _ => {}
            }
            flush(&mut out, &mut methods);
            // The names from elsewhere stand together.
            let using = matches!(item, syn::Item::Use(_));
            if used && !using {
                out.push('\n');
            }
            used = using;
            out.push_str(&whole);
            out.push_str(if using { "\n" } else { "\n\n" });
        }
        flush(&mut out, &mut methods);
        out
    }

    /// What stands for all that is shared where the walk is.
    fn world(&self) -> &'static str {
        if self.here.method.is_some() && self.given == 0 { "self" } else { "world" }
    }

    /// A call of a function that becomes a method: `parts` are the object's id, if there is one, and
    /// the arguments.
    fn call(&mut self, whole: At, function: usize, parts: &[&'a Expr]) {
        let functions = self.functions;
        let f = &functions[function];
        let mut head = format!("{}.{}(", self.world(), f.method);
        // The id of an object that has a name here is where it got it.
        let named = parts.first().map(|p| at(*p)).filter(|p| p.end <= whole.start);
        let own = usize::from(f.pool().is_some() && named.is_none());
        let parts = match named {
            Some(id) => {
                head.push_str(&self.edits.rendered(&id));
                head.push_str(if parts.len() > 1 { ", " } else { "" });
                &parts[1..]
            }
            None => parts,
        };
        let mut changing = Vec::new();
        for p in parts {
            let before = self.changes;
            self.visit_expr(p);
            changing.push(self.changes > before);
        }
        // What changes the shared objects comes before the call that borrows them.
        let mut first = String::new();
        if let Some(last) = changing.iter().rposition(|c| *c) {
            for (i, p) in parts.iter().enumerate().take(last + 1) {
                let later = parts[i + 1..=last].iter().zip(&changing[i + 1..=last]);
                let same = || !later.filter(|(_, changes)| **changes).any(|(by, _)| can_change(by, p));
                if !changing[i] && still(p) && same() {
                    continue;
                }
                let name = match p {
                    Expr::Call(c) if self.makes(c).is_some() => self.makes(c).unwrap_or_default(),
                    _ if i < own => f.id.clone(),
                    _ => f.rest[i - own].0.clone(),
                };
                let name = self.fresh(name.trim_end_matches('_'));
                let part = at(lent_from(p));
                let value = self.edits.rendered(&part);
                // A function value has the type that it is wanted as.
                let given = f.rest.get(i.wrapping_sub(own)).map(|r| self.edits.text(&r.1));
                let ty = given.and_then(|p| Some(p.split_once(": ")?.1));
                let ty = ty.filter(|t| value.contains("Rc::new(") && t.contains("dyn ") && !t.contains('\''));
                let ty = ty.map(|t| format!(": {t}")).unwrap_or_default();
                first.push_str(&format!("let {name}{ty} = {value};\n"));
                self.edits.instead(part, name);
            }
        }
        if !first.is_empty() {
            match self.statements.last() {
                Some(s) if goes_first(s, &whole) => {
                    let start = at(*s).start;
                    self.edits.put(start..start, first);
                }
                _ => {
                    self.edits.put(whole.start..whole.start, format!("{{\n{first}"));
                    self.edits.put(whole.end..whole.end, "\n}");
                }
            }
        }
        if f.changes {
            self.changes += 1;
        }
        let (Some(start), Some(end)) = (parts.first(), parts.last()) else {
            return self.edits.put(whole, head + ")");
        };
        self.edits.put(whole.start..at(*start).start, head);
        if own == 1 && parts.len() > 1 {
            self.edits.put(at(parts[0]).end..at(parts[1]).start, ", ");
        }
        self.edits.put(at(*end).end..whole.end, ")");
    }

    /// What the object is called that a call makes.
    fn makes(&self, c: &syn::ExprCall) -> Option<String> {
        let Expr::Path(p) = &*c.func else { return None };
        self.functions[self.named_by(&p.path)?].made.clone()
    }

    fn fresh(&mut self, name: &str) -> String {
        let name = if name == "self" { "this" } else { name };
        let mut out = name.to_string();
        let mut n = 2;
        while !self.here.words.insert(out.clone()) {
            out = format!("{name}{n}");
            n += 1;
        }
        out
    }

    /// The arguments but for the last one, if that is all that is shared.
    fn before_world(args: &'a Punctuated<Expr, Token![,]>) -> Option<Vec<&'a Expr>> {
        let mut args: Vec<&Expr> = args.iter().collect();
        args.pop().filter(|a| is_name(a, "world"))?;
        Some(args)
    }

    /// The function that a path names, of those that become methods.
    fn named_by(&self, path: &syn::Path) -> Option<usize> {
        let names: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        let (of, name) = match &names[..] {
            [name] => ("", name),
            [of, name] if of == "self" => ("", name),
            [of, name] if of == "Self" => (self.here.of.as_str(), name),
            [of, name] => (of.as_str(), name),
            _ => return None,
        };
        self.alone.get(&(of, name.as_str())).copied()
    }

    /// The id by which an object of a list is found: `x` of `world.units[x.0]`.
    fn id_of(&self, e: &'a Expr, pool: usize) -> Option<&'a Expr> {
        if let Expr::Path(p) = bare(e) {
            let (id, of) = self.objects.get(&p.path.get_ident()?.to_string())?;
            return (*of == pool).then_some(*id);
        }
        let Expr::Index(i) = bare(e) else { return None };
        let Expr::Field(list) = &*i.expr else { return None };
        let syn::Member::Named(name) = &list.member else { return None };
        if !is_name(&list.base, "world") || *name != self.pools[pool].name {
            return None;
        }
        match &*i.index {
            Expr::Field(f) if matches!(&f.member, syn::Member::Unnamed(n) if n.index == 0) => Some(&f.base),
            _ => None,
        }
    }
}

/// What a value is lent from, if that is made only for it: `x.cloned()` in `x.cloned().as_ref()`.
fn lent_from(e: &Expr) -> &Expr {
    match e {
        Expr::MethodCall(c)
            if ["as_ref", "as_deref", "as_slice", "as_str"].iter().any(|n| c.method == n)
                && matches!(*c.receiver, Expr::MethodCall(_) | Expr::Call(_)) =>
        {
            lent_from(&c.receiver)
        }
        _ => e,
    }
}

impl<'a> Visit<'a> for Walk<'a> {
    fn visit_local(&mut self, l: &'a syn::Local) {
        visit::visit_local(self, l);
        let syn::Pat::Ident(name) = &l.pat else { return };
        let name = name.ident.to_string();
        self.objects.remove(&name);
        if let Some(init) = &l.init
            && let Expr::Reference(r) = &*init.expr
            && let Some((id, pool)) = (0..self.pools.len())
                .find_map(|i| Some((self.id_of(&r.expr, i)?, i)))
                .filter(|(id, _)| still(id))
        {
            self.objects.insert(name, (id, pool));
        }
    }

    fn visit_stmt(&mut self, s: &'a syn::Stmt) {
        self.statements.push(s);
        visit::visit_stmt(self, s);
        self.statements.pop();
    }

    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        let name = c.method.to_string();
        if let Some(&i) = self.methods.get(name.as_str()) {
            let recv = match self.functions[i].how {
                How::Object(pool) => self.id_of(&c.receiver, pool),
                _ => Some(bare(&c.receiver)),
            };
            if let (Some(recv), Some(args)) = (recv, Walk::before_world(&c.args)) {
                let parts: Vec<&Expr> = std::iter::once(recv).chain(args).collect();
                return self.call(at(c), i, &parts);
            }
            self.bad.insert(i);
        }
        let before = self.changes;
        visit::visit_expr_method_call(self, c);
        if self.looking.contains(&name) {
            self.changes = before;
        } else if CHANGING.contains(&name.as_str()) && shared(&c.receiver) {
            self.changes += 1;
        }
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        let mut looking = false;
        if let Expr::Path(p) = &*c.func {
            if let Some(i) = self.named_by(&p.path) {
                if let Some(args) = Walk::before_world(&c.args) {
                    return self.call(at(c), i, &args);
                }
                self.bad.insert(i);
            }
            looking = p.path.segments.last().is_some_and(|s| self.looking.contains(&s.ident.to_string()));
        }
        let before = self.changes;
        visit::visit_expr_call(self, c);
        if looking {
            self.changes = before;
        }
    }

    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        visit::visit_expr_assign(self, a);
        self.changes += usize::from(shared(&a.left));
    }

    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        let before = self.changes;
        visit::visit_expr_field(self, f);
        if is_name(&f.base, "world") {
            self.changes = before;
        }
    }

    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        if let Some(name) = p.path.get_ident() {
            if name == "world" {
                self.changes += 1;
                if self.world() == "self" {
                    self.edits.put(at(name), "self");
                }
                return;
            }
            if name == "self" {
                match self.here.method {
                    Some(f) if matches!(f.how, How::Id(_)) => self.edits.put(at(name), f.id.clone()),
                    Some(f) => self.edits.put(at(name), f.object.clone()),
                    None => {}
                }
                return;
            }
        }
        let value = p.path.get_ident().is_some_and(|n| self.here.values.contains(&n.to_string()));
        if let Some(i) = self.named_by(&p.path).filter(|_| !value) {
            self.bad.insert(i);
        }
        visit::visit_expr_path(self, p);
    }

    fn visit_path(&mut self, p: &'a syn::Path) {
        if self.here.method.is_some()
            && let Some(first) = p.segments.first()
            && first.ident == "Self"
        {
            self.edits.put(at(&first.ident), self.here.of.clone());
        }
        visit::visit_path(self, p);
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        let given = c.inputs.iter().any(|p| match p {
            syn::Pat::Ident(i) => i.ident == "world",
            syn::Pat::Type(t) => matches!(&*t.pat, syn::Pat::Ident(i) if i.ident == "world"),
            _ => false,
        });
        self.given += usize::from(given);
        visit::visit_expr_closure(self, c);
        self.given -= usize::from(given);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => {
                let mut words = HashSet::new();
                names_in(m.tokens.clone(), &mut words);
                self.lost |= m.tokens.to_string().contains(MARK)
                    || ["self", "world", "Self"].iter().any(|w| words.contains(*w));
            }
        }
    }
}

/// Whether a place is in what the program shares.
fn shared(e: &Expr) -> bool {
    match e {
        Expr::Field(f) => shared(&f.base),
        Expr::Index(i) => shared(&i.expr),
        Expr::MethodCall(c) => shared(&c.receiver),
        Expr::Unary(u) => shared(&u.expr),
        Expr::Paren(p) => shared(&p.expr),
        Expr::Try(t) => shared(&t.expr),
        _ => is_name(e, "world"),
    }
}

/// Whether working out `by` can give the field `e` of something another value: `self.now` beside
/// `self.swap(world)`.
fn can_change(by: &Expr, e: &Expr) -> bool {
    let named = |f: &syn::ExprField| matches!(f.member, syn::Member::Named(_));
    if !matches!(e, Expr::Field(f) if named(f)) {
        return false;
    }
    let (mut of, mut names) = (HashSet::new(), HashSet::new());
    names_in(e.to_token_stream(), &mut of);
    names_in(by.to_token_stream(), &mut names);
    !of.is_disjoint(&names)
}

/// `main` with what is shared as a value of its own, if it hands it to no function.
fn own_world(main: String) -> String {
    const BORROWED: &str = "let world = &mut World {";
    let Some(rest) = main.split_once(BORROWED).map(|(_, r)| r) else { return main };
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let alone = rest.match_indices("world").all(|(i, w)| {
        let (before, after) = (&rest[..i], &rest[i + w.len()..]);
        before.ends_with(is_name) || after.starts_with(is_name) || after.starts_with('.')
    });
    if alone { main.replacen(BORROWED, "let mut world = World {", 1) } else { main }
}
