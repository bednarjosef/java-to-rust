//! Walks a program, and collects what changes in it when functions become methods of what the
//! program shares.

use super::{At, Function, How, MARK, at, type_name};
use crate::generate::ids::Pool;
use std::collections::{BTreeSet, HashMap, HashSet};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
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

struct Edit {
    at: At,
    text: String,
}

/// The function that the walk is in.
struct Here<'a> {
    /// It is one that becomes a method.
    method: Option<&'a Function>,
    /// The type whose `impl` it is in.
    of: String,
    words: HashSet<String>,
}

pub struct Walk<'a> {
    text: &'a str,
    pools: &'a [Pool],
    functions: &'a [Function],
    /// The functions by their names: those that are methods already, and the others by their type.
    methods: HashMap<&'a str, usize>,
    alone: HashMap<(&'a str, &'a str), usize>,
    /// Functions that stay as they are, and only look at what is shared.
    looking: HashSet<String>,
    edits: Vec<Edit>,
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
            text,
            pools,
            functions,
            methods,
            alone,
            looking,
            edits: Vec::new(),
            here: Here { method: None, of: String::new(), words: HashSet::new() },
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
            super::names_in(quote::ToTokens::to_token_stream(block), &mut words);
            super::names_in(quote::ToTokens::to_token_stream(&sig.inputs), &mut words);
        }
        self.here = Here { method, of: of.to_string(), words };
        self.changes = 0;
        self.objects.clear();
        visit::visit_signature(self, sig);
        self.visit_block(block);
        let Some(f) = method else { return };
        self.edit(f.ident.clone(), f.method.clone());
        let mut params = vec![f.receiver.clone()];
        if let Some(pool) = f.pool() {
            params.push(format!("{}: {}", f.id, self.pools[pool].id));
        }
        params.extend(f.rest.iter().map(|(_, p)| self.rendered(p)));
        self.edits.retain(|e| e.at.start < f.params.start || e.at.end > f.params.end);
        self.edit(f.params.clone(), params.join(", "));
        if let How::Object(pool) = f.how {
            let name = &self.pools[pool].name;
            let first = f.body.start + 1..f.body.start + 1;
            self.edit(first, format!("\nlet {} = &self.{name}[{}.0];", f.object, f.id));
        }
    }

    fn edit(&mut self, at: At, text: String) {
        self.edits.push(Edit { at, text });
    }

    /// The part of the text with the changes in it.
    fn rendered(&self, part: &At) -> String {
        let inside = |e: &&Edit| part.start <= e.at.start && e.at.end <= part.end;
        let mut edits: Vec<&Edit> = self.edits.iter().filter(inside).collect();
        // What is put in at a place comes before what is there; of what is replaced, the widest
        // counts.
        edits.sort_by_key(|e| {
            let new = e.at.is_empty();
            (e.at.start, !new, if new { 0 } else { usize::MAX - e.at.end })
        });
        let (mut out, mut from) = (String::new(), part.start);
        for e in edits {
            if e.at.start < from {
                continue;
            }
            out.push_str(&self.text[from..e.at.start]);
            out.push_str(&e.text);
            from = e.at.end;
        }
        out.push_str(&self.text[from..part.end]);
        out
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
            let mut whole = self.rendered(&at(item));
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
                        to.push(self.rendered(&at(f)));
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
                head.push_str(&self.rendered(&id));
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
                if !changing[i] && still(p) {
                    continue;
                }
                let name = match p {
                    Expr::Call(c) if self.makes(c).is_some() => self.makes(c).unwrap_or_default(),
                    _ if i < own => f.id.clone(),
                    _ => f.rest[i - own].0.clone(),
                };
                let name = self.fresh(name.trim_end_matches('_'));
                let part = at(*p);
                first.push_str(&format!("let {name} = {};\n", self.rendered(&part)));
                self.edits.retain(|e| e.at.start < part.start || e.at.end > part.end);
                self.edit(part, name);
            }
        }
        if !first.is_empty() {
            match self.statements.last() {
                Some(s) if goes_first(s, &whole) => {
                    let start = at(*s).start;
                    self.edit(start..start, first);
                }
                _ => {
                    self.edit(whole.start..whole.start, format!("{{\n{first}"));
                    self.edit(whole.end..whole.end, "\n}".into());
                }
            }
        }
        if f.changes {
            self.changes += 1;
        }
        let (Some(start), Some(end)) = (parts.first(), parts.last()) else {
            return self.edit(whole, head + ")");
        };
        self.edit(whole.start..at(*start).start, head);
        if own == 1 && parts.len() > 1 {
            self.edit(at(parts[0]).end..at(parts[1]).start, ", ".into());
        }
        self.edit(at(*end).end..whole.end, ")".into());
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

impl<'a> Visit<'a> for Walk<'a> {
    fn visit_local(&mut self, l: &'a syn::Local) {
        visit::visit_local(self, l);
        let syn::Pat::Ident(name) = &l.pat else { return };
        let name = name.ident.to_string();
        self.objects.remove(&name);
        if let Some(init) = &l.init
            && let Expr::Reference(r) = &*init.expr
            && let Some((id, pool)) =
                (0..self.pools.len()).find_map(|i| Some((self.id_of(&r.expr, i)?, i))).filter(|(id, _)| still(id))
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
                    self.edit(at(name), "self".into());
                }
                return;
            }
            if name == "self" {
                match self.here.method {
                    Some(f) if matches!(f.how, How::Id(_)) => self.edit(at(name), f.id.clone()),
                    Some(f) => self.edit(at(name), f.object.clone()),
                    None => {}
                }
                return;
            }
        }
        if let Some(i) = self.named_by(&p.path) {
            self.bad.insert(i);
        }
        visit::visit_expr_path(self, p);
    }

    fn visit_path(&mut self, p: &'a syn::Path) {
        if self.here.method.is_some()
            && let Some(first) = p.segments.first()
            && first.ident == "Self"
        {
            self.edit(at(&first.ident), self.here.of.clone());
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
                super::names_in(m.tokens.clone(), &mut words);
                self.lost |= m.tokens.to_string().contains(MARK)
                    || ["self", "world", "Self"].iter().any(|w| words.contains(*w));
            }
        }
    }
}

/// The expressions that a macro is given. They stay in memory, as the program does.
fn arguments(m: &syn::Macro) -> Option<Vec<&'static Expr>> {
    let keep = |e: Expr| -> &'static Expr { Box::leak(Box::new(e)) };
    if m.path.is_ident("matches") {
        let first = |input: syn::parse::ParseStream| {
            let e: Expr = input.parse()?;
            let _: Token![,] = input.parse()?;
            let rest: proc_macro2::TokenStream = input.parse()?;
            Ok((e, rest))
        };
        let (e, rest) = m.parse_body_with(first).ok()?;
        let mut words = HashSet::new();
        super::names_in(rest, &mut words);
        return (!words.contains("self") && !words.contains("world")).then(|| vec![keep(e)]);
    }
    if let Ok(args) = m.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated) {
        return Some(args.into_iter().map(keep).collect());
    }
    let repeated = |input: syn::parse::ParseStream| {
        let item: Expr = input.parse()?;
        let _: Token![;] = input.parse()?;
        let times: Expr = input.parse()?;
        Ok(vec![item, times])
    };
    Some(m.parse_body_with(repeated).ok()?.into_iter().map(keep).collect())
}

fn bare(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(p) => bare(&p.expr),
        _ => e,
    }
}

fn is_name(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Path(p) if p.path.is_ident(name))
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

/// Whether the expression is the same whatever else is worked out before it.
fn still(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) | Expr::Closure(_) => true,
        Expr::Path(_) => !is_name(e, "world"),
        Expr::Reference(r) => still(&r.expr),
        Expr::Paren(p) => still(&p.expr),
        Expr::Field(f) => still(&f.base),
        Expr::Unary(u) => still(&u.expr),
        Expr::Cast(c) => still(&c.expr),
        _ => false,
    }
}

/// Whether the part of a statement at `part` is the first of it that does something, and is worked
/// out in any case.
fn goes_first(s: &syn::Stmt, part: &At) -> bool {
    match s {
        syn::Stmt::Local(l) => l.init.as_ref().is_some_and(|i| first_in(&i.expr, part)),
        syn::Stmt::Expr(e, _) => first_in(e, part),
        syn::Stmt::Macro(m) => match arguments(&m.mac) {
            Some(args) => first_of(&args, part),
            None => false,
        },
        syn::Stmt::Item(_) => false,
    }
}

fn first_of(parts: &[&Expr], part: &At) -> bool {
    for p in parts {
        let all = at(*p);
        if all.start <= part.start && part.end <= all.end {
            return first_in(p, part);
        }
        if !still(p) {
            return false;
        }
    }
    false
}

fn first_in(e: &Expr, part: &At) -> bool {
    if at(e) == *part {
        return true;
    }
    let of = |parts: &[&Expr]| first_of(parts, part);
    match e {
        Expr::Assign(a) => of(&[&a.right]),
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => of(&[&b.left]),
        Expr::Binary(b) => {
            use syn::BinOp::*;
            let assigns = matches!(
                b.op,
                AddAssign(_)
                    | SubAssign(_)
                    | MulAssign(_)
                    | DivAssign(_)
                    | RemAssign(_)
                    | BitXorAssign(_)
                    | BitAndAssign(_)
                    | BitOrAssign(_)
                    | ShlAssign(_)
                    | ShrAssign(_)
            );
            if assigns { of(&[&b.right, &b.left]) } else { of(&[&b.left, &b.right]) }
        }
        Expr::Call(c) => of(&c.args.iter().collect::<Vec<_>>()),
        Expr::MethodCall(c) => of(&std::iter::once(&*c.receiver).chain(&c.args).collect::<Vec<_>>()),
        Expr::Field(f) => of(&[&f.base]),
        Expr::Index(i) => of(&[&i.expr, &i.index]),
        Expr::Paren(p) => of(&[&p.expr]),
        Expr::Reference(r) => of(&[&r.expr]),
        Expr::Try(t) => of(&[&t.expr]),
        Expr::Unary(u) => of(&[&u.expr]),
        Expr::Cast(c) => of(&[&c.expr]),
        Expr::Return(r) => r.expr.as_ref().is_some_and(|e| of(&[e])),
        Expr::Tuple(t) => of(&t.elems.iter().collect::<Vec<_>>()),
        Expr::Array(a) => of(&a.elems.iter().collect::<Vec<_>>()),
        Expr::Struct(s) => of(&s.fields.iter().map(|f| &f.expr).collect::<Vec<_>>()),
        Expr::If(i) => of(&[&i.cond]),
        Expr::Match(m) => of(&[&m.expr]),
        Expr::ForLoop(l) => of(&[&l.expr]),
        Expr::Let(l) => of(&[&l.expr]),
        Expr::Macro(m) => arguments(&m.mac).is_some_and(|args| of(&args)),
        _ => false,
    }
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
